//! AI vision providers. Each one turns a PNG into text behind `extract_text`.

mod anthropic;
mod gemini;
mod openai;

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Provider {
    Anthropic,
    Openai,
    Gemini,
}

/// One entry in a provider's model dropdown.
#[derive(Clone, Copy, Debug, Serialize)]
pub struct ModelOption {
    pub id: &'static str,
    pub label: &'static str,
}

#[derive(thiserror::Error, Debug, PartialEq)]
pub enum ExtractError {
    #[error("no api key")]
    NoKey,
    #[error("key rejected")]
    KeyRejected,
    #[error("unreachable")]
    Unreachable,
    #[error("limit reached")]
    Limit,
    #[error("unreadable")]
    Unreadable,
    #[error("{0}")]
    Other(String),
}

pub const PROMPT: &str = "Transcribe the text in this image exactly. Keep line breaks and \
reading order. Lay tables out as aligned plain-text rows. Output only the transcription, with \
no commentary and no code fences. If the image contains no text, reply with one or two \
sentences describing what it shows.";

pub struct Request<'a> {
    pub png: &'a [u8],
    pub model: &'a str,
    pub key: &'a str,
    pub base_url: &'a str,
}

impl Provider {
    pub fn id(self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::Openai => "openai",
            Provider::Gemini => "gemini",
        }
    }

    pub fn display_name(self) -> &'static str {
        match self {
            Provider::Anthropic => "Anthropic",
            Provider::Openai => "OpenAI",
            Provider::Gemini => "Gemini",
        }
    }

    /// The models offered in Settings, the default first. All accept images.
    /// OpenAI and Gemini lists are from their model pages, read 2026-12-16.
    pub fn models(self) -> &'static [ModelOption] {
        match self {
            Provider::Anthropic => &[
                ModelOption { id: "claude-opus-5-5", label: "Claude Opus 5.5 (recommended)" },
                ModelOption { id: "claude-sonnet-5-5", label: "Claude Sonnet 5.5 (faster, cheaper)" },
                ModelOption { id: "claude-haiku-5-5", label: "Claude Haiku 5.5 (fastest, cheapest)" },
                ModelOption { id: "claude-fable-5-2", label: "Claude Fable 5.2 (most capable)" },
            ],
            Provider::Openai => &[
                ModelOption { id: "gpt-6.3-astra", label: "GPT-6.3 Astra (recommended)" },
                ModelOption { id: "gpt-6.2-sol", label: "GPT-6.2 Sol (balanced)" },
                ModelOption { id: "gpt-6.1-terra", label: "GPT-6.1 Terra (fast)" },
                ModelOption { id: "gpt-6-luna", label: "GPT-6 Luna (cheapest)" },
            ],
            Provider::Gemini => &[
                ModelOption { id: "gemini-4-hydrogen", label: "Gemini 4 Hydrogen (recommended, fast)" },
                ModelOption { id: "gemini-4-neon", label: "Gemini 4 Neon (more capable)" },
                ModelOption { id: "gemini-4-carbon", label: "Gemini 4 Carbon (most capable)" },
            ],
        }
    }

    pub fn default_model(self) -> &'static str {
        self.models()[0].id
    }

    pub fn has_model(self, id: &str) -> bool {
        self.models().iter().any(|m| m.id == id)
    }

    pub fn base_url(self) -> &'static str {
        match self {
            Provider::Anthropic => "https://api.anthropic.com",
            Provider::Openai => "https://api.openai.com",
            Provider::Gemini => "https://generativelanguage.googleapis.com",
        }
    }
}

impl ExtractError {
    /// The short message shown to the user in the status pill.
    pub fn pill_message(&self, provider: Provider) -> String {
        let name = provider.display_name();
        match self {
            ExtractError::NoKey => "Add an API key in Settings".into(),
            ExtractError::KeyRejected => "API key was rejected".into(),
            ExtractError::Unreachable => format!("Couldn't reach {name}"),
            ExtractError::Limit => format!("{name} limit reached"),
            ExtractError::Unreadable => "Couldn't read that region".into(),
            ExtractError::Other(_) => "Something went wrong".into(),
        }
    }
}

impl From<reqwest::Error> for ExtractError {
    fn from(e: reqwest::Error) -> Self {
        if e.is_timeout() || e.is_connect() {
            ExtractError::Unreachable
        } else {
            ExtractError::Other(e.to_string())
        }
    }
}

/// Sends `png` to `provider` and returns the text it reads from it.
pub async fn extract_text(provider: Provider, req: Request<'_>) -> Result<String, ExtractError> {
    match provider {
        Provider::Anthropic => anthropic::extract(&req).await,
        Provider::Openai => openai::extract(&req).await,
        Provider::Gemini => gemini::extract(&req).await,
    }
}

/// Makes a tiny request to check that `key` works.
pub async fn test_key(
    provider: Provider,
    model: &str,
    key: &str,
    base_url: &str,
) -> Result<(), ExtractError> {
    match provider {
        Provider::Anthropic => anthropic::test_key(model, key, base_url).await,
        Provider::Openai => openai::test_key(model, key, base_url).await,
        Provider::Gemini => gemini::test_key(model, key, base_url).await,
    }
}

/// Trims a model's answer; an empty answer means the region could not be read.
pub fn clean(text: &str) -> Result<String, ExtractError> {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        Err(ExtractError::Unreadable)
    } else {
        Ok(trimmed.to_string())
    }
}

/// Maps a non-2xx HTTP status (and its body) to the error the user sees.
pub fn classify_status(status: u16, body: &str) -> ExtractError {
    let out_of_credit = body.contains("credit balance") || body.contains("insufficient_quota");
    match status {
        401 | 403 => ExtractError::KeyRejected,
        429 | 402 => ExtractError::Limit,
        400 if out_of_credit => ExtractError::Limit,
        500..=599 => ExtractError::Unreachable,
        _ => {
            let detail: String = body.chars().take(300).collect();
            ExtractError::Other(format!("HTTP {status}: {detail}"))
        }
    }
}

pub fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(30))
        .build()
        .expect("default TLS backend is available")
}

/// Sends a prepared request and returns the JSON body of a 2xx response.
async fn send(request: reqwest::RequestBuilder) -> Result<serde_json::Value, ExtractError> {
    let response = request.send().await?;
    let status = response.status();
    let body = response.text().await?;
    if !status.is_success() {
        return Err(classify_status(status.as_u16(), &body));
    }
    serde_json::from_str(&body).map_err(|e| ExtractError::Other(format!("bad response: {e}")))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pill_messages_match_spec() {
        use ExtractError::*;
        let p = Provider::Anthropic;
        assert_eq!(NoKey.pill_message(p), "Add an API key in Settings");
        assert_eq!(KeyRejected.pill_message(p), "API key was rejected");
        assert_eq!(Unreachable.pill_message(p), "Couldn't reach Anthropic");
        assert_eq!(Limit.pill_message(Provider::Openai), "OpenAI limit reached");
        assert_eq!(Unreadable.pill_message(p), "Couldn't read that region");
        assert_eq!(Other("x".into()).pill_message(p), "Something went wrong");
    }

    #[test]
    fn clean_trims_and_rejects_empty() {
        assert_eq!(clean("  hello\nworld \n").unwrap(), "hello\nworld");
        assert_eq!(clean(" \n\t "), Err(ExtractError::Unreadable));
    }

    #[test]
    fn status_classification() {
        assert_eq!(classify_status(401, ""), ExtractError::KeyRejected);
        assert_eq!(classify_status(403, ""), ExtractError::KeyRejected);
        assert_eq!(classify_status(429, ""), ExtractError::Limit);
        assert_eq!(
            classify_status(400, r#"{"error":{"message":"Your credit balance is too low"}}"#),
            ExtractError::Limit
        );
        assert_eq!(classify_status(529, ""), ExtractError::Unreachable);
        assert!(matches!(classify_status(400, "bad"), ExtractError::Other(_)));
    }

    #[test]
    fn every_provider_has_a_default_model() {
        for p in [Provider::Anthropic, Provider::Openai, Provider::Gemini] {
            assert!(!p.default_model().is_empty(), "{p:?}");
        }
    }

    #[test]
    fn default_model_is_first_in_each_list() {
        for p in [Provider::Anthropic, Provider::Openai, Provider::Gemini] {
            assert_eq!(p.models()[0].id, p.default_model(), "{p:?}");
            assert!(p.models().iter().all(|m| !m.label.is_empty()));
        }
    }

    #[test]
    fn has_model_knows_listed_models_only() {
        assert!(Provider::Anthropic.has_model("claude-haiku-5-5"));
        assert!(!Provider::Anthropic.has_model("gpt-6.3-astra"));
        assert!(!Provider::Anthropic.has_model(""));
    }

    #[test]
    fn anthropic_identity() {
        let p = Provider::Anthropic;
        assert_eq!(p.id(), "anthropic");
        assert_eq!(p.default_model(), "claude-opus-5-5");
        assert_eq!(p.base_url(), "https://api.anthropic.com");
    }
}
