//! A provider reached through a proxy or gateway keeps the path prefix of its address (regression: discovery and batches
//! dropped it, and an address without a trailing slash lost its last segment on the messages endpoint).

use std::sync::Arc;

use ranzip_core::{ExecutionId, Message, ModelGateway, ModelRequest, Secret};
use ranzip_providers::adapter::Discover;
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{AnthropicGateway, AnthropicOptions, Catalog, HttpClient, HttpConfig, validate_base_url};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn gateway(address: &str) -> AnthropicGateway {
    let store = MemoryStore::new();
    store.set("corp", &Secret::new("sk-test-0123456789abcdefghij")).unwrap();
    let store: Arc<dyn SecretStore> = Arc::new(store);
    AnthropicGateway::new(
        "corp",
        HttpClient::new("corp", HttpConfig::default()).unwrap(),
        &validate_base_url(address).unwrap(),
        store,
        "corp",
        Arc::new(Catalog::embedded()),
        AnthropicOptions::default(),
    )
    .unwrap()
}

async fn serve_everything(server: &MockServer, prefix: &str) {
    Mock::given(method("GET"))
        .and(path(format!("{prefix}/v1/models")))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": [{"id": "claude-x", "display_name": "X"}]})),
        )
        .mount(server)
        .await;
    Mock::given(method("POST"))
        .and(path(format!("{prefix}/v1/messages/batches")))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"id": "msgbatch_1"})))
        .mount(server)
        .await;
    let events = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"model\":\"claude-x\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n\
event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":2}}\n\n\
event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    Mock::given(method("POST"))
        .and(path(format!("{prefix}/v1/messages")))
        .respond_with(ResponseTemplate::new(200).set_body_raw(events, "text/event-stream"))
        .mount(server)
        .await;
}

fn request() -> ModelRequest {
    ModelRequest {
        model: "claude-x".into(),
        messages: vec![Message::user("hello")],
        execution_id: ExecutionId::new(),
        ..ModelRequest::default()
    }
}

async fn exercise(address_suffix: &str) {
    let server = MockServer::start().await;
    serve_everything(&server, "/gateway/anthropic").await;
    let gateway = gateway(&format!("{}{address_suffix}", server.uri()));
    let cancel = CancellationToken::new();
    let models = gateway.discover(&cancel).await.expect("discovery keeps the prefix");
    assert_eq!(models[0].id, "claude-x");
    assert_eq!(models[0].provider, "corp");
    let answer = gateway.generate(request(), cancel.clone()).await.expect("messages keep the prefix");
    assert_eq!(answer.text, "hi");
    let handle = gateway.batch_submit(vec![("a".into(), request())], cancel).await.expect("batches keep the prefix");
    assert_eq!(handle.id, "msgbatch_1");
}

#[tokio::test]
async fn a_prefix_with_a_trailing_slash_is_kept_by_every_endpoint() {
    exercise("/gateway/anthropic/").await;
}

#[tokio::test]
async fn a_prefix_without_a_trailing_slash_is_kept_by_every_endpoint() {
    exercise("/gateway/anthropic").await;
}
