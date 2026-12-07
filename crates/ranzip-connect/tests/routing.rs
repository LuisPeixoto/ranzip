//! A call goes out with the active account's key, and the answer says which account it used.

use std::sync::Arc;

use ranzip_connect::Connect;
use ranzip_core::{ExecutionId, Message, ModelGateway, ModelRequest, Secret};
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{EnvStore, ProvidersConfig, build_router};
use ranzip_store::SqliteAccountStore;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn answer() -> ResponseTemplate {
    let body = "data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\n\
data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\n\
data: [DONE]\n\n";
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn request() -> ModelRequest {
    ModelRequest {
        model: "gw/m".into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hello")],
        ..ModelRequest::default()
    }
}

#[tokio::test]
async fn the_active_account_key_is_sent_and_its_label_comes_back_and_switching_changes_both() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer sk-work-0123456789"))
        .respond_with(answer())
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/v1/chat/completions"))
        .and(header("authorization", "Bearer sk-home-0123456789"))
        .respond_with(answer())
        .mount(&server)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"gw\"\nkind = \"openai-chat\"\nbase_url = \"{}/v1\"\n\
[[model]]\nprovider = \"gw\"\nid = \"m\"\ncontext_window = 32000\nmax_output = 4000\ntools = true\n",
        server.uri()
    ))
    .unwrap();
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    let work = connect.connect_key("gw", "work", &Secret::new("sk-work-0123456789"), false).unwrap();
    let home = connect.connect_key("gw", "home", &Secret::new("sk-home-0123456789"), false).unwrap();
    let router =
        build_router(&config, connect.secrets(), None, false).unwrap().with_accounts(Arc::new(connect.clone()));

    let first = router.generate(request(), CancellationToken::new()).await.unwrap();
    assert_eq!(first.account.as_deref(), Some("work"));
    connect.use_account(&home.id).unwrap();
    let second = router.generate(request(), CancellationToken::new()).await.unwrap();
    assert_eq!(second.account.as_deref(), Some("home"));
    let _ = work;

    let seen: Vec<String> = server
        .received_requests()
        .await
        .unwrap()
        .iter()
        .map(|r| r.headers.get("authorization").unwrap().to_str().unwrap().to_string())
        .collect();
    assert_eq!(seen, ["Bearer sk-work-0123456789", "Bearer sk-home-0123456789"]);
}
