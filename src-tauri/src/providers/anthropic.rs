//! Anthropic Claude, over raw HTTP (there is no official Rust SDK).

use base64::Engine;
use serde_json::{json, Value};

use super::{clean, http_client, send, ExtractError, Request, PROMPT};

const API_VERSION: &str = "2026-10-21";
const FALLBACK_BETA: &str = "server-side-fallback-2026-07-01";

/// Models that accept the server-side refusal fallback. Others reject it.
const FALLBACK_MODELS: [&str; 5] = [
    "claude-opus-5-5",
    "claude-opus-5",
    "claude-sonnet-5-5",
    "claude-fable-5-2",
    "claude-fable-5-1",
];

fn post(base_url: &str, key: &str, body: &Value) -> reqwest::RequestBuilder {
    let mut request = http_client()
        .post(format!("{base_url}/v1/messages"))
        .header("x-api-key", key)
        .header("anthropic-version", API_VERSION)
        .json(body);
    if body.get("fallbacks").is_some() {
        request = request.header("anthropic-beta", FALLBACK_BETA);
    }
    request
}

pub async fn extract(req: &Request<'_>) -> Result<String, ExtractError> {
    let data = base64::engine::general_purpose::STANDARD.encode(req.png);
    let mut body = json!({
        "model": req.model,
        "max_tokens": 16000,
        // Transcription needs speed, not deep reasoning.
        "output_config": { "effort": "low" },
        "messages": [{ "role": "user", "content": [
            { "type": "image", "source": { "type": "base64", "media_type": "image/png", "data": data } },
            { "type": "text", "text": PROMPT }
        ]}]
    });
    if FALLBACK_MODELS.contains(&req.model) {
        body["fallbacks"] = json!("default");
    }

    let response = send(post(req.base_url, req.key, &body)).await?;
    if response["stop_reason"] == "refusal" {
        return Err(ExtractError::Unreadable);
    }
    let text: String = response["content"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|block| block["type"] == "text")
        .filter_map(|block| block["text"].as_str())
        .collect();
    clean(&text)
}

pub async fn test_key(model: &str, key: &str, base_url: &str) -> Result<(), ExtractError> {
    let body = json!({
        "model": model,
        "max_tokens": 64,
        "messages": [{ "role": "user", "content": "ping" }]
    });
    send(post(base_url, key, &body)).await.map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::{ExtractError, Request, PROMPT};
    use base64::Engine;
    use serde_json::{json, Value};
    use wiremock::matchers::method;
    use wiremock::{Mock, MockServer, ResponseTemplate};

    const PNG: &[u8] = b"not really a png";

    async fn server(status: u16, body: Value) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_json(body))
            .mount(&server)
            .await;
        server
    }

    fn text_response(text: &str) -> Value {
        json!({ "stop_reason": "end_turn", "content": [{ "type": "text", "text": text }] })
    }

    async fn run(server: &MockServer, model: &str) -> Result<String, ExtractError> {
        let base_url = server.uri();
        extract(&Request { png: PNG, model, key: "k", base_url: &base_url }).await
    }

    #[tokio::test]
    async fn sends_expected_request() {
        let server = server(200, text_response("hi")).await;
        run(&server, "claude-opus-5-5").await.unwrap();

        let request = &server.received_requests().await.unwrap()[0];
        assert_eq!(request.url.path(), "/v1/messages");
        assert_eq!(request.headers["x-api-key"], "k");
        assert_eq!(request.headers["anthropic-version"], "2026-10-21");
        assert_eq!(request.headers["anthropic-beta"], "server-side-fallback-2026-07-01");

        let body: Value = request.body_json().unwrap();
        assert_eq!(body["model"], "claude-opus-5-5");
        assert_eq!(body["output_config"]["effort"], "low");
        assert_eq!(body["fallbacks"], "default");
        let content = &body["messages"][0]["content"];
        assert_eq!(content[0]["type"], "image");
        assert_eq!(content[0]["source"]["media_type"], "image/png");
        assert_eq!(
            content[0]["source"]["data"],
            base64::engine::general_purpose::STANDARD.encode(PNG)
        );
        assert_eq!(content[1]["text"], PROMPT);
        for absent in ["thinking", "temperature", "tool_choice"] {
            assert!(body.get(absent).is_none(), "{absent} must not be sent");
        }
    }

    #[tokio::test]
    async fn omits_fallbacks_for_other_models() {
        let server = server(200, text_response("hi")).await;
        run(&server, "claude-haiku-5-5").await.unwrap();

        let request = &server.received_requests().await.unwrap()[0];
        assert!(request.headers.get("anthropic-beta").is_none());
        let body: Value = request.body_json().unwrap();
        assert!(body.get("fallbacks").is_none());
    }

    #[tokio::test]
    async fn joins_text_blocks_and_skips_others() {
        let body = json!({ "stop_reason": "end_turn", "content": [
            { "type": "thinking", "thinking": "" },
            { "type": "text", "text": "a\n" },
            { "type": "fallback", "from": {}, "to": {} },
            { "type": "text", "text": "b" }
        ]});
        let server = server(200, body).await;
        assert_eq!(run(&server, "claude-opus-5-5").await, Ok("a\nb".to_string()));
    }

    #[tokio::test]
    async fn refusal_is_unreadable() {
        let server = server(200, json!({ "stop_reason": "refusal", "content": [] })).await;
        assert_eq!(run(&server, "claude-opus-5-5").await, Err(ExtractError::Unreadable));
    }

    #[tokio::test]
    async fn whitespace_only_is_unreadable() {
        let server = server(200, text_response("  \n")).await;
        assert_eq!(run(&server, "claude-opus-5-5").await, Err(ExtractError::Unreadable));
    }

    #[tokio::test]
    async fn rejected_key() {
        let server = server(401, json!({})).await;
        assert_eq!(run(&server, "claude-opus-5-5").await, Err(ExtractError::KeyRejected));
    }

    #[tokio::test]
    async fn rate_limited() {
        let server = server(429, json!({})).await;
        assert_eq!(run(&server, "claude-opus-5-5").await, Err(ExtractError::Limit));
    }

    #[tokio::test]
    async fn server_down() {
        let request = Request { png: PNG, model: "m", key: "k", base_url: "http://127.0.0.1:1" };
        assert_eq!(extract(&request).await, Err(ExtractError::Unreachable));
    }

    #[tokio::test]
    async fn test_key_ok() {
        let server = server(200, text_response("pong")).await;
        assert_eq!(test_key("claude-opus-5-5", "k", &server.uri()).await, Ok(()));

        let body: Value = server.received_requests().await.unwrap()[0].body_json().unwrap();
        assert_eq!(body["max_tokens"], 64);
    }
}
