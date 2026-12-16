//! OpenAI, via the Responses API.
//! Shapes and default model from https://developers.openai.com/api/docs/guides/images-vision
//! and the Responses API reference, read 2026-12-16.

use base64::Engine;
use serde_json::{json, Value};

use super::{clean, http_client, send, ExtractError, Request, PROMPT};

fn post(base_url: &str, key: &str, body: &Value) -> reqwest::RequestBuilder {
    http_client().post(format!("{base_url}/v1/responses")).bearer_auth(key).json(body)
}

pub async fn extract(req: &Request<'_>) -> Result<String, ExtractError> {
    let data = base64::engine::general_purpose::STANDARD.encode(req.png);
    let body = json!({
        "model": req.model,
        "input": [{ "role": "user", "content": [
            { "type": "input_text", "text": PROMPT },
            { "type": "input_image", "image_url": format!("data:image/png;base64,{data}"), "detail": "auto" }
        ]}]
    });

    let response = send(post(req.base_url, req.key, &body)).await?;
    let parts: Vec<&Value> = response["output"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|item| item["type"] == "message")
        .flat_map(|item| item["content"].as_array().into_iter().flatten())
        .collect();
    if parts.iter().any(|part| part["type"] == "refusal") {
        return Err(ExtractError::Unreadable);
    }
    let text: String = parts
        .iter()
        .filter(|part| part["type"] == "output_text")
        .filter_map(|part| part["text"].as_str())
        .collect();
    clean(&text)
}

pub async fn test_key(model: &str, key: &str, base_url: &str) -> Result<(), ExtractError> {
    // 16 is the smallest output cap the API accepts.
    let body = json!({ "model": model, "input": "ping", "max_output_tokens": 16 });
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

    fn message(content: Value) -> Value {
        json!({ "status": "completed", "output": [
            { "type": "reasoning", "summary": [] },
            { "type": "message", "role": "assistant", "content": content }
        ]})
    }

    async fn run(server: &MockServer) -> Result<String, ExtractError> {
        let base_url = server.uri();
        extract(&Request { png: PNG, model: "gpt-x", key: "k", base_url: &base_url }).await
    }

    #[tokio::test]
    async fn sends_expected_request() {
        let server = server(200, message(json!([{ "type": "output_text", "text": "hi" }]))).await;
        run(&server).await.unwrap();

        let request = &server.received_requests().await.unwrap()[0];
        assert_eq!(request.url.path(), "/v1/responses");
        assert_eq!(request.headers["authorization"], "Bearer k");
        let body: Value = request.body_json().unwrap();
        assert_eq!(body["model"], "gpt-x");
        let content = &body["input"][0]["content"];
        assert_eq!(body["input"][0]["role"], "user");
        assert_eq!(content[0], json!({ "type": "input_text", "text": PROMPT }));
        assert_eq!(content[1]["type"], "input_image");
        assert_eq!(
            content[1]["image_url"],
            format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(PNG))
        );
    }

    #[tokio::test]
    async fn returns_text() {
        let content = json!([
            { "type": "output_text", "text": " a\n" },
            { "type": "output_text", "text": "b " }
        ]);
        let server = server(200, message(content)).await;
        assert_eq!(run(&server).await, Ok("a\nb".to_string()));
    }

    #[tokio::test]
    async fn refusal_is_unreadable() {
        let server = server(200, message(json!([{ "type": "refusal", "refusal": "no" }]))).await;
        assert_eq!(run(&server).await, Err(ExtractError::Unreadable));
    }

    #[tokio::test]
    async fn rejected_key() {
        let server = server(401, json!({})).await;
        assert_eq!(run(&server).await, Err(ExtractError::KeyRejected));
    }

    #[tokio::test]
    async fn rate_limited() {
        let server = server(429, json!({})).await;
        assert_eq!(run(&server).await, Err(ExtractError::Limit));
    }

    #[tokio::test]
    async fn test_key_ok() {
        let server = server(200, message(json!([]))).await;
        assert_eq!(test_key("gpt-x", "k", &server.uri()).await, Ok(()));
        let body: Value = server.received_requests().await.unwrap()[0].body_json().unwrap();
        assert_eq!(body["input"], "ping");
    }
}
