//! Asking the agents above for access (ADR-0103): any agent above a run answers by rule, at once, with no question to a person; nobody
//! approves their own request; nothing outside the envelope or outside the copy is given; and every answer is recorded.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use common::*;
use ranzip_core::access::compile_access;
use ranzip_core::access_request::{AccessRequestTool, DECIDER_PREFIX, TOOL};
use ranzip_core::delegation::TOOL as DELEGATE;
use ranzip_core::{
    ApprovalDecision, ApprovalStatus, DelegateRequest, DelegateTool, DelegationPlanner, Envelope, ExecutionEngine,
    ExecutionState as S, FinishReason, Grants, ModelError, ModelGateway, ModelRequest, ModelResponse, NewExecution,
    Permission, PermissionMode, PlanContext, PlannedChild, Role, TaskRequest, ToolCallId, ToolCallRequest, Usage,
};
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

fn envelope() -> Envelope {
    Envelope {
        max_cost_micros: 1_000_000,
        max_active_minutes: 10,
        max_rounds: 1,
        max_agents: 3,
        agents: vec!["helper".into()],
        access: vec!["read:*".into(), "write:docs/*".into(), "write:src/*".into()],
        disk_mb: 64,
        permissions: PermissionMode::Contained,
        ..Envelope::default()
    }
}

fn grants(entries: &[&str]) -> Grants {
    compile_access(&entries.iter().map(|e| e.to_string()).collect::<Vec<_>>()).unwrap()
}

/// Plans a child that holds only what the test says, and the right to ask, below the same envelope.
struct Planner {
    child: Grants,
}

#[async_trait]
impl DelegationPlanner for Planner {
    async fn plan(&self, context: PlanContext<'_>, request: &DelegateRequest) -> Result<Vec<PlannedChild>, String> {
        Ok(request
            .tasks
            .iter()
            .map(|task| PlannedChild {
                task: task.clone(),
                new: NewExecution {
                    request: TaskRequest { prompt: task.task.clone(), model: "sim".into(), ..TaskRequest::default() },
                    grants: self.child.clone().with(Permission::use_tool(TOOL)),
                    limits: context.parent.limits,
                    envelope: context.parent.envelope.clone(),
                    ..NewExecution::default()
                },
            })
            .collect())
    }
}

/// `ASK a | b` delegates one task `ACCESS …` per entry; `ACCESS entry` asks the agents above for it and answers with what it got;
/// `WRITE` calls `files.write`.
struct Model;

fn say(request: &ModelRequest, text: String) -> ModelResponse {
    let usage = Usage { input_tokens: 1, output_tokens: 1, cost_micros: 1, model_calls: 1, ..Usage::default() };
    ModelResponse::new(request.model.clone(), text, vec![], usage, FinishReason::Stop)
}

fn call(request: &ModelRequest, tool: &str, arguments: Value) -> ModelResponse {
    let usage = Usage { input_tokens: 1, output_tokens: 1, cost_micros: 1, model_calls: 1, ..Usage::default() };
    let call = ToolCallRequest { id: ToolCallId(String::new()), provider_id: None, tool: tool.into(), arguments };
    ModelResponse::new(request.model.clone(), String::new(), vec![call], usage, FinishReason::ToolCalls)
}

#[async_trait]
impl ModelGateway for Model {
    async fn generate(&self, request: ModelRequest, _cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        let prompt =
            request.messages.iter().find(|m| m.role == Role::User).map(|m| m.content.clone()).unwrap_or_default();
        let result = request.messages.iter().rev().find(|m| m.role == Role::Tool).map(|m| m.content.clone());
        if let Some(list) = prompt.strip_prefix("ASK ") {
            return Ok(match result {
                Some(text) => say(&request, format!("combined: {text}")),
                None => {
                    let tasks: Vec<Value> = list
                        .split('|')
                        .map(|entry| json!({"agent": "helper", "task": format!("ACCESS {}", entry.trim())}))
                        .collect();
                    call(&request, DELEGATE, json!({ "tasks": tasks }))
                }
            });
        }
        if let Some(entry) = prompt.strip_prefix("ACCESS ") {
            return Ok(match result {
                Some(text) => say(&request, text),
                None => call(&request, TOOL, json!({"access": [entry], "reason": "the task needs it"})),
            });
        }
        if prompt.starts_with("WRITE") {
            return Ok(match result {
                Some(_) => say(&request, "wrote".into()),
                None => call(&request, "files.write", json!({"path": "a.txt", "content": "x"})),
            });
        }
        Ok(say(&request, format!("done: {prompt}")))
    }
}

fn world(child: Grants) -> (Engine, Arc<MemoryRepository>) {
    let repo = Arc::new(MemoryRepository::new());
    let registry = Arc::new(InMemoryToolRegistry::new());
    ranzip_core::ToolRegistry::register(&*registry, Arc::new(DelegateTool::new())).unwrap();
    ranzip_core::ToolRegistry::register(&*registry, Arc::new(AccessRequestTool::new())).unwrap();
    let (_, [_, write, ..]) = registry_with_write();
    ranzip_core::ToolRegistry::register(&*registry, write).unwrap();
    let engine = Engine::builder(repo.clone(), Arc::new(Model))
        .tools(registry)
        .delegation(Arc::new(Planner { child }))
        .config(fast_config())
        .build();
    (engine, repo)
}

fn registry_with_write() -> (Arc<InMemoryToolRegistry>, [Arc<Counting>; 5]) {
    registry()
}

/// The root of a contained work: it holds what the envelope grants, and the tools it needs.
fn root(prompt: &str, held: &[&str]) -> NewExecution {
    NewExecution {
        request: TaskRequest { prompt: prompt.into(), model: "sim".into(), ..TaskRequest::default() },
        grants: grants(held)
            .with(Permission::use_tool(DELEGATE))
            .with(Permission::use_tool(TOOL))
            .with(Permission::use_tool("files.write")),
        envelope: Some(envelope()),
        ..NewExecution::default()
    }
}

async fn child_of(engine: &Engine, root: ranzip_core::ExecutionId) -> ranzip_core::ExecutionDetail {
    let all = engine.tree(&local(), root).await.unwrap();
    let child = all.iter().find(|e| e.parent == Some(root)).expect("a child");
    engine.detail(&local(), child.id).await.unwrap()
}

#[tokio::test]
async fn a_superior_that_holds_it_gives_the_access_at_once_and_it_is_recorded_without_asking_anyone() {
    let (engine, _) = world(grants(&["read:*"]));
    let done = run(&engine, root("ASK write:docs/*", &["read:*", "write:docs/*"])).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let below = child_of(&engine, done.id).await;
    assert_eq!(below.execution.state, S::Completed);
    assert!(
        below.execution.grants.allows(&Permission::new(ranzip_core::Action::Write, "workspace:docs/a.md")),
        "the grant is the run's from then on"
    );
    let approval = below.approvals.iter().find(|a| a.tool == TOOL).expect("an approval is recorded");
    assert_eq!(approval.status, ApprovalStatus::Approved);
    assert_eq!(approval.decided_by.as_deref(), Some(format!("{DECIDER_PREFIX}coordinator@{}", done.id).as_str()));
    assert_eq!(approval.arguments, json!({"access": ["write:docs/*"], "reason": "the task needs it"}));
    let names = kinds(&engine, below.execution.id).await;
    assert!(!names.contains(&"execution.waiting_approval"), "nobody was asked: {names:?}");
    assert!(names.contains(&"execution.approval.granted"), "{names:?}");
    let answer = &below.execution.result.as_ref().unwrap().text;
    assert!(answer.contains("write:docs/*") && answer.contains("coordinator"), "{answer}");
}

#[tokio::test]
async fn nobody_above_holds_it_or_it_is_outside_the_envelope_or_the_copy_so_it_is_refused_with_what_to_do_instead() {
    // The root holds `write:secrets/*` although the envelope does not grant it, and no agent can give what leaves the computer.
    for entry in ["write:secrets/*", "write:src/*", "chat:#general", "exec:fetch"] {
        let (engine, _) = world(grants(&["read:*"]));
        let done = run(&engine, root(&format!("ASK {entry}"), &["read:*", "write:secrets/*"])).await;
        assert_eq!(done.state, S::Completed, "{entry}: {:?}", done.failure);
        let below = child_of(&engine, done.id).await;
        let answer = below.execution.result.as_ref().unwrap().text.clone();
        assert!(answer.contains(ranzip_core::INSTEAD), "{entry}: {answer}");
        assert!(!answer.contains(r#""granted":[{"#), "{entry}: nothing is granted: {answer}");
        assert!(below.approvals.iter().all(|a| a.tool != TOOL), "{entry}: nothing is approved");
        let target = Permission::new(ranzip_core::Action::Write, "workspace:secrets/x");
        assert!(!below.execution.grants.allows(&target), "{entry}");
    }
}

#[tokio::test]
async fn the_run_at_the_top_cannot_approve_itself_and_a_work_that_is_not_contained_cannot_ask() {
    let (engine, _) = world(grants(&["read:*"]));
    let done = run(&engine, root("ACCESS write:docs/*", &["read:*", "write:docs/*"])).await;
    let answer = done.result.as_ref().unwrap().text.clone();
    assert!(answer.contains("already_yours"), "it holds it, so there is nothing to ask: {answer}");
    let done = run(&engine, root("ACCESS write:src/*", &["read:*"])).await;
    let answer = done.result.unwrap().text;
    assert!(answer.contains("No agent above you holds"), "nobody is above the top: {answer}");

    let mut manual = root("ACCESS write:src/*", &["read:*", "write:src/*"]);
    manual.envelope = Some(Envelope { permissions: PermissionMode::Manual, ..envelope() });
    let done = run(&engine, manual).await;
    let detail = engine.detail(&local(), done.id).await.unwrap();
    let call = detail.tool_calls.iter().find(|c| c.tool == TOOL).unwrap();
    assert_eq!(call.status, ranzip_core::ToolCallStatus::Denied);
    assert!(call.error.as_deref().unwrap().contains(ranzip_core::INSTEAD));
}

#[tokio::test]
async fn an_answer_from_outside_cannot_sign_as_an_agent() {
    let (engine, _) = world(grants(&["read:*"]));
    let mut waiting = root("WRITE", &["read:*"]);
    waiting.envelope = Some(Envelope { permissions: PermissionMode::Manual, ..envelope() });
    let id = engine.submit(waiting).await.unwrap().id;
    wait_for_state(&engine, id, S::WaitingForApproval).await;
    let approval = pending_approval(&engine, id).await;
    let decision = |by: &str| ApprovalDecision {
        approve: true,
        decided_by: by.into(),
        note: None,
        call_hash: Some(approval.call_hash.clone()),
        automatic: false,
        remember: false,
    };
    let refused = engine.decide(&local(), id, approval.id, decision("agent:coordinator@whatever")).await;
    assert!(refused.unwrap_err().to_string().contains("request for access"));
    assert_eq!(pending_approval(&engine, id).await.id, approval.id, "it is still waiting");
    engine.decide(&local(), id, approval.id, decision("a person")).await.unwrap();
}
