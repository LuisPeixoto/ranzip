//! Finding local servers and remembering what they listed.

use std::sync::Arc;

use ranzip_connect::{Connect, detect_at};
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{EnvStore, ProviderKind, ProvidersConfig};
use ranzip_store::SqliteAccountStore;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

async fn lm_studio() -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v0/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
            {"id": "qwen3-8b", "type": "llm", "max_context_length": 8192},
            {"id": "embedder", "type": "embeddings", "max_context_length": 512}
        ]})))
        .up_to_n_times(1)
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_server_that_answers_is_found_with_its_chat_models_and_one_that_does_not_is_not() {
    let lm = lm_studio().await;
    let html = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>not an api</html>"))
        .mount(&html)
        .await;
    let nothing = MockServer::start().await;
    let closed = nothing.uri();
    drop(nothing);
    let found = detect_at(
        &[
            (ProviderKind::Lmstudio, format!("{}/v1", lm.uri())),
            (ProviderKind::Vllm, format!("{}/v1", html.uri())),
            (ProviderKind::Vllm, format!("{closed}/v1")),
        ],
        &CancellationToken::new(),
    )
    .await;
    assert_eq!(found.len(), 1, "only the real server");
    assert_eq!(found[0].kind, ProviderKind::Lmstudio);
    assert_eq!(found[0].models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["qwen3-8b"]);
    let config = found[0].provider_config();
    assert_eq!(config.name, "lmstudio");
    assert_eq!(config.base_url.as_deref(), Some(format!("{}/v1", lm.uri()).as_str()));
}

#[tokio::test]
async fn the_last_good_list_is_used_while_the_server_is_off_and_said_to_be_old() {
    let lm = lm_studio().await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"lmstudio\"\nkind = \"lmstudio\"\nbase_url = \"{}/v1\"\n",
        lm.uri()
    ))
    .unwrap();
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    let router = ranzip_connect::build_router(&config, &connect, None, false).unwrap();
    let first = connect.discover(&router, &CancellationToken::new()).await;
    let listing = first.iter().find(|l| l.provider == "lmstudio").unwrap();
    assert_eq!(listing.models.as_ref().unwrap().len(), 1);
    assert_eq!(listing.stale_since_ms, None);

    // The server is off now: it answered once, and every later request finds nothing.
    let _keep = lm;
    let second = connect.discover(&router, &CancellationToken::new()).await;
    let listing = second.iter().find(|l| l.provider == "lmstudio").unwrap();
    assert_eq!(listing.models.as_ref().unwrap()[0].id, "qwen3-8b", "the last good list");
    assert!(listing.stale_since_ms.is_some(), "and it says it is old");
    assert!(router.known_models().iter().any(|m| m.id == "qwen3-8b"), "the router still knows the model");
}

#[tokio::test]
async fn a_server_that_was_never_seen_has_no_list_to_fall_back_to() {
    let gone = MockServer::start().await;
    let address = gone.uri();
    drop(gone);
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"vllm\"\nkind = \"vllm\"\nbase_url = \"{address}/v1\"\n"
    ))
    .unwrap();
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    let router = ranzip_connect::build_router(&config, &connect, None, false).unwrap();
    let found = connect.discover(&router, &CancellationToken::new()).await;
    let listing = found.iter().find(|l| l.provider == "vllm").unwrap();
    assert!(listing.models.is_err());
}

#[tokio::test]
async fn the_models_of_the_local_servers_are_learned_and_stay_after_the_settings_change() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": [{"id": "my-own-model", "object": "model"}]})),
        )
        .mount(&server)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"lmstudio\"\nkind = \"lmstudio\"\nbase_url = \"{}/v1\"\n",
        server.uri()
    ))
    .unwrap();
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    let router = ranzip_connect::build_router(&config, &connect, None, false).unwrap();
    let offered = || router.usable_models(&[]).into_iter().any(|m| m.selector == "lmstudio/my-own-model");
    assert!(!offered(), "the catalogue does not know it");
    connect.learn_local(&router, &CancellationToken::new()).await;
    assert!(offered(), "the server said it has it");
    ranzip_connect::reload_router(&router, &config, &connect, None).unwrap();
    assert!(offered(), "and a change of settings does not forget it");
}
