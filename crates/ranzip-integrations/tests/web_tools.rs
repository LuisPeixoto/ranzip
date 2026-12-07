//! `web.search` and `web.read` (ADR-0095): what they refuse before touching the network, how a page becomes text, and that a search
//! only goes to a service a person connected and the run may reach.

use std::sync::Arc;

use ranzip_core::{
    ConnectionKind, ExecutionId, Grants, IntegrationStore, NewConnection, Secret, TenantId, Timestamp, Tool,
    ToolContext, ToolError, network_grant,
};
use ranzip_integrations::{secret_name, web_tools};
use ranzip_providers::{MemoryStore, SecretStore};
use ranzip_store::SqliteIntegrationStore;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct Rig {
    store: Arc<SqliteIntegrationStore>,
    secrets: Arc<MemoryStore>,
    tools: Vec<Arc<dyn Tool>>,
}

fn rig() -> Rig {
    let store = Arc::new(SqliteIntegrationStore::open_in_memory().unwrap());
    let secrets = Arc::new(MemoryStore::new());
    let tools = web_tools(store.clone(), secrets.clone());
    Rig { store, secrets, tools }
}

impl Rig {
    async fn call(&self, id: &str, grants: Grants, args: Value) -> Result<Value, ToolError> {
        let tool = self.tools.iter().find(|t| t.spec().id == id).unwrap();
        let ctx = ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ranzip_core::ToolCallId("c".into()),
            grants,
            cancel: CancellationToken::new(),
            workspace_root: None,
            conversation: None,
            agent: None,
            host: None,
        };
        tool.call(&ctx, args).await
    }

    async fn connect(&self, host: &str) {
        let connection = self
            .store
            .add_connection(
                &TenantId::local(),
                NewConnection {
                    kind: ConnectionKind::Http,
                    name: "search".into(),
                    settings: json!({"host": host, "auth": "header", "header": "X-Subscription-Token"}),
                    has_secret: true,
                },
                Timestamp(1),
            )
            .await
            .unwrap();
        self.secrets.set(&secret_name(connection.id), &Secret::new("the-key")).unwrap();
    }
}

fn grants(hosts: &[&str]) -> Grants {
    hosts.iter().fold(Grants::none(), |g, h| g.with(network_grant(h).unwrap()))
}

fn message(error: ToolError) -> String {
    match error {
        ToolError::Failed(m) | ToolError::Retryable(m) => m,
    }
}

#[test]
fn both_tools_only_read_and_say_they_reach_outside_so_no_envelope_treats_them_as_local() {
    let rig = rig();
    let ids: Vec<&str> = rig.tools.iter().map(|t| t.spec().id.as_str()).collect();
    assert_eq!(ids, ["web.search", "web.read"]);
    for tool in &rig.tools {
        let a = tool.spec().annotations;
        assert!(a.read_only && a.open_world && !tool.spec().requires_approval, "{}", tool.spec().id);
    }
}

#[tokio::test]
async fn a_page_of_a_granted_host_is_read_as_text() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/page"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            "<html><head><title>Docs</title><script>evil()</script></head><body><h1>Guide</h1><p>Some <b>important</b> words.</p></body></html>",
            "text/html; charset=utf-8",
        ))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/data"))
        .respond_with(ResponseTemplate::new(200).set_body_raw("{\"a\": 1}", "application/json"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/missing"))
        .respond_with(ResponseTemplate::new(404).set_body_string("nothing"))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/image"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(vec![0u8, 1, 2], "image/png"))
        .mount(&server)
        .await;
    let rig = rig();
    let page =
        rig.call("web.read", grants(&["127.0.0.1"]), json!({"url": format!("{}/page", server.uri())})).await.unwrap();
    let text = page["text"].as_str().unwrap();
    assert!(
        text.contains("Guide") && text.contains("important") && !text.contains("<b>") && !text.contains("evil()"),
        "{text}"
    );
    assert_eq!((page["status"].clone(), page["truncated"].clone()), (json!(200), json!(false)));
    let short = rig
        .call("web.read", grants(&["127.0.0.1"]), json!({"url": format!("{}/page", server.uri()), "max_chars": 5}))
        .await
        .unwrap();
    assert_eq!((short["text"].as_str().unwrap().chars().count(), short["truncated"].clone()), (5, json!(true)));
    let data =
        rig.call("web.read", grants(&["127.0.0.1"]), json!({"url": format!("{}/data", server.uri())})).await.unwrap();
    assert_eq!(data["text"], "{\"a\": 1}", "text that is not a page comes as it is");
    let gone = rig.call("web.read", grants(&["127.0.0.1"]), json!({"url": format!("{}/missing", server.uri())})).await;
    assert!(message(gone.unwrap_err()).contains("404"));
    let image = rig.call("web.read", grants(&["127.0.0.1"]), json!({"url": format!("{}/image", server.uri())})).await;
    assert!(message(image.unwrap_err()).contains("not shown"));
}

#[tokio::test]
async fn nothing_is_read_that_the_run_may_not_reach_and_a_bad_call_is_refused_before_the_network() {
    let rig = rig();
    let error = rig.call("web.read", Grants::none(), json!({"url": "https://docs.rs/x"})).await.unwrap_err();
    assert!(message(error).contains("http:docs.rs"));
    for bad in [
        json!({"url": "https://docs.rs/x", "shell": true}),
        json!({"url": "https://docs.rs/x", "max_chars": 0}),
        json!({"url": "ftp://docs.rs/x"}),
        json!({"url": "https://169.254.169.254/"}),
        json!({}),
    ] {
        assert!(rig.call("web.read", grants(&["*"]), bad.clone()).await.is_err(), "{bad}");
    }
}

#[tokio::test]
async fn a_search_needs_a_service_a_person_connected_and_a_host_the_run_may_reach() {
    let rig = rig();
    let none =
        message(rig.call("web.search", grants(&["api.search.brave.com"]), json!({"query": "rust"})).await.unwrap_err());
    assert!(none.contains("No search service is connected") && none.contains("api.search.brave.com"), "{none}");
    rig.connect("api.search.brave.com").await;
    let not_granted = message(rig.call("web.search", Grants::none(), json!({"query": "rust"})).await.unwrap_err());
    assert!(
        not_granted.contains("no permission to reach api.search.brave.com")
            && not_granted.contains("network http:api.search.brave.com"),
        "{not_granted}"
    );
    // A host that is not a search service is never searched, however it is connected.
    let other = self::rig();
    other.connect("search.example.com").await;
    let unknown = message(other.call("web.search", grants(&["*"]), json!({"query": "rust"})).await.unwrap_err());
    assert!(unknown.contains("No search service is connected"), "{unknown}");
}

#[tokio::test]
async fn a_search_is_asked_for_in_one_way_and_nothing_odd() {
    let rig = rig();
    rig.connect("api.search.brave.com").await;
    let g = grants(&["api.search.brave.com"]);
    for bad in [
        json!({}),
        json!({"query": ""}),
        json!({"query": "   "}),
        json!({"query": "a\nb"}),
        json!({"query": "x".repeat(401)}),
        json!({"query": "x", "count": 0}),
        json!({"query": "x", "count": 11}),
        json!({"query": "x", "count": "5"}),
        json!({"query": "x", "freshness": "day"}),
        json!({"query": 7}),
    ] {
        let error = rig.call("web.search", g.clone(), bad.clone()).await.unwrap_err();
        let said = message(error);
        assert!(!said.contains("No search service") && !said.contains("no permission"), "{bad}: {said}");
    }
    let tool = rig.tools.iter().find(|t| t.spec().id == "web.search").unwrap();
    let card = tool.describe_call(&json!({"query": "token ghp_abcdefghijklmnopqrstuvwxyz0123456789"})).unwrap();
    assert!(card.starts_with("Search the web for") && !card.contains("ghp_abcdefghij"), "{card}");
}
