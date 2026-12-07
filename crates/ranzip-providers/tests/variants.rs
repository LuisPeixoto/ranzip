//! `provider/model#variant`: the built-in effort levels, the variants a person defines, and what is refused.

use std::sync::Arc;

use ranzip_core::{ExecutionId, Message, ModelErrorKind, ModelGateway, ModelRequest, Secret};
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{ProvidersConfig, Selector, build_router};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn request(model: &str) -> ModelRequest {
    ModelRequest {
        model: model.into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hello")],
        ..ModelRequest::default()
    }
}

fn store() -> Arc<dyn SecretStore> {
    let store = MemoryStore::new();
    store.set("gw", &Secret::new("sk-gw-0123456789abcdefghij")).unwrap();
    Arc::new(store)
}

fn messages_stream() -> ResponseTemplate {
    let events = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"model\":\"claude-x\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n\
event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":2}}\n\n\
event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    ResponseTemplate::new(200).set_body_raw(events, "text/event-stream")
}

async fn setup(extra: &str) -> (MockServer, ranzip_providers::Router) {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/messages")).respond_with(messages_stream()).mount(&server).await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"gw\"\nkind = \"anthropic-compatible\"\nbase_url = \"{}\"\n{extra}\n\
[[model]]\nprovider = \"gw\"\nid = \"claude-x\"\ncontext_window = 200000\nmax_output = 64000\ntools = true\nthinking = true\n",
        server.uri()
    ))
    .unwrap();
    let router = build_router(&config, store(), None, false).unwrap();
    (server, router)
}

async fn sent_body(server: &MockServer) -> Value {
    serde_json::from_slice(&server.received_requests().await.unwrap()[0].body).unwrap()
}

#[test]
fn a_selector_names_a_variant_and_refuses_bad_ones() {
    assert_eq!(
        Selector::parse("anthropic/claude-sonnet-5-5#high").unwrap(),
        Selector::Model {
            provider: "anthropic".into(),
            model: "claude-sonnet-5-5".into(),
            variant: Some("high".into())
        }
    );
    assert!(Selector::parse("anthropic/m#").is_err(), "an empty variant");
    assert!(Selector::parse("anthropic/#high").is_err(), "no model before the #");
    assert!(Selector::parse("anthropic/m#Not Ok").is_err(), "a name with spaces and capitals");
}

#[test]
fn variants_in_the_file_are_checked() {
    let base = "[[provider]]\nname = \"gw\"\nkind = \"openai-chat\"\nbase_url = \"https://example.com/v1\"\n";
    let bad_budget = format!("{base}[[provider.variant]]\nname = \"deep\"\nthinking_budget = 0\n");
    assert!(ProvidersConfig::parse(&bad_budget).unwrap_err().contains("thinking budget"));
    let reserved = format!("{base}[[provider.variant]]\nname = \"x\"\n[provider.variant.body]\nmessages = []\n");
    assert!(ProvidersConfig::parse(&reserved).unwrap_err().contains("Ranzip sets it"));
    let twice = format!("{base}[[provider.variant]]\nname = \"x\"\n[[provider.variant]]\nname = \"x\"\n");
    assert!(ProvidersConfig::parse(&twice).unwrap_err().contains("listed twice"));
    let upper = format!("{base}[[provider.variant]]\nname = \"Deep\"\n");
    assert!(ProvidersConfig::parse(&upper).unwrap_err().contains("not a variant name"));
}

#[tokio::test]
async fn an_unknown_variant_is_refused_before_anything_is_sent() {
    let (server, router) = setup("").await;
    let error = router.generate(request("gw/claude-x#deep"), CancellationToken::new()).await.unwrap_err();
    assert_eq!(error.kind(), ModelErrorKind::Invalid);
    assert!(error.to_string().contains("no variant called “deep”"), "{error}");
    assert!(server.received_requests().await.unwrap().is_empty());
}

#[tokio::test]
async fn a_built_in_effort_level_sets_the_effort_of_the_call() {
    let (server, router) = setup("").await;
    router.generate(request("gw/claude-x#max"), CancellationToken::new()).await.unwrap();
    assert_eq!(sent_body(&server).await["output_config"]["effort"], "max");
}

#[tokio::test]
async fn the_models_variant_is_laid_over_the_providers_which_is_laid_over_the_built_in() {
    let (server, router) = setup(
        "[[provider.variant]]\nname = \"high\"\neffort = \"low\"\nthinking_budget = 2000\n[provider.variant.body]\nmetadata = {a = 1, b = 1}\n\n",
    )
    .await;
    // Provider-level: `high` now means low effort with a budget.
    router.generate(request("gw/claude-x#high"), CancellationToken::new()).await.unwrap();
    let body = sent_body(&server).await;
    assert_eq!(body["output_config"]["effort"], "low", "the provider's variant replaced the built-in effort");
    assert_eq!(body["thinking"], json!({"type": "enabled", "budget_tokens": 2000}));
    assert_eq!(body["metadata"], json!({"a": 1, "b": 1}));
    assert_eq!(body["model"], "claude-x", "the variant is not part of the model id");
}

#[tokio::test]
async fn a_model_variant_wins_over_a_provider_variant_of_the_same_name() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).and(path("/v1/messages")).respond_with(messages_stream()).mount(&server).await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"gw\"\nkind = \"anthropic-compatible\"\nbase_url = \"{}\"\n\
[[provider.variant]]\nname = \"fast\"\neffort = \"low\"\nthinking_budget = 1000\n\
[[model]]\nprovider = \"gw\"\nid = \"claude-x\"\ncontext_window = 200000\nmax_output = 64000\ntools = true\n\
[[model.variant]]\nname = \"fast\"\nthinking_budget = 4000\n",
        server.uri()
    ))
    .unwrap();
    let router = build_router(&config, store(), None, false).unwrap();
    router.generate(request("gw/claude-x#fast"), CancellationToken::new()).await.unwrap();
    let body = sent_body(&server).await;
    assert_eq!(body["thinking"]["budget_tokens"], 4000, "the model's budget wins");
    assert_eq!(body["output_config"]["effort"], "low", "what the model leaves out comes from the provider");
}
