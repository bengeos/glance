use std::collections::HashMap;
use std::sync::Mutex;

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, State};
use tauri_plugin_store::StoreExt;

use crate::hotkey;
use crate::providers::{self, ExtractError, ModelOption, Provider};

const STORE_FILE: &str = "settings.json";
const STORE_KEY: &str = "settings";
const KEYRING_SERVICE: &str = "com.gluontechnologies.glance";
const PROVIDERS: [Provider; 3] = [Provider::Anthropic, Provider::Openai, Provider::Gemini];

/// Everything Glance remembers except API keys, which live in the OS secure store.
#[derive(Clone, Serialize, Deserialize, PartialEq, Debug)]
pub struct Settings {
    pub provider: Provider,
    /// Provider id → chosen model. A missing or unknown entry means the default.
    pub models: HashMap<String, String>,
    pub hotkey: String,
}

pub trait KeyStore: Send + Sync {
    fn get(&self, provider: Provider) -> Result<Option<String>, String>;
    /// Stores `key`; an empty key deletes the entry.
    fn set(&self, provider: Provider, key: &str) -> Result<(), String>;
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            provider: Provider::Anthropic,
            models: HashMap::new(),
            hotkey: crate::DEFAULT_HOTKEY.to_string(),
        }
    }
}

impl Settings {
    pub fn model_for(&self, provider: Provider) -> String {
        match self.models.get(provider.id()) {
            Some(model) if provider.has_model(model) => model.clone(),
            _ => provider.default_model().to_string(),
        }
    }
}

/// Reads saved settings; anything missing or unreadable falls back to defaults.
pub fn load(app: &AppHandle) -> Settings {
    app.store(STORE_FILE)
        .ok()
        .and_then(|store| store.get(STORE_KEY))
        .and_then(|value| serde_json::from_value(value).ok())
        .unwrap_or_default()
}

pub fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    let store = app.store(STORE_FILE).map_err(|e| e.to_string())?;
    store.set(STORE_KEY, serde_json::to_value(settings).map_err(|e| e.to_string())?);
    store.save().map_err(|e| e.to_string())
}

/// The OS secure store: Keychain, Credential Manager or Secret Service.
pub struct OsKeyStore;

impl OsKeyStore {
    fn entry(provider: Provider) -> Result<keyring::Entry, String> {
        keyring::Entry::new(KEYRING_SERVICE, provider.id()).map_err(|e| e.to_string())
    }
}

impl KeyStore for OsKeyStore {
    fn get(&self, provider: Provider) -> Result<Option<String>, String> {
        match Self::entry(provider)?.get_password() {
            Ok(key) => Ok(Some(key)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    fn set(&self, provider: Provider, key: &str) -> Result<(), String> {
        let entry = Self::entry(provider)?;
        if key.is_empty() {
            match entry.delete_credential() {
                Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
                Err(e) => Err(e.to_string()),
            }
        } else {
            entry.set_password(key).map_err(|e| e.to_string())
        }
    }
}

/// An in-memory key store, for tests.
#[cfg(test)]
#[derive(Default)]
pub struct MemoryKeyStore(Mutex<HashMap<&'static str, String>>);

#[cfg(test)]
impl KeyStore for MemoryKeyStore {
    fn get(&self, provider: Provider) -> Result<Option<String>, String> {
        Ok(self.0.lock().unwrap().get(provider.id()).cloned())
    }

    fn set(&self, provider: Provider, key: &str) -> Result<(), String> {
        let mut keys = self.0.lock().unwrap();
        if key.is_empty() {
            keys.remove(provider.id());
        } else {
            keys.insert(provider.id(), key.to_string());
        }
        Ok(())
    }
}

// --- App state and the commands the settings window calls ---

pub struct AppSettings(pub Mutex<Settings>);
pub struct Keys(pub Box<dyn KeyStore>);
/// Why the hotkey could not be registered, if it could not.
#[derive(Default)]
pub struct HotkeyStatus(pub Mutex<Option<String>>);

/// What the settings window is allowed to see. It never includes a key.
#[derive(Serialize)]
pub struct SettingsView {
    provider: Provider,
    models: HashMap<&'static str, String>,
    available_models: HashMap<&'static str, &'static [ModelOption]>,
    hotkey: String,
    has_key: HashMap<&'static str, bool>,
    hotkey_error: Option<String>,
}

#[tauri::command]
pub fn get_settings(
    settings: State<AppSettings>,
    keys: State<Keys>,
    hotkey_status: State<HotkeyStatus>,
) -> SettingsView {
    let settings = settings.0.lock().unwrap();
    SettingsView {
        provider: settings.provider,
        models: PROVIDERS.iter().map(|p| (p.id(), settings.model_for(*p))).collect(),
        available_models: PROVIDERS.iter().map(|p| (p.id(), p.models())).collect(),
        hotkey: settings.hotkey.clone(),
        has_key: PROVIDERS
            .iter()
            .map(|p| (p.id(), matches!(keys.0.get(*p), Ok(Some(_)))))
            .collect(),
        hotkey_error: hotkey_status.0.lock().unwrap().clone(),
    }
}

#[tauri::command]
pub fn save_settings(
    app: AppHandle,
    settings: State<AppSettings>,
    hotkey_status: State<HotkeyStatus>,
    provider: Provider,
    model: String,
    hotkey: String,
) -> Result<(), String> {
    let mut current = settings.0.lock().unwrap();
    let mut updated = current.clone();
    updated.provider = provider;
    if !provider.has_model(&model) {
        return Err("Unknown model".to_string());
    }
    updated.models.insert(provider.id().to_string(), model);

    let mut result = Ok(());
    if hotkey != current.hotkey {
        match hotkey::register(&app, &hotkey) {
            Ok(()) => {
                updated.hotkey = hotkey;
                *hotkey_status.0.lock().unwrap() = None;
            }
            Err(e) => {
                log::warn!("could not register {hotkey}: {e}");
                // Put the previous shortcut back so the app keeps working.
                let _ = hotkey::register(&app, &current.hotkey);
                result = Err("That shortcut is unavailable".to_string());
            }
        }
    }

    save(&app, &updated)?;
    *current = updated;
    result
}

/// Turns the capture shortcut off while the user records a new one, so that
/// pressing the current combination records it instead of starting a capture.
#[tauri::command]
pub fn pause_hotkey(app: AppHandle) {
    hotkey::unregister(&app);
}

/// Turns the saved capture shortcut back on after recording.
#[tauri::command]
pub fn resume_hotkey(
    app: AppHandle,
    settings: State<AppSettings>,
    hotkey_status: State<HotkeyStatus>,
) {
    let saved = settings.0.lock().unwrap().hotkey.clone();
    *hotkey_status.0.lock().unwrap() = hotkey::register(&app, &saved).err();
}

#[tauri::command]
pub fn save_key(keys: State<Keys>, provider: Provider, key: String) -> Result<(), String> {
    keys.0.set(provider, key.trim())
}

/// Checks a key with a tiny request: the typed one if given, else the stored one.
#[tauri::command]
pub async fn test_key(
    keys: State<'_, Keys>,
    provider: Provider,
    model: String,
    key: Option<String>,
) -> Result<(), String> {
    let typed = key.map(|k| k.trim().to_string()).filter(|k| !k.is_empty());
    let key = match typed {
        Some(key) => key,
        None => keys
            .0
            .get(provider)?
            .ok_or_else(|| ExtractError::NoKey.pill_message(provider))?,
    };
    let model = if provider.has_model(&model) { model.as_str() } else { provider.default_model() };
    providers::test_key(provider, model, &key, provider.base_url())
        .await
        .map_err(|e| {
            if let ExtractError::Other(detail) = &e {
                log::error!("key test failed: {detail}");
            }
            e.pill_message(provider)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults() {
        let s = Settings::default();
        assert_eq!(s.provider, Provider::Anthropic);
        assert_eq!(s.hotkey, "CommandOrControl+Shift+2");
        assert_eq!(s.model_for(Provider::Anthropic), "claude-opus-5-5");
    }

    #[test]
    fn model_override_and_blank_fallback() {
        let mut s = Settings::default();
        s.models.insert("anthropic".into(), "claude-haiku-5-5".into());
        s.models.insert("openai".into(), "  ".into());
        assert_eq!(s.model_for(Provider::Anthropic), "claude-haiku-5-5");
        assert_eq!(s.model_for(Provider::Openai), Provider::Openai.default_model());
    }

    #[test]
    fn unknown_saved_model_falls_back_to_default() {
        let mut s = Settings::default();
        s.models.insert("anthropic".into(), "some-retired-model".into());
        assert_eq!(s.model_for(Provider::Anthropic), "claude-opus-5-5");
    }

    #[test]
    fn settings_json_roundtrip() {
        let mut s = Settings::default();
        s.provider = Provider::Gemini;
        let back: Settings = serde_json::from_str(&serde_json::to_string(&s).unwrap()).unwrap();
        assert_eq!(back, s);
    }

    #[test]
    fn settings_json_never_contains_a_key_field() {
        let json = serde_json::to_string(&Settings::default()).unwrap().to_lowercase();
        for forbidden in ["\"key\"", "api_key", "apikey", "secret"] {
            assert!(!json.contains(forbidden), "{forbidden} found in {json}");
        }
    }

    #[test]
    fn memory_keystore_set_get_delete() {
        let k = MemoryKeyStore::default();
        assert_eq!(k.get(Provider::Openai).unwrap(), None);
        k.set(Provider::Openai, "sk-1").unwrap();
        assert_eq!(k.get(Provider::Openai).unwrap().as_deref(), Some("sk-1"));
        assert_eq!(k.get(Provider::Anthropic).unwrap(), None);
        k.set(Provider::Openai, "").unwrap();
        assert_eq!(k.get(Provider::Openai).unwrap(), None);
    }
}
