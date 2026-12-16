//! Google Gemini, via the Interactions API.
//! Shapes and default model from https://aistudio.google.com/docs/image-understanding
//! and https://aistudio.google.com/api-reference/interactions-api, read 2026-12-16.

use base64::Engine;
use serde_json::{json, Value};

use super::{classify_status, clean, http_client, ExtractError, Request, PROMPT};

async fn send(base_url: &str, key: &str, body: &Value) -> Result<Value, ExtractError> {
    let response = http_client()
        .post(format!("{base_url}/v1beta/interactions"))
        .header("x-goog-api-key", key)
        .json(body)
        .send()
        .await?;
    let status = response.status();
    let text = response.text().await?;
    if !status.is_success() {
        // Gemini reports a bad key as a 400, not a 401.
        if text.contains("API_KEY_INVALID") {
            return Err(ExtractError::KeyRejected);
        }
        return Err(classify_status(status.as_u16(), &text));
    }
    serde_json::from_str(&text).map_err(|e| ExtractError::Other(format!("bad response: {e}")))
}

pub async fn extract(req: &Request<'_>) -> Result<String, ExtractError> {
    let data = base64::engine::general_purpose::STANDARD.encode(req.png);
    let body = json!({
        "model": req.model,
        "input": [
            { "type": "text", "text": PROMPT },
            { "type": "image", "data": data, "mime_type": "image/png" }
        ]
    });

    let response = send(req.base_url, req.key, &body).await?;
    let text: String = response["steps"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|step| step["type"] == "model_output")
        .flat_map(|step| step["content"].as_array().into_iter().flatten())
        .filter(|part| part["type"] == "text")
        .filter_map(|part| part["text"].as_str())
        .collect();
    clean(&text)
}

pub async fn test_key(model: &str, key: &str, base_url: &str) -> Result<(), ExtractError> {
    let body = json!({ "model": model, "input": "ping" });
    send(base_url, key, &body).await.map(|_| ())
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

    fn output(content: Value) -> Value {
        json!({ "status": "completed", "steps": [
            { "type": "thought", "content": [{ "type": "text", "text": "ignored" }] },
            { "type": "model_output", "content": content }
        ]})
    }

    async fn run(server: &MockServer) -> Result<String, ExtractError> {
        let base_url = server.uri();
        extract(&Request { png: PNG, model: "gemini-x", key: "k", base_url: &base_url }).await
    }

    #[tokio::test]
    async fn sends_expected_request() {
        let server = server(200, output(json!([{ "type": "text", "text": "hi" }]))).await;
        run(&server).await.unwrap();

        let request = &server.received_requests().await.unwrap()[0];
        assert_eq!(request.url.path(), "/v1beta/interactions");
        assert_eq!(request.headers["x-goog-api-key"], "k");
        let body: Value = request.body_json().unwrap();
        assert_eq!(body["model"], "gemini-x");
        assert_eq!(body["input"][0], json!({ "type": "text", "text": PROMPT }));
        assert_eq!(
            body["input"][1],
            json!({
                "type": "image",
                "data": base64::engine::general_purpose::STANDARD.encode(PNG),
                "mime_type": "image/png"
            })
        );
    }

    #[tokio::test]
    async fn returns_text() {
        let content = json!([{ "type": "text", "text": " a\n" }, { "type": "text", "text": "b " }]);
        let server = server(200, output(content)).await;
        assert_eq!(run(&server).await, Ok("a\nb".to_string()));
    }

    #[tokio::test]
    async fn no_output_is_unreadable() {
        let server = server(200, json!({ "status": "failed", "steps": [] })).await;
        assert_eq!(run(&server).await, Err(ExtractError::Unreadable));
    }

    #[tokio::test]
    async fn invalid_key_400_is_key_rejected() {
        let body = json!({ "error": { "code": 400, "details": [{ "reason": "API_KEY_INVALID" }] } });
        let server = server(400, body).await;
        assert_eq!(run(&server).await, Err(ExtractError::KeyRejected));
    }

    #[tokio::test]
    async fn rejected_key() {
        let server = server(403, json!({})).await;
        assert_eq!(run(&server).await, Err(ExtractError::KeyRejected));
    }

    #[tokio::test]
    async fn rate_limited() {
        let server = server(429, json!({})).await;
        assert_eq!(run(&server).await, Err(ExtractError::Limit));
    }

    #[tokio::test]
    async fn test_key_ok() {
        let server = server(200, output(json!([]))).await;
        assert_eq!(test_key("gemini-x", "k", &server.uri()).await, Ok(()));
        let body: Value = server.received_requests().await.unwrap()[0].body_json().unwrap();
        assert_eq!(body["input"], "ping");
    }
}
