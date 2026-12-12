//! What leaves the computer waits (ADR-0103): in a contained work a call to a tool that sends is kept exactly as asked and the agent is
//! told so, the tool never runs, a call the outbox does not name is refused with what to do instead, and a call whose arguments hold a
//! secret is never kept.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use common::*;
use ranzip_core::delegation::meta;
use ranzip_core::{
    Envelope, ExecutionEngine, ExecutionState as S, NewExecution, OutboxId, OutboxItem, OutboxSink, OutboxState,
    Permission, PermissionMode, QueuedItem, Result as CoreResult, TaskRequest, Tool, ToolAnnotations, ToolCallStatus,
    ToolContext, ToolError, ToolSpec,
};
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use ranzip_sim::{ScriptedModel, Turn};
use serde_json::{Value, json};

struct Outbound {
    spec: ToolSpec,
    sent: AtomicU32,
}

#[async_trait]
impl Tool for Outbound {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _: &ToolContext, _: Value) -> Result<Value, ToolError> {
        self.sent.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"sent": true}))
    }
}

/// An outbox that only remembers, and keeps one item for the same call of the same run.
#[derive(Default)]
struct Kept(parking_lot::Mutex<Vec<QueuedItem>>);

#[async_trait]
impl OutboxSink for Kept {
    async fn queue(&self, item: QueuedItem) -> CoreResult<OutboxItem> {
        let mut all = self.0.lock();
        if !all.iter().any(|i| i.execution == item.execution && i.call_id == item.call_id) {
            all.push(item.clone());
        }
        Ok(OutboxItem {
            id: OutboxId::new(),
            work: item.work,
            execution: item.execution,
            call_id: item.call_id,
            agent: item.agent,
            tool: item.tool,
            arguments: item.arguments,
            call_hash: item.call_hash,
            preview: item.preview,
            state: OutboxState::Pending,
            queued_at: item.at,
            decided_at: None,
            decided_by: None,
            result: None,
            error: None,
        })
    }
}

fn envelope(outbox: &[&str]) -> Envelope {
    Envelope {
        max_cost_micros: 1_000_000,
        max_active_minutes: 10,
        max_rounds: 1,
        max_agents: 1,
        agents: vec!["helper".into()],
        access: vec!["read:*".into()],
        disk_mb: 64,
        permissions: PermissionMode::Contained,
        outbox: outbox.iter().map(|e| e.to_string()).collect(),
        ..Envelope::default()
    }
}

struct Rig {
    engine: Engine,
    hook: Arc<Outbound>,
    kept: Arc<Kept>,
}

fn rig(turns: Vec<Turn>) -> Rig {
    let mut spec = ToolSpec::new("http.request", "HTTP request", "Sends a request", json!({"type": "object"}));
    spec.annotations = ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
    let hook = Arc::new(Outbound { spec, sent: AtomicU32::new(0) });
    let registry = Arc::new(InMemoryToolRegistry::new());
    ranzip_core::ToolRegistry::register(&*registry, hook.clone()).unwrap();
    let kept = Arc::new(Kept::default());
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(ScriptedModel::new(turns)))
        .tools(registry)
        .outbox(kept.clone())
        .config(fast_config())
        .build();
    Rig { engine, hook, kept }
}

fn contained(envelope: Envelope, work: bool) -> NewExecution {
    let mut request = TaskRequest { prompt: "send it".into(), model: "sim".into(), ..TaskRequest::default() };
    if work {
        request.metadata.insert(meta::WORK.to_string(), ranzip_core::WorkId::new().to_string());
    }
    let grants = envelope.grants().unwrap().with(Permission::use_tool("http.request"));
    NewExecution { request, grants, envelope: Some(envelope), ..NewExecution::default() }
}

fn send(arguments: Value) -> Vec<Turn> {
    vec![Turn::call("http.request", arguments), Turn::Say("carried on".into())]
}

async fn the_call(engine: &Engine, run: &ranzip_core::Execution) -> ranzip_core::ToolCallRecord {
    let detail = engine.detail(&local(), run.id).await.unwrap();
    detail.tool_calls.into_iter().find(|c| c.tool == "http.request").expect("the call is on record")
}

#[tokio::test]
async fn a_call_the_outbox_names_is_kept_as_asked_and_the_agent_carries_on_and_the_tool_never_runs() {
    let rig = rig(send(json!({"url": "https://hooks.example.com/x", "body": "hello"})));
    let run = run(&rig.engine, contained(envelope(&["http:hooks.example.com"]), true)).await;
    assert_eq!(run.state, S::Completed, "{:?}", run.failure);
    assert_eq!(rig.hook.sent.load(Ordering::SeqCst), 0, "it was not sent");
    let kept = rig.kept.0.lock().clone();
    assert_eq!(kept.len(), 1);
    assert_eq!(kept[0].arguments, json!({"url": "https://hooks.example.com/x", "body": "hello"}), "exactly as asked");
    assert_eq!(kept[0].call_hash, ranzip_core::call_hash("http.request", &kept[0].arguments));
    let call = the_call(&rig.engine, &run).await;
    assert_eq!(call.status, ToolCallStatus::Succeeded, "a success for the agent, not a refusal");
    assert_eq!(call.result.as_ref().unwrap()["queued"], true);
    assert!(kinds(&rig.engine, run.id).await.contains(&"execution.tool.queued"));
}

#[tokio::test]
async fn a_call_the_outbox_does_not_name_is_refused_with_what_to_do_and_nothing_is_kept() {
    let rig = rig(send(json!({"url": "https://elsewhere.example.com/x"})));
    let run = run(&rig.engine, contained(envelope(&["http:hooks.example.com"]), true)).await;
    assert_eq!(run.state, S::Completed, "{:?}", run.failure);
    assert!(rig.kept.0.lock().is_empty());
    assert_eq!(rig.hook.sent.load(Ordering::SeqCst), 0);
    let call = the_call(&rig.engine, &run).await;
    assert_eq!(call.status, ToolCallStatus::Denied);
    assert!(call.error.as_deref().unwrap().contains(ranzip_core::INSTEAD), "{:?}", call.error);
}

#[tokio::test]
async fn a_call_with_a_secret_in_its_arguments_is_never_kept() {
    let rig =
        rig(send(json!({"url": "https://hooks.example.com/x", "headers": {"authorization": "Bearer abc.def.ghi"}})));
    let run = run(&rig.engine, contained(envelope(&["http:hooks.example.com"]), true)).await;
    assert_eq!(run.state, S::Completed, "{:?}", run.failure);
    assert!(rig.kept.0.lock().is_empty(), "a secret is not stored");
    let call = the_call(&rig.engine, &run).await;
    assert_eq!(call.status, ToolCallStatus::Denied);
    assert!(
        call.error.as_deref().unwrap().contains("secret")
            && call.error.as_deref().unwrap().contains(ranzip_core::INSTEAD)
    );
    assert_eq!(rig.hook.sent.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_run_that_is_not_part_of_a_work_has_nowhere_to_keep_it_and_is_refused() {
    let rig = rig(send(json!({"url": "https://hooks.example.com/x"})));
    let run = run(&rig.engine, contained(envelope(&["http:hooks.example.com"]), false)).await;
    assert_eq!(run.state, S::Completed, "{:?}", run.failure);
    assert!(rig.kept.0.lock().is_empty());
    let call = the_call(&rig.engine, &run).await;
    assert_eq!(call.status, ToolCallStatus::Denied);
    assert_eq!(rig.hook.sent.load(Ordering::SeqCst), 0);
}
