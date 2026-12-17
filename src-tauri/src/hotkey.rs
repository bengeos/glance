use tauri::AppHandle;
use tauri_plugin_global_shortcut::{GlobalShortcutExt, ShortcutState};

/// The command-line flag that starts a capture in the running Glance.
pub const CAPTURE_FLAG: &str = "--capture";

/// Registers `accelerator` as the capture hotkey, replacing any previous one.
pub fn register(app: &AppHandle, accelerator: &str) -> Result<(), String> {
    #[cfg(target_os = "linux")]
    if gnome::wayland() {
        return gnome::bind(accelerator);
    }
    let shortcuts = app.global_shortcut();
    shortcuts.unregister_all().map_err(|e| e.to_string())?;
    shortcuts
        .on_shortcut(accelerator, |app, _shortcut, event| {
            if event.state == ShortcutState::Pressed {
                crate::flow::on_hotkey(app);
            }
        })
        .map_err(|e| e.to_string())
}

/// Removes the capture hotkey without registering another.
pub fn unregister(app: &AppHandle) {
    #[cfg(target_os = "linux")]
    if gnome::wayland() {
        if let Err(e) = gnome::bind("") {
            log::warn!("could not clear the GNOME shortcut: {e}");
        }
        return;
    }
    if let Err(e) = app.global_shortcut().unregister_all() {
        log::warn!("could not unregister hotkey: {e}");
    }
}

/// On GNOME under Wayland an app cannot grab keys for the whole desktop, so
/// the hotkey is a GNOME custom shortcut that runs `bengeos-glance --capture`,
/// which the running Glance receives (see the single-instance plugin in lib.rs).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
mod gnome {
    const LIST_SCHEMA: &str = "org.gnome.settings-daemon.plugins.media-keys";
    const LIST_KEY: &str = "custom-keybindings";
    const PATH: &str = "/org/gnome/settings-daemon/plugins/media-keys/custom-keybindings/bengeos-glance/";

    #[cfg(target_os = "linux")]
    pub fn wayland() -> bool {
        let var = |name| std::env::var(name).unwrap_or_default();
        var("XDG_SESSION_TYPE") == "wayland" && var("XDG_CURRENT_DESKTOP").contains("GNOME")
    }

    /// Points Glance's GNOME shortcut at `accelerator`; an empty one turns it off.
    #[cfg(target_os = "linux")]
    pub fn bind(accelerator: &str) -> Result<(), String> {
        let binding = if accelerator.is_empty() {
            String::new()
        } else {
            to_gnome_binding(accelerator).ok_or_else(|| format!("unsupported shortcut {accelerator}"))?
        };
        // An AppImage runs from a temporary mount; $APPIMAGE is its real path.
        let exe = match std::env::var("APPIMAGE") {
            Ok(path) => path,
            Err(_) => std::env::current_exe()
                .map_err(|e| e.to_string())?
                .to_string_lossy()
                .into_owned(),
        };
        let entry = format!("{LIST_SCHEMA}.custom-keybinding:{PATH}");
        // GNOME splits the command like a shell, so the path is quoted.
        let command = format!("\"{exe}\" {}", super::CAPTURE_FLAG);
        gsettings(&["set", &entry, "name", &string_value("Glance capture")])?;
        gsettings(&["set", &entry, "command", &string_value(&command)])?;
        gsettings(&["set", &entry, "binding", &string_value(&binding)])?;

        let list = gsettings(&["get", LIST_SCHEMA, LIST_KEY])?;
        if let Some(updated) = with_path(&list, PATH) {
            gsettings(&["set", LIST_SCHEMA, LIST_KEY, &updated])?;
        }
        Ok(())
    }

    #[cfg(target_os = "linux")]
    fn gsettings(args: &[&str]) -> Result<String, String> {
        let out = std::process::Command::new("gsettings")
            .args(args)
            .output()
            .map_err(|e| format!("could not run gsettings: {e}"))?;
        if !out.status.success() {
            return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_string())
    }

    /// A string as gsettings expects a value: a quoted GVariant literal.
    pub fn string_value(s: &str) -> String {
        format!("'{}'", s.replace('\\', "\\\\").replace('\'', "\\'"))
    }

    /// "CommandOrControl+Shift+2" → "<Control><Shift>2".
    pub fn to_gnome_binding(accelerator: &str) -> Option<String> {
        let mut parts: Vec<&str> = accelerator.split('+').collect();
        let key = parts.pop()?;
        let mut binding = String::new();
        for modifier in parts {
            binding.push_str(match modifier {
                "CommandOrControl" | "CmdOrCtrl" | "Control" | "Ctrl" => "<Control>",
                "Shift" => "<Shift>",
                "Alt" | "Option" => "<Alt>",
                "Super" | "Meta" | "Command" | "Cmd" => "<Super>",
                _ => return None,
            });
        }
        match key {
            "Space" => binding.push_str("space"),
            k if k.len() == 1 && k.chars().all(|c| c.is_ascii_alphanumeric()) => {
                binding.push_str(&k.to_ascii_lowercase())
            }
            k if k.starts_with('F') && k[1..].parse::<u8>().is_ok() => binding.push_str(k),
            _ => return None,
        }
        Some(binding)
    }

    /// Adds `path` to a gsettings string list such as "['/a/']" or "@as []".
    /// None if it is already there.
    pub fn with_path(list: &str, path: &str) -> Option<String> {
        let mut paths: Vec<&str> = list.split('\'').skip(1).step_by(2).collect();
        if paths.contains(&path) {
            return None;
        }
        paths.push(path);
        let quoted: Vec<String> = paths.iter().map(|p| format!("'{p}'")).collect();
        Some(format!("[{}]", quoted.join(", ")))
    }

    #[cfg(test)]
    mod tests {
        use super::*;

        #[test]
        fn converts_accelerators_to_gnome_bindings() {
            assert_eq!(to_gnome_binding("CommandOrControl+Shift+2").as_deref(), Some("<Control><Shift>2"));
            assert_eq!(to_gnome_binding("Super+Alt+A").as_deref(), Some("<Super><Alt>a"));
            assert_eq!(to_gnome_binding("Control+Space").as_deref(), Some("<Control>space"));
            assert_eq!(to_gnome_binding("F12").as_deref(), Some("F12"));
            assert_eq!(to_gnome_binding("Hyper+2"), None);
        }

        #[test]
        fn quotes_values_for_gsettings() {
            assert_eq!(string_value("\"/usr/bin/x\" --capture"), "'\"/usr/bin/x\" --capture'");
            assert_eq!(string_value("it's"), "'it\\'s'");
            assert_eq!(string_value(""), "''");
        }

        #[test]
        fn adds_the_path_once() {
            assert_eq!(with_path("@as []", "/g/").as_deref(), Some("['/g/']"));
            assert_eq!(with_path("['/a/', '/b/']", "/g/").as_deref(), Some("['/a/', '/b/', '/g/']"));
            assert_eq!(with_path("['/a/', '/g/']", "/g/"), None);
        }
    }
}
