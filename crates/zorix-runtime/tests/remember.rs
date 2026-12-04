//! "Approve, and do not ask again": a person frees one tool for the rest of a run (ADR-0083). It is offered only where it
//! would change something, and nothing automatic may ask for it.

mod common;

use std::sync::Arc;

use common::*;
use serde_json::{Value, json};
use zorix_core::ExecutionEngine as _;
use zorix_core::{
    Agent, AgentBinding, AgentId, AgentPermissions, AgentSlug, AgentSpec, AgentVersion, ApprovalDecision, Autonomy,
    AutonomyLevel, Execution, ExecutionState as S, NewExecution, ReplayTools, Timestamp, Tool, ToolContext, ToolError,
    ToolRegistry, ToolSpec,
};
use zorix_runtime::{DefaultPolicy, Effect, Engine, InMemoryToolRegistry, MemoryRepository, Policy, Rule};
use zorix_sim::{ScriptedModel, Turn};

fn write(path: &str) -> Turn {
    Turn::call("files.write", json!({"path": path, "content": "hello"}))
}

fn binding(change: impl FnOnce(&mut AgentBinding)) -> AgentBinding {
    let slug = AgentSlug::new("forge").unwrap();
    let spec = AgentSpec::new(slug.clone(), "Forge", "sim");
    let agent = Agent {
        id: AgentId::new(),
        tenant: local(),
        slug,
        current_version: 1,
        archived: false,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    };
    let version =
        AgentVersion { agent: agent.id, version: 1, hash: spec.hash(), spec, note: None, created_at: Timestamp(1) };
    let mut binding = AgentBinding::of(&agent, &version);
    change(&mut binding);
    binding
}

fn as_agent(tool: &str, agent: AgentBinding) -> NewExecution {
    let mut new = request("do it", &[tool]);
    new.agent = Some(agent);
    new
}

fn answer(approve: bool, automatic: bool, remember: bool, hash: String) -> ApprovalDecision {
    ApprovalDecision { approve, decided_by: "ada".into(), note: None, call_hash: Some(hash), automatic, remember }
}

/// The payload of the question the run is waiting on.
async fn asked(engine: &Engine, run: &Execution) -> Value {
    let events = engine.events(&local(), run.id, 0).await.unwrap();
    events.iter().rev().find(|e| e.kind.name() == "execution.waiting_approval").unwrap().payload.clone()
}

#[tokio::test]
async fn a_remembered_tool_runs_for_the_rest_of_the_run_and_a_replay_starts_without_it() {
    let h = harness(vec![write("a.txt"), write("b.txt"), Turn::Say("saved".into())]);
    let waiting = run(&h.engine, as_agent("files.write", binding(|_| {}))).await;
    assert_eq!(waiting.state, S::WaitingForApproval);
    assert_eq!(asked(&h.engine, &waiting).await["rememberable"], json!(true));

    let approval = pending_approval(&h.engine, waiting.id).await;
    let yes = answer(true, false, true, approval.call_hash.clone());
    h.engine.decide(&local(), waiting.id, approval.id, yes).await.unwrap();
    let done = settled(&h.engine, waiting.id).await;

    assert_eq!(done.state, S::Completed);
    assert_eq!(h.write.count(), 2, "the second call did not ask");
    let all = kinds(&h.engine, done.id).await;
    assert_eq!(all.iter().filter(|k| **k == "execution.waiting_approval").count(), 1, "{all:?}");
    assert!(all.contains(&"execution.tool.unattended"), "{all:?}");
    let events = h.engine.events(&local(), done.id, 0).await.unwrap();
    let granted = events.iter().find(|e| e.kind.name() == "execution.approval.granted").unwrap();
    assert_eq!(granted.payload["remembered"], json!(true));
    let agent = done.agent.as_ref().unwrap();
    assert_eq!(agent.remembered, ["files.write"]);
    assert!(agent.permissions.is_none(), "the version it came from is not rewritten");
    assert_eq!(agent.bounds_below()[0].as_ref().unwrap().always_allow, ["files.write"]);

    let again = h.engine.replay_request(&local(), done.id, "sim", ReplayTools::Live).await.unwrap();
    assert!(again.agent.unwrap().remembered.is_empty());
}

#[tokio::test]
async fn nothing_automatic_and_no_refusal_may_ask_to_be_remembered() {
    let h = harness(vec![write("a.txt"), Turn::Say("saved".into())]);
    let waiting = run(&h.engine, as_agent("files.write", binding(|_| {}))).await;
    let approval = pending_approval(&h.engine, waiting.id).await;
    for (approve, automatic) in [(true, true), (false, false)] {
        let decision = answer(approve, automatic, true, approval.call_hash.clone());
        let refused = h.engine.decide(&local(), waiting.id, approval.id, decision).await;
        assert!(refused.unwrap_err().to_string().contains("Only a person who approves"));
    }
    let still = h.engine.get(&local(), waiting.id).await.unwrap();
    assert_eq!(still.state, S::WaitingForApproval);
    assert!(still.agent.unwrap().remembered.is_empty());
    assert_eq!(h.write.count(), 0);
}

/// Ask for the run, check whether remembering is offered, and when it is not, that asking for it anyway is refused while a
/// plain approval still works.
async fn offered(engine: Engine, new: NewExecution) -> bool {
    let waiting = run(&engine, new).await;
    assert_eq!(waiting.state, S::WaitingForApproval);
    let offered = asked(&engine, &waiting).await["rememberable"].as_bool().unwrap();
    let approval = pending_approval(&engine, waiting.id).await;
    assert_eq!(approval.rememberable, offered);
    if !offered {
        let decision = answer(true, false, true, approval.call_hash.clone());
        let refused = engine.decide(&local(), waiting.id, approval.id, decision).await;
        assert!(refused.unwrap_err().to_string().contains("would ask again"));
    }
    let once = answer(true, false, false, approval.call_hash.clone());
    engine.decide(&local(), waiting.id, approval.id, once).await.unwrap();
    assert_eq!(settled(&engine, waiting.id).await.state, S::Completed);
    offered
}

fn turns() -> Vec<Turn> {
    vec![write("a.txt"), Turn::Say("saved".into())]
}

#[tokio::test]
async fn it_is_offered_only_where_it_would_stop_the_asking() {
    // A run that is no agent's has nowhere to remember it.
    assert!(!offered(harness(turns()).engine, request("do it", &["files.write"])).await);

    let permissions = |ask: &str| {
        let mut permissions = AgentPermissions::default();
        permissions.always_ask = vec![ask.to_string()];
        permissions
    };
    // A tool the agent asks about by name: the person looking changes their mind. A pattern over it stays.
    let named = binding(|b| b.permissions = Some(permissions("files.write")));
    assert!(offered(harness(turns()).engine, as_agent("files.write", named)).await);
    let covered = binding(|b| b.permissions = Some(permissions("files.*")));
    assert!(!offered(harness(turns()).engine, as_agent("files.write", covered)).await);

    // A worker that asks first, and a run bounded by one above it.
    let worker = binding(|b| b.autonomy = Some(Autonomy::new(AutonomyLevel::Ask)));
    assert!(!offered(harness(turns()).engine, as_agent("files.write", worker)).await);
    let delegated = binding(|b| b.bounds = vec![None]);
    assert!(!offered(harness(turns()).engine, as_agent("files.write", delegated)).await);

    // A rule of the policy.
    let rules = vec![Rule { tool: "files.write".into(), effect: Effect::RequireApproval, reason: None }];
    let (tools, _) = registry();
    let ruled = Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(ScriptedModel::new(turns())))
        .tools(tools)
        .policy(Arc::new(DefaultPolicy::new(Policy { rules, ..Policy::default() })))
        .config(fast_config())
        .build();
    assert!(!offered(ruled, as_agent("files.write", binding(|_| {}))).await);
}

struct PersonOnly(ToolSpec);

#[async_trait::async_trait]
impl Tool for PersonOnly {
    fn spec(&self) -> &ToolSpec {
        &self.0
    }

    async fn call(&self, _ctx: &ToolContext, _args: Value) -> Result<Value, ToolError> {
        Ok(json!({"saved": true}))
    }
}

#[tokio::test]
async fn a_tool_only_a_person_approves_is_never_offered() {
    let mut spec = ToolSpec::new("memory.remember", "Remember", "Remember something", json!({"type": "object"}));
    spec.requires_approval = true;
    spec.approval_by_person_only = true;
    let tools = Arc::new(InMemoryToolRegistry::new());
    tools.register(Arc::new(PersonOnly(spec))).unwrap();
    let model = ScriptedModel::new([Turn::call("memory.remember", json!({})), Turn::Say("done".into())]);
    let engine =
        Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(model)).tools(tools).config(fast_config()).build();
    assert!(!offered(engine, as_agent("memory.remember", binding(|_| {}))).await);
}
