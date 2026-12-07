//! "Approve, and do not ask again" saves a new version of the agent (ADR-0083), and only when the engine takes the answer.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ranzip_agents::{AgentAsk, ModelResolver};
use ranzip_core::{
    ApprovalDecision, Execution, ExecutionEngine, ExecutionState, TenantId, Tool, ToolAnnotations, ToolContext,
    ToolError, ToolRegistry, ToolSpec,
};
use ranzip_hub::Hub;
use ranzip_providers::MemoryStore as Secrets;
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use ranzip_sim::{ScriptedModel, Turn};
use serde_json::{Value, json};

struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        Ok(vec![(None, model.to_string())])
    }
}

struct Put(ToolSpec);

#[async_trait]
impl Tool for Put {
    fn spec(&self) -> &ToolSpec {
        &self.0
    }

    async fn call(&self, _ctx: &ToolContext, _args: Value) -> Result<Value, ToolError> {
        Ok(json!({"saved": true}))
    }
}

const FILE: &str = "---\nranzip: agent/1\nslug: writer\nname: Writer\nmodels:\n  default: demo\ntools:\n  - notes.put\n---\n\nYou write notes.\n";

async fn waiting(hub: &Hub, engine: &Engine) -> Execution {
    let ask = AgentAsk { prompt: "Note this.".into(), ..AgentAsk::default() };
    let new = hub.prepare_agent_run("writer", None, ask, &Anything).await.unwrap();
    let run = engine.submit(new).await.unwrap();
    settle(engine, run).await
}

async fn settle(engine: &Engine, run: Execution) -> Execution {
    tokio::time::timeout(Duration::from_secs(10), engine.settle(&TenantId::local(), run.id)).await.unwrap().unwrap()
}

async fn answer(hub: &Hub, engine: &Engine, run: &Execution, automatic: bool) -> Result<Option<u32>, String> {
    let approval = engine.detail(&TenantId::local(), run.id).await.unwrap().approvals.pop().unwrap();
    let decision = ApprovalDecision {
        approve: true,
        decided_by: "ada".into(),
        note: None,
        call_hash: Some(approval.call_hash),
        automatic,
        remember: true,
    };
    let answered = hub.answer_approval(engine, run.id, approval.id, decision).await.map_err(|e| e.to_string())?;
    assert!(answered.not_saved.is_none(), "{:?}", answered.not_saved);
    Ok(answered.saved.map(|s| s.version.version))
}

#[tokio::test]
async fn the_choice_becomes_a_new_version_and_the_next_run_does_not_ask() {
    let dir = tempfile::tempdir().unwrap();
    let registry = Arc::new(InMemoryToolRegistry::new());
    let mut spec = ToolSpec::new("notes.put", "Put", "Write a note", json!({"type": "object"}));
    spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: false };
    registry.register(Arc::new(Put(spec))).unwrap();
    let hub = Hub::open(dir.path(), TenantId::local(), Arc::new(Secrets::new()), registry.clone()).unwrap();
    hub.import_agent(FILE, None, None, false).await.unwrap();
    let turns = [
        Turn::call("notes.put", json!({})),
        Turn::Say("noted".into()),
        Turn::call("notes.put", json!({})),
        Turn::Say("noted again".into()),
    ];
    let engine =
        Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(ScriptedModel::new(turns))).tools(registry).build();

    let first = waiting(&hub, &engine).await;
    assert_eq!(first.state, ExecutionState::WaitingForApproval);
    // An automatic answer is refused, and refusing it saves nothing.
    assert!(answer(&hub, &engine, &first, true).await.unwrap_err().contains("Only a person"));
    assert_eq!(hub.agent("writer").await.unwrap().1.version, 1);

    assert_eq!(answer(&hub, &engine, &first, false).await.unwrap(), Some(2));
    let first = settle(&engine, first).await;
    assert_eq!(first.state, ExecutionState::Completed);
    let (_, version) = hub.agent("writer").await.unwrap();
    assert_eq!(version.spec.permissions.as_ref().unwrap().always_allow, ["notes.put"]);
    assert!(version.note.as_ref().unwrap().contains(&first.id.to_string()), "{:?}", version.note);

    let second = waiting(&hub, &engine).await;
    assert_eq!(second.state, ExecutionState::Completed, "the new version does not ask");
}
