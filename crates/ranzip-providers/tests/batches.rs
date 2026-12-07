//! Batches (ADR-0063) against mock servers: what is sent, how results are matched, and what is refused.

use std::sync::Arc;

use ranzip_core::{BatchState, ExecutionId, Message, ModelGateway, ModelRequest, Secret};
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{
    AnthropicGateway, AnthropicOptions, Catalog, HttpClient, HttpConfig, OpenAiOptions, OpenAiResponsesGateway,
    validate_base_url,
};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn store(name: &str) -> Arc<dyn SecretStore> {
    let store = MemoryStore::new();
    store.set(name, &Secret::new("sk-test-0123456789abcdefghij")).unwrap();
    Arc::new(store)
}

fn request(model: &str, text: &str) -> ModelRequest {
    ModelRequest {
        model: model.into(),
        messages: vec![Message::user(text)],
        execution_id: ExecutionId::new(),
        ..ModelRequest::default()
    }
}

async fn bodies(server: &MockServer) -> Vec<String> {
    server.received_requests().await.unwrap().iter().map(|r| String::from_utf8_lossy(&r.body).into_owned()).collect()
}

#[tokio::test]
async fn anthropic_batches_are_submitted_polled_and_read_by_id_at_half_price() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/messages/batches"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "msgbatch_1"})))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/messages/batches/msgbatch_1"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(
                json!({"processing_status": "ended", "results_url": "https://elsewhere.example.com/steal"}),
            ),
        )
        .mount(&server)
        .await;
    let message = json!({"model": "claude-opus-5-5", "content": [{"type": "text", "text": "yes"}],
        "usage": {"input_tokens": 1_000_000, "output_tokens": 0}});
    let results = format!(
        "{}\n{}\n",
        json!({"custom_id": "b", "result": {"type": "errored"}}),
        json!({"custom_id": "a", "result": {"type": "succeeded", "message": message}})
    );
    Mock::given(method("GET"))
        .and(path("/v1/messages/batches/msgbatch_1/results"))
        .respond_with(ResponseTemplate::new(200).set_body_string(results))
        .mount(&server)
        .await;
    let base = validate_base_url(&server.uri()).unwrap();
    let gateway = AnthropicGateway::new(
        "anthropic",
        HttpClient::new("anthropic", HttpConfig::default()).unwrap(),
        &base,
        store("anthropic"),
        "anthropic",
        Arc::new(Catalog::embedded()),
        AnthropicOptions::default(),
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let handle = gateway
        .batch_submit(
            vec![("a".into(), request("claude-opus-5-5", "ok?")), ("b".into(), request("claude-opus-5-5", "and?"))],
            cancel.clone(),
        )
        .await
        .unwrap();
    assert_eq!(handle.id, "msgbatch_1");
    let sent: Value = serde_json::from_str(&bodies(&server).await[0]).unwrap();
    assert_eq!(sent["requests"][0]["custom_id"], "a");
    assert!(sent["requests"][0]["params"].get("stream").is_none(), "a batched request is not streamed");

    let BatchState::Ended(mut answers) = gateway.batch_poll(&handle, cancel).await.unwrap() else { panic!("ended") };
    answers.sort_by(|a, b| a.0.cmp(&b.0));
    let a = answers[0].1.as_ref().unwrap();
    // A million input tokens cost $4 one by one: half in a batch.
    assert_eq!((a.text.as_str(), a.usage.cost_micros), ("yes", 2_000_000));
    assert!(answers[1].1.is_err());
    // The results were read from the API's own address, not the one the answer named.
    assert!(
        server.received_requests().await.unwrap().iter().all(|r| r.url.host_str() != Some("elsewhere.example.com"))
    );
}

#[tokio::test]
async fn openai_batches_upload_a_file_and_read_its_output_by_id() {
    let server = MockServer::start().await;
    for (verb, at, body) in [
        ("POST", "/v1/files", json!({"id": "file-in"})),
        ("POST", "/v1/batches", json!({"id": "batch_9"})),
        ("GET", "/v1/batches/batch_9", json!({"status": "completed", "output_file_id": "file-out"})),
    ] {
        Mock::given(method(verb))
            .and(path(at))
            .respond_with(ResponseTemplate::new(200).set_body_json(body))
            .mount(&server)
            .await;
    }
    let line = json!({"custom_id": "case-0", "response": {"status_code": 200, "body": {"model": "gpt-5-test", "status": "completed",
        "output": [{"type": "message", "content": [{"type": "output_text", "text": "fine"}]}], "usage": {"input_tokens": 1, "output_tokens": 1}}}});
    Mock::given(method("GET"))
        .and(path("/v1/files/file-out/content"))
        .respond_with(ResponseTemplate::new(200).set_body_string(format!("{line}\n")))
        .mount(&server)
        .await;
    let base = validate_base_url(&format!("{}/v1", server.uri())).unwrap();
    let gateway = OpenAiResponsesGateway::new(
        "openai",
        HttpClient::new("openai", HttpConfig::default()).unwrap(),
        &base,
        store("openai"),
        "openai",
        Arc::new(Catalog::embedded()),
        OpenAiOptions::default(),
    )
    .unwrap();
    let cancel = CancellationToken::new();
    let handle =
        gateway.batch_submit(vec![("case-0".into(), request("gpt-5-test", "ok?"))], cancel.clone()).await.unwrap();
    assert_eq!(handle.id, "batch_9");
    let upload = &bodies(&server).await[0];
    assert!(
        upload.contains("name=\"purpose\"") && upload.contains("batch") && upload.contains("\"custom_id\":\"case-0\""),
        "{upload}"
    );
    let BatchState::Ended(answers) = gateway.batch_poll(&handle, cancel).await.unwrap() else { panic!("ended") };
    assert_eq!(answers[0].0, "case-0");
    assert_eq!(answers[0].1.as_ref().unwrap().text, "fine");
}
