//! What the access editor shows (ADR-0083): the tools there are, what the policy answers about those an agent reaches, and
//! every entry that is wrong or points at nothing.

use std::sync::Arc;

use ranzip_core::{
    AgentPermissions, AgentSlug, AgentSpec, IntegrationStore, McpTransport, NewMcpServer, ObservedTool,
    PermissionLevel, PinAction, TenantId, Timestamp, Tool, ToolContext, ToolError, ToolSpec,
};
use ranzip_hub::Hub;
use ranzip_hub::access::{AccessReview, Outcome, ProblemKind};
use ranzip_providers::MemoryStore as Secrets;
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use ranzip_sim::DemoModel;
use serde_json::{Value, json};

const NOW: Timestamp = Timestamp(1_000);

/// Stands for a tool that a database connection gives.
struct Query(ToolSpec);

impl Query {
    fn new() -> Self {
        Self(ToolSpec::new("db.query", "Query", "Run a query", json!({"type": "object"})))
    }
}

#[async_trait::async_trait]
impl Tool for Query {
    fn spec(&self) -> &ToolSpec {
        &self.0
    }

    async fn call(&self, _: &ToolContext, _: Value) -> Result<Value, ToolError> {
        Ok(Value::Null)
    }
}

struct World {
    hub: Hub,
    engine: Engine,
    _dir: tempfile::TempDir,
}

/// A server `tickets` with an approved read (`get`), an approved write (`comment`) and one waiting for review (`delete`).
async fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let registry = Arc::new(InMemoryToolRegistry::new());
    ranzip_tools::register_builtin(
        &*registry,
        &ranzip_tools::BuiltinConfig { notes_file: dir.path().join("notes.json") },
    )
    .unwrap();
    ranzip_core::ToolRegistry::register(&*registry, Arc::new(Query::new())).unwrap();
    let hub = Hub::open(dir.path(), TenantId::local(), Arc::new(Secrets::new()), registry.clone()).unwrap();
    let transport =
        McpTransport::Http { url: "https://tickets.example.com/mcp".into(), auth: ranzip_core::HttpAuth::None };
    let server =
        hub.store.add_mcp_server(&TenantId::local(), NewMcpServer { name: "tickets".into(), transport }, NOW).await;
    let server = server.unwrap();
    let observed = |name: &str, read_only: bool| ObservedTool {
        name: name.into(),
        hash: format!("hash-{name}"),
        definition: json!({"name": name, "description": "A ticket tool", "inputSchema": {"type": "object"},
            "annotations": {"readOnlyHint": read_only}}),
    };
    let listed = vec![observed("get", true), observed("comment", false), observed("delete", false)];
    hub.store.observe_tools(&TenantId::local(), server.id, listed, NOW).await.unwrap();
    for tool in ["get", "comment"] {
        hub.store.review_tool(&TenantId::local(), server.id, tool, PinAction::approve(), "ada", NOW).await.unwrap();
    }
    let on = ranzip_core::McpServer { enabled: true, ..server };
    hub.store.update_mcp_server(&TenantId::local(), on, NOW).await.unwrap();
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(DemoModel::new())).tools(registry).build();
    World { hub, engine, _dir: dir }
}

fn spec(change: impl FnOnce(&mut AgentSpec)) -> AgentSpec {
    let mut spec = AgentSpec::new(AgentSlug::new("helper").unwrap(), "Helper", "demo");
    spec.instructions = "Help.".into();
    change(&mut spec);
    spec
}

async fn review(w: &World, spec: AgentSpec) -> AccessReview {
    w.hub.review_access(&spec, &["OPS".to_string()], &w.engine).await.unwrap()
}

fn outcome(review: &AccessReview, id: &str) -> Option<Outcome> {
    review.tools.iter().find(|t| t.id == id).map(|t| t.outcome)
}

#[tokio::test]
async fn the_catalogue_offers_approved_tools_and_counts_those_waiting() {
    let w = world().await;
    let catalog = w.hub.access_catalog().await.unwrap();
    let server = &catalog.servers[0];
    assert_eq!((server.name.as_str(), server.enabled, server.waiting_review), ("tickets", true, 1));
    let ids: Vec<&str> = server.tools.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, ["mcp.tickets.comment", "mcp.tickets.get"]);
    assert!(server.tools[1].read_only && server.tools[1].asks, "an untrusted read still asks");
    assert_eq!(server.tools[1].description, "A ticket tool", "without the label the model reads");
    assert!(
        catalog.tools.iter().any(|t| t.id == "notes.put") && !catalog.tools.iter().any(|t| t.id.starts_with("mcp."))
    );
}

#[tokio::test]
async fn each_tool_says_what_the_policy_will_do_with_it() {
    let w = world().await;
    let base = |level: PermissionLevel, never: &[&str]| {
        let never: Vec<String> = never.iter().map(|s| s.to_string()).collect();
        spec(|s| {
            s.tools = vec!["math.evaluate".into(), "notes.put".into()];
            s.access = vec!["mcp:tickets".into()];
            s.permissions = Some(AgentPermissions { level, never, ..AgentPermissions::default() });
        })
    };
    let free = review(&w, base(PermissionLevel::ReadFreely, &[])).await;
    assert_eq!(outcome(&free, "math.evaluate"), Some(Outcome::Runs));
    assert_eq!(outcome(&free, "mcp.tickets.get"), Some(Outcome::Runs));
    assert_eq!(outcome(&free, "mcp.tickets.comment"), Some(Outcome::Asks));
    assert_eq!(outcome(&free, "mcp.tickets.delete"), None, "not approved, so not offered");
    assert_eq!(outcome(&free, "json.query"), None, "not named by the agent");
    assert!(free.problems.is_empty(), "{:?}", free.problems);

    let suggest = review(&w, base(PermissionLevel::Suggest, &["mcp.tickets.get"])).await;
    assert_eq!(outcome(&suggest, "mcp.tickets.get"), Some(Outcome::Off));
    assert_eq!(outcome(&suggest, "mcp.tickets.comment"), Some(Outcome::Proposes));
    let trusted = review(&w, base(PermissionLevel::Trusted, &[])).await;
    assert_eq!(outcome(&trusted, "mcp.tickets.comment"), Some(Outcome::Runs));
}

#[tokio::test]
async fn every_entry_that_will_not_do_what_it_says_is_named() {
    let w = world().await;
    let wrong = spec(|s| {
        s.tools = vec![
            "math.evaluate".into(),
            "Bad Tool".into(),
            "nothing.here".into(),
            "mcp.gone.read".into(),
            "mcp.tickets.delete".into(),
        ];
        s.access = [
            "mcp:gone",
            "mcp:tickets",
            "agent:ghost",
            "agent:*",
            "project:OPS",
            "project:NONE",
            "db:warehouse",
            "repo:acme/api",
            "jira:ENG",
            "chat:slack:#alerts",
            "http:example.com",
            "read:docs/*",
            "everything",
        ]
        .map(String::from)
        .to_vec();
        s.permissions = Some(AgentPermissions { never: vec!["mcp.gone.*".into()], ..AgentPermissions::default() });
    });
    let found: Vec<(&str, String, ProblemKind)> =
        review(&w, wrong).await.problems.into_iter().map(|p| (p.list, p.entry, p.kind)).collect();
    use ProblemKind::*;
    let expected: Vec<(&str, String, ProblemKind)> = [
        ("tools", "Bad Tool", Invalid),
        ("tools", "nothing.here", UnknownTool),
        ("tools", "mcp.gone.read", MissingServer),
        ("tools", "mcp.tickets.delete", Unreviewed),
        ("access", "mcp:gone", MissingServer),
        ("access", "agent:ghost", MissingAgent),
        ("access", "project:NONE", MissingProject),
        ("access", "db:warehouse", MissingConnection),
        ("access", "repo:acme/api", MissingConnection),
        ("access", "jira:ENG", MissingConnection),
        ("access", "chat:slack:#alerts", MissingConnection),
        ("access", "everything", Invalid),
        ("never", "mcp.gone.*", MissingServer),
    ]
    .map(|(list, entry, kind)| (list, entry.to_string(), kind))
    .to_vec();
    assert_eq!(found, expected);
}

#[tokio::test]
async fn what_points_at_nothing_reaches_nothing() {
    let w = world().await;
    let found = review(&w, spec(|s| s.access = vec!["db:warehouse".into()])).await;
    assert_eq!(found.problems[0].kind, ProblemKind::MissingConnection);
    assert_eq!(outcome(&found, "db.query"), None, "no connection, so the tool is not counted");
}

#[tokio::test]
async fn the_tools_of_a_server_that_is_off_are_shown_blocked() {
    let w = world().await;
    assert!(!w.hub.set_enabled("tickets", false).await.unwrap().enabled);
    let off = spec(|s| {
        s.tools = vec!["mcp.tickets.comment".into()];
        s.access = vec!["mcp:tickets".into()];
    });
    let found = review(&w, off).await;
    assert_eq!(outcome(&found, "mcp.tickets.get"), Some(Outcome::Blocked));
    assert_eq!(outcome(&found, "mcp.tickets.comment"), Some(Outcome::Blocked));
    let kinds: Vec<(&str, ProblemKind)> = found.problems.iter().map(|p| (p.list, p.kind)).collect();
    assert_eq!(kinds, [("tools", ProblemKind::ServerOff), ("access", ProblemKind::ServerOff)]);
}
