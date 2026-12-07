//! Per-provider settings: extra headers and body fields, timeouts, the anthropic-compatible kind, and the policy.
//! The refusals come first.

use std::sync::Arc;
use std::time::Duration;

use ranzip_core::{ExecutionId, Message, ModelErrorKind, ModelGateway, ModelRequest, Secret};
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{ProvidersConfig, build_router};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn refused(text: &str) -> String {
    ProvidersConfig::parse(text).expect_err("this file must be refused")
}

fn request(model: &str) -> ModelRequest {
    ModelRequest {
        model: model.into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hello")],
        ..ModelRequest::default()
    }
}

fn store(names: &[&str]) -> Arc<dyn SecretStore> {
    let store = MemoryStore::new();
    for name in names {
        store.set(name, &Secret::new(format!("secret-value-{name}-0123456789"))).unwrap();
    }
    Arc::new(store)
}

fn chat_answer() -> ResponseTemplate {
    let body = "data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\n\
data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\n\
data: [DONE]\n\n";
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

#[test]
fn a_header_that_holds_a_credential_must_refer_to_it() {
    let literal = refused(
        "[[provider]]\nname = \"p\"\nkind = \"openai-chat\"\nbase_url = \"https://example.com/v1\"\n[provider.headers]\nx-api-key = \"abc\"\n",
    );
    assert!(literal.contains("{env:NAME}"), "{literal}");
    let named = refused(
        "[[provider]]\nname = \"p\"\nkind = \"openai-chat\"\nbase_url = \"https://example.com/v1\"\n[provider.headers]\nauthorization = \"Bearer abc\"\n",
    );
    assert!(named.contains("must not hold keys"), "{named}");
    ProvidersConfig::parse(
        "[[provider]]\nname = \"p\"\nkind = \"openai-chat\"\nbase_url = \"https://example.com/v1\"\n[provider.headers]\nx-api-key = \"{env:EXAMPLE_KEY}\"\nx-team = \"blue\"\n",
    )
    .expect("a reference and a plain header are fine");
}

#[test]
fn bad_references_headers_bodies_and_timeouts_are_refused() {
    let base = "[[provider]]\nname = \"p\"\nkind = \"openai-chat\"\nbase_url = \"https://example.com/v1\"\n";
    assert!(
        refused(&format!("{base}[provider.headers]\nx-a = \"{{env:bad name}}\"\n")).contains("environment variable")
    );
    assert!(refused(&format!("{base}[provider.headers]\nx-a = \"{{secret:Bad Name}}\"\n")).contains("secret"));
    assert!(
        refused(&format!("{base}[provider.headers]\nhost = \"evil.example\"\n")).contains("Ranzip sets this header")
    );
    assert!(refused(&format!("{base}[provider.headers]\n\"x a\" = \"1\"\n")).contains("not a header name"));
    assert!(refused(&format!("{base}[provider.body]\nmodel = \"other\"\n")).contains("set by Ranzip"));
    assert!(refused(&format!("{base}[provider.timeout]\ntotal_ms = 5\n")).contains("between 100 ms and one hour"));
    assert!(
        refused(&format!("{base}[provider.timeout]\ntotal_ms = 90000000\n")).contains("between 100 ms and one hour")
    );
}

#[test]
fn an_anthropic_compatible_provider_needs_its_own_address() {
    let text = refused("[[provider]]\nname = \"gw\"\nkind = \"anthropic-compatible\"\n");
    assert!(text.contains("needs its address"), "{text}");
}

#[test]
fn the_policy_names_real_providers_only() {
    assert!(refused("[policy]\ndeny_providers = [\"Not A Slug\"]\n").contains("not a valid provider name"));
}

#[tokio::test]
async fn extra_headers_and_body_fields_are_sent_and_secrets_stay_out_of_errors() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("x-team", "blue"))
        .and(header("x-gateway-token", "secret-value-gateway-0123456789"))
        .respond_with(chat_answer())
        .mount(&server)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"gw\"\nkind = \"openai-chat\"\nbase_url = \"{}/v1\"\nenabled = true\n\
[provider.headers]\nx-team = \"blue\"\nx-gateway-token = \"{{secret:gateway}}\"\n\
[provider.body]\nsafety_identifier = \"ranzip\"\n\
[[model]]\nprovider = \"gw\"\nid = \"m\"\ncontext_window = 32000\nmax_output = 4000\ntools = true\n",
        server.uri()
    ))
    .unwrap();
    let router = build_router(&config, store(&["gw", "gateway"]), None, false).unwrap();
    let answer = router.generate(request("gw/m"), CancellationToken::new()).await.unwrap();
    assert_eq!(answer.text, "ok");
    let received = &server.received_requests().await.unwrap()[0];
    let body: serde_json::Value = serde_json::from_slice(&received.body).unwrap();
    assert_eq!(body["safety_identifier"], "ranzip", "an extra body field is laid over the request");
    assert_eq!(body["model"], "m", "the fields Ranzip sets are kept");

    // A secret that is not in the keychain fails that provider's calls, with a message that names it and holds no value.
    let missing = build_router(&config, store(&["gw"]), None, false).unwrap();
    let error = missing.generate(request("gw/m"), CancellationToken::new()).await.unwrap_err();
    assert_eq!(error.kind(), ModelErrorKind::Auth);
    assert!(error.to_string().contains("gateway"), "{error}");
    assert!(!error.to_string().contains("secret-value"), "{error}");
}

#[tokio::test]
async fn an_environment_reference_that_is_not_set_is_an_auth_error_naming_the_variable() {
    let server = MockServer::start().await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"gw\"\nkind = \"openai-chat\"\nbase_url = \"{}/v1\"\n[provider.headers]\nx-token = \"{{env:RANZIP_TEST_NEVER_SET_VARIABLE}}\"\n\
[[model]]\nprovider = \"gw\"\nid = \"m\"\ncontext_window = 32000\nmax_output = 4000\ntools = true\n",
        server.uri()
    ))
    .unwrap();
    let router = build_router(&config, store(&["gw"]), None, false).unwrap();
    let error = router.generate(request("gw/m"), CancellationToken::new()).await.unwrap_err();
    assert!(error.to_string().contains("RANZIP_TEST_NEVER_SET_VARIABLE"), "{error}");
    assert!(server.received_requests().await.unwrap().is_empty(), "nothing is sent without the header");
}

#[tokio::test]
async fn the_first_answer_timeout_gives_up_on_a_server_that_does_not_start() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(chat_answer().set_delay(Duration::from_millis(1_500)))
        .mount(&server)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"slow\"\nkind = \"openai-chat\"\nbase_url = \"{}/v1\"\n[provider.timeout]\nfirst_answer_ms = 200\n\
[[model]]\nprovider = \"slow\"\nid = \"m\"\ncontext_window = 32000\nmax_output = 4000\ntools = true\n",
        server.uri()
    ))
    .unwrap();
    let router = build_router(&config, store(&["slow"]), None, false).unwrap();
    let started = std::time::Instant::now();
    let error = router.generate(request("slow/m"), CancellationToken::new()).await.unwrap_err();
    assert_eq!(error.kind(), ModelErrorKind::Unavailable);
    assert!(error.to_string().contains("did not start answering in time"), "{error}");
    assert!(started.elapsed() < Duration::from_millis(1_200), "it did not wait for the slow answer");
}

#[tokio::test]
async fn an_anthropic_compatible_server_is_spoken_to_in_the_messages_format_without_the_fallback_beta() {
    let server = MockServer::start().await;
    let events = "event: message_start\ndata: {\"type\":\"message_start\",\"message\":{\"id\":\"m\",\"model\":\"gw-model\",\"usage\":{\"input_tokens\":1,\"output_tokens\":1}}}\n\n\
event: content_block_start\ndata: {\"type\":\"content_block_start\",\"index\":0,\"content_block\":{\"type\":\"text\",\"text\":\"\"}}\n\n\
event: content_block_delta\ndata: {\"type\":\"content_block_delta\",\"index\":0,\"delta\":{\"type\":\"text_delta\",\"text\":\"hi\"}}\n\n\
event: content_block_stop\ndata: {\"type\":\"content_block_stop\",\"index\":0}\n\n\
event: message_delta\ndata: {\"type\":\"message_delta\",\"delta\":{\"stop_reason\":\"end_turn\"},\"usage\":{\"output_tokens\":2}}\n\n\
event: message_stop\ndata: {\"type\":\"message_stop\"}\n\n";
    Mock::given(method("POST"))
        .and(path("/anthropic/v1/messages"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(events, "text/event-stream"))
        .mount(&server)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"gw\"\nkind = \"anthropic-compatible\"\nbase_url = \"{}/anthropic\"\ncache_ttl = \"1h\"\n\
[[model]]\nprovider = \"gw\"\nid = \"gw-model\"\ncontext_window = 200000\nmax_output = 8000\ntools = true\n",
        server.uri()
    ))
    .unwrap();
    let router = build_router(&config, store(&["gw"]), None, false).unwrap();
    let answer = router.generate(request("gw/gw-model"), CancellationToken::new()).await.unwrap();
    assert_eq!(answer.text, "hi");
    let received = &server.received_requests().await.unwrap()[0];
    assert!(received.headers.get("anthropic-beta").is_none(), "the fallback beta is for Anthropic itself");
    let body: serde_json::Value = serde_json::from_slice(&received.body).unwrap();
    assert_eq!(body["cache_control"], json!({"type": "ephemeral", "ttl": "1h"}));
}

#[tokio::test]
async fn the_policy_and_a_disabled_model_keep_a_call_from_reaching_the_server() {
    let server = MockServer::start().await;
    Mock::given(method("POST")).respond_with(chat_answer()).mount(&server).await;
    let provider = format!("[[provider]]\nname = \"gw\"\nkind = \"openai-chat\"\nbase_url = \"{}/v1\"\n", server.uri());
    let model = "[[model]]\nprovider = \"gw\"\nid = \"m\"\ncontext_window = 32000\nmax_output = 4000\ntools = true\n";

    let denied = ProvidersConfig::parse(&format!("[policy]\ndeny_providers = [\"gw\"]\n{provider}{model}")).unwrap();
    let router = build_router(&denied, store(&["gw"]), None, false).unwrap();
    let error = router.generate(request("gw/m"), CancellationToken::new()).await.unwrap_err();
    assert!(error.to_string().contains("policy denies"), "{error}");

    let not_listed =
        ProvidersConfig::parse(&format!("[policy]\nallow_providers = [\"ollama\"]\n{provider}{model}")).unwrap();
    let router = build_router(&not_listed, store(&["gw"]), None, false).unwrap();
    let error = router.generate(request("gw/m"), CancellationToken::new()).await.unwrap_err();
    assert!(error.to_string().contains("policy does not allow"), "{error}");

    let off = ProvidersConfig::parse(&format!("{provider}{model}disabled = true\n")).unwrap();
    let router = build_router(&off, store(&["gw"]), None, false).unwrap();
    let error = router.generate(request("gw/m"), CancellationToken::new()).await.unwrap_err();
    assert!(error.to_string().contains("turned off"), "{error}");

    assert!(server.received_requests().await.unwrap().is_empty(), "no call reached the server");
}
