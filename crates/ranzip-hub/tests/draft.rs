//! Drafting an agent through the hub: what leaves for the model, what comes back, and that nothing is saved.

use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use ranzip_core::{
    AgentStore, FinishReason, IntegrationStore, McpTransport, ModelError, ModelErrorKind, ModelGateway, ModelRequest,
    ModelResponse, NewMcpServer, ObservedTool, PinAction, TenantId, Timestamp, Usage,
};
use ranzip_hub::Hub;
use ranzip_providers::MemoryStore as Secrets;
use ranzip_runtime::InMemoryToolRegistry;
use serde_json::json;
use tokio_util::sync::CancellationToken;

const NOW: Timestamp = Timestamp(1_000);

/// Answers every call with the same words, and keeps what it was sent.
struct Scripted {
    reply: Result<String, String>,
    sent: Mutex<Vec<ModelRequest>>,
}

impl Scripted {
    fn says(reply: impl Into<String>) -> Self {
        Self { reply: Ok(reply.into()), sent: Mutex::default() }
    }

    fn asked(&self) -> String {
        self.sent.lock().unwrap()[0].messages[1].content.clone()
    }
}

#[async_trait]
impl ModelGateway for Scripted {
    async fn generate(&self, request: ModelRequest, _: CancellationToken) -> Result<ModelResponse, ModelError> {
        self.sent.lock().unwrap().push(request);
        match &self.reply {
            Ok(text) => Ok(ModelResponse {
                model: "drafter".into(),
                provider: Some("acme".into()),
                account: None,
                route: Default::default(),
                text: text.clone(),
                reasoning: None,
                tool_calls: Vec::new(),
                native: None,
                usage: Usage { cost_micros: 1_200, ..Usage::default() },
                finish: FinishReason::Stop,
            }),
            Err(why) => Err(ModelError::provider(ModelErrorKind::Unavailable, why.clone())),
        }
    }
}

fn reply(name: &str) -> String {
    json!({"name": name, "description": "Answers tickets.", "instructions": "You answer tickets.", "emoji": "🎫",
        "color": "info", "level": "read_freely", "read_files": false, "run_python": false,
        "servers": ["tickets", "quiet"], "sites": [], "needs": ["Sending e-mail."]})
    .to_string()
}

/// A hub with a server `tickets` that is on and approved, and a server `quiet` that is turned off.
async fn world() -> (Hub, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let registry = Arc::new(InMemoryToolRegistry::new());
    let hub = Hub::open(dir.path(), TenantId::local(), Arc::new(Secrets::new()), registry).unwrap();
    for (name, on) in [("tickets", true), ("quiet", false)] {
        let transport =
            McpTransport::Http { url: format!("https://{name}.example.com/mcp"), auth: ranzip_core::HttpAuth::None };
        let new = NewMcpServer { name: name.into(), transport };
        let server = hub.store.add_mcp_server(&TenantId::local(), new, NOW).await.unwrap();
        let observed = ObservedTool {
            name: "get".into(),
            hash: "hash-get".into(),
            definition: json!({"name": "get", "description": "Read", "inputSchema": {"type": "object"}}),
        };
        hub.store.observe_tools(&TenantId::local(), server.id, vec![observed], NOW).await.unwrap();
        hub.store.review_tool(&TenantId::local(), server.id, "get", PinAction::approve(), "ada", NOW).await.unwrap();
        let server = ranzip_core::McpServer { enabled: on, ..server };
        hub.store.update_mcp_server(&TenantId::local(), server, NOW).await.unwrap();
    }
    (hub, dir)
}

async fn draft(hub: &Hub, asked: &str, model: &Scripted) -> Result<ranzip_hub::draft::DraftedAgent, String> {
    hub.draft_agent(asked, "test/drafter", model, &CancellationToken::new()).await.map_err(|e| e.to_string())
}

#[tokio::test]
async fn a_draft_uses_what_there_is_and_saves_nothing() {
    let (hub, _dir) = world().await;
    let model = Scripted::says(reply("Ticket Helper"));
    let made = draft(&hub, "Answer my tickets", &model).await.unwrap();
    assert_eq!(made.spec.slug.as_str(), "ticket-helper");
    assert_eq!(made.spec.access, ["mcp:tickets"], "a server that is off is not offered");
    assert_eq!(made.dropped, [ranzip_agents::draft::Dropped::Server("quiet".into())]);
    assert_eq!((made.model.as_str(), made.cost_micros), ("acme/drafter", 1_200));
    assert_eq!(made.needs, ["Sending e-mail."]);
    assert!(
        model.asked().contains("tickets: mcp.tickets.get") && !model.asked().contains("quiet"),
        "{}",
        model.asked()
    );
    assert!(hub.agents.agents(&TenantId::local(), true).await.unwrap().is_empty(), "nothing is saved");
}

#[tokio::test]
async fn the_short_name_never_collides() {
    let (hub, _dir) = world().await;
    let model = Scripted::says(reply("Ticket Helper"));
    for expected in ["ticket-helper", "ticket-helper-2", "ticket-helper-3"] {
        let made = draft(&hub, "x", &model).await.unwrap();
        assert_eq!(made.spec.slug.as_str(), expected);
        hub.create_agent(made.spec, None).await.unwrap();
    }
}

#[tokio::test]
async fn a_credential_in_the_description_does_not_leave() {
    let (hub, _dir) = world().await;
    let model = Scripted::says(reply("Helper"));
    draft(&hub, "Use the key sk-abcdefghijklmnopqrstuvwxyz0123456789 to answer", &model).await.unwrap();
    assert!(!model.asked().contains("sk-abcdefghij"), "{}", model.asked());
}

#[tokio::test]
async fn what_cannot_be_drafted_is_said_and_no_call_is_made_for_nothing() {
    let (hub, _dir) = world().await;
    let model = Scripted::says("I would rather not.");
    assert!(draft(&hub, "  ", &model).await.unwrap_err().contains("Describe"));
    assert!(draft(&hub, &"x".repeat(4_001), &model).await.unwrap_err().contains("4000"));
    assert!(model.sent.lock().unwrap().is_empty());
    assert!(draft(&hub, "x", &model).await.unwrap_err().contains("did not answer with a draft"));
    let down = Scripted { reply: Err("the provider is down".into()), sent: Mutex::default() };
    assert!(draft(&hub, "x", &down).await.unwrap_err().contains("the provider is down"));
}
