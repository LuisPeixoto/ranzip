//! Delegation (ADR-0029, ADR-0030): a parent suspends without holding a worker, children run, results come back, and the tree
//! obeys one set of rules (cancel, approvals, guards, recovery).

mod common;

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use common::*;
use parking_lot::Mutex;
use ranzip_core::delegation::TOOL;
use ranzip_core::{
    DelegateRequest, DelegateTool, DelegationPlanner, ExecutionEngine, ExecutionRepository, ExecutionState as S,
    Grants, ListFilter, MAX_DEPTH, ModelError, ModelGateway, ModelRequest, ModelResponse, NewExecution, PlanContext,
    PlannedChild, TaskRequest, ToolCallRequest, Usage,
};
use ranzip_core::{FinishReason, Role, ToolCallId};
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

/// Plans one child per task, with the parent's own grants (so a child may use the same tools), unless told to refuse.
struct Planner {
    refuse: Mutex<Option<String>>,
    /// How long planning takes, and the word that planning has begun.
    delay: Mutex<Duration>,
    entered: tokio::sync::Notify,
    /// A token share for each child, and the most the child's agent would ever allow.
    tokens: Mutex<Option<(u64, u64)>>,
}

impl Planner {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            refuse: Mutex::new(None),
            delay: Mutex::new(Duration::ZERO),
            entered: Default::default(),
            tokens: Mutex::new(None),
        })
    }
}

#[async_trait]
impl DelegationPlanner for Planner {
    async fn plan(&self, context: PlanContext<'_>, request: &DelegateRequest) -> Result<Vec<PlannedChild>, String> {
        let delay = *self.delay.lock();
        if !delay.is_zero() {
            self.entered.notify_one();
            tokio::time::sleep(delay).await;
        }
        if let Some(why) = self.refuse.lock().clone() {
            return Err(why);
        }
        // Read once: two locks of it in one expression would wait for each other.
        let tokens = *self.tokens.lock();
        Ok(request
            .tasks
            .iter()
            .map(|task| PlannedChild {
                task: task.clone(),
                new: NewExecution {
                    request: TaskRequest { prompt: task.task.clone(), model: "sim".into(), ..TaskRequest::default() },
                    grants: context.parent.grants.clone(),
                    limits: match tokens {
                        Some((share, _)) => {
                            ranzip_core::Limits { max_total_tokens: Some(share), ..context.parent.limits }
                        }
                        None => context.parent.limits,
                    },
                    ceiling: tokens
                        .map(|(_, most)| ranzip_core::Limits { max_total_tokens: Some(most), ..context.parent.limits }),
                    ..NewExecution::default()
                },
            })
            .collect())
    }
}

/// A model that decides by what it is asked, so parallel children cannot disturb each other's script.
/// - a prompt starting with `ASK` delegates to the tasks after it, separated by `|`; once it has the results it answers with them;
/// - `RECURSE` always delegates one task `RECURSE`;
/// - `FAIL` fails; `HANG` never answers; `TOOL` calls the `files.write` tool once, then answers;
/// - anything else answers `done: <prompt>`.
struct ByPrompt;

fn first_user(request: &ModelRequest) -> String {
    request.messages.iter().find(|m| m.role == Role::User).map(|m| m.content.clone()).unwrap_or_default()
}

fn has_tool_result(request: &ModelRequest) -> Option<String> {
    request.messages.iter().rev().find(|m| m.role == Role::Tool).map(|m| m.content.clone())
}

fn say(request: &ModelRequest, text: String) -> ModelResponse {
    let usage = Usage { input_tokens: 10, output_tokens: 5, cost_micros: 100, model_calls: 1, ..Usage::default() };
    ModelResponse::new(request.model.clone(), text, vec![], usage, FinishReason::Stop)
}

fn call(request: &ModelRequest, tool: &str, arguments: Value) -> ModelResponse {
    let usage = Usage { input_tokens: 10, output_tokens: 5, cost_micros: 100, model_calls: 1, ..Usage::default() };
    let call = ToolCallRequest { id: ToolCallId(String::new()), provider_id: None, tool: tool.into(), arguments };
    ModelResponse::new(request.model.clone(), String::new(), vec![call], usage, FinishReason::ToolCalls)
}

fn delegate_args(tasks: &[&str]) -> Value {
    json!({"tasks": tasks.iter().map(|t| json!({"agent": "helper", "task": t})).collect::<Vec<_>>()})
}

#[async_trait]
impl ModelGateway for ByPrompt {
    async fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        let prompt = first_user(&request);
        let results = has_tool_result(&request);
        if prompt.starts_with("HANG") {
            cancel.cancelled().await;
            return Err(ModelError::Cancelled);
        }
        if prompt.starts_with("SLOW") {
            tokio::time::sleep(Duration::from_millis(200)).await;
            return Ok(say(&request, "slow done".into()));
        }
        if prompt.starts_with("FAIL") {
            return Err(ModelError::Permanent("the model broke".into()));
        }
        if let Some(list) = prompt.strip_prefix("ASK ") {
            return Ok(match results {
                Some(text) => say(&request, format!("combined: {text}")),
                None => call(&request, TOOL, delegate_args(&list.split('|').map(str::trim).collect::<Vec<_>>())),
            });
        }
        if prompt.starts_with("RECURSE") {
            return Ok(match results {
                Some(text) => say(&request, format!("below: {}", text.chars().take(60).collect::<String>())),
                None => call(&request, TOOL, delegate_args(&["RECURSE"])),
            });
        }
        if prompt.starts_with("NEST") {
            return Ok(match results {
                Some(_) => say(&request, "nested".into()),
                None => call(&request, TOOL, delegate_args(&["quick", "HANG deep"])),
            });
        }
        // Three model calls (15 tokens each): two that ask for a tool nobody has, then the answer.
        if prompt.starts_with("THRICE") {
            let asked = request.messages.iter().filter(|m| m.role == Role::Tool).count();
            return Ok(match asked {
                0 | 1 => call(&request, "nothing.here", json!({})),
                _ => say(&request, "thrice".into()),
            });
        }
        if prompt.starts_with("FAN") {
            return Ok(match results {
                Some(_) => say(&request, "fanned".into()),
                None => call(&request, TOOL, delegate_args(&["a", "b", "c", "d", "e", "f", "g", "h"])),
            });
        }
        if prompt.starts_with("TOOL") {
            return Ok(match results {
                Some(_) => say(&request, "wrote it".into()),
                None => call(&request, "files.write", json!({"path": "a.txt", "content": "x"})),
            });
        }
        Ok(say(&request, format!("done: {prompt}")))
    }
}

struct World {
    engine: Engine,
    repo: Arc<MemoryRepository>,
    planner: Arc<Planner>,
}

fn world(workers: usize) -> World {
    let repo = Arc::new(MemoryRepository::new());
    let planner = Planner::new();
    let registry = Arc::new(InMemoryToolRegistry::new());
    ranzip_core::ToolRegistry::register(&*registry, Arc::new(DelegateTool::new())).unwrap();
    let (_, [_, write, ..]) = registry_with_write();
    ranzip_core::ToolRegistry::register(&*registry, write).unwrap();
    let mut config = fast_config();
    config.workers = workers;
    let engine = Engine::builder(repo.clone(), Arc::new(ByPrompt))
        .tools(registry)
        .delegation(planner.clone())
        .config(config)
        .build();
    World { engine, repo, planner }
}

fn registry_with_write() -> (Arc<InMemoryToolRegistry>, [Arc<Counting>; 5]) {
    registry()
}

fn root(prompt: &str) -> NewExecution {
    let mut new = request(prompt, &["agents.delegate", "files.write"]);
    new.grants = Grants::none()
        .with(ranzip_core::Permission::use_tool("agents.delegate"))
        .with(ranzip_core::Permission::use_tool("files.write"))
        .with(ranzip_core::Permission::new(ranzip_core::Action::Write, "workspace:*"));
    new
}

async fn tree(engine: &Engine, id: ranzip_core::ExecutionId) -> Vec<ranzip_core::Execution> {
    engine.tree(&local(), id).await.unwrap()
}

#[tokio::test]
async fn a_parent_delegates_two_tasks_in_parallel_and_gets_both_results_back() {
    let w = world(2);
    let done = run(&w.engine, root("ASK first thing | second thing")).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let text = done.result.unwrap().text;
    assert!(text.contains("done: first thing") && text.contains("done: second thing"), "{text}");
    assert!(
        text.find("first thing").unwrap() < text.find("second thing").unwrap(),
        "results keep the order of the tasks"
    );

    let all = tree(&w.engine, done.id).await;
    assert_eq!(all.len(), 3);
    for child in &all[1..] {
        assert_eq!((child.parent, child.root, child.depth), (Some(done.id), Some(done.id), 1));
        assert_eq!(child.state, S::Completed);
        assert!(child.conversation.is_none());
    }
    // What the children used is part of what the parent used: three model calls of 100 µ$ each, plus the parent's own two.
    assert_eq!(done.usage.cost_micros, 100 * 4, "the parent's two calls and the children's two");
    assert_eq!(done.usage.model_calls, 4, "the children's model calls are the parent's too");

    let names = kinds(&w.engine, done.id).await;
    assert!(
        in_order(
            &names,
            &[
                "execution.waiting_children",
                "execution.child.settled",
                "execution.child.settled",
                "execution.completed"
            ]
        ),
        "{names:?}"
    );
    assert_eq!(names.iter().filter(|n| **n == "execution.child.started").count(), 2);
    let detail = w.engine.detail(&local(), done.id).await.unwrap();
    let record = detail.tool_calls.iter().find(|c| c.tool == TOOL).unwrap();
    assert_eq!(record.status, ranzip_core::ToolCallStatus::Succeeded);
    let results = record.result.as_ref().unwrap()["results"].as_array().unwrap().clone();
    assert_eq!(results.len(), 2);
    assert_eq!((results[0]["state"].as_str(), results[0]["child_id"].as_str().is_some()), (Some("completed"), true));
}

#[tokio::test]
async fn waiting_parents_do_not_hold_a_worker_so_they_cannot_deadlock_a_small_pool() {
    // One worker, one parent: if the parent kept the worker while it waited, its child could never run.
    let w = world(1);
    let done = run(&w.engine, root("ASK only child")).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);

    // Four parents each waiting for a child, two workers.
    let w = world(2);
    let mut ids = Vec::new();
    for i in 0..4 {
        ids.push(w.engine.submit(root(&format!("ASK child {i}"))).await.unwrap().id);
    }
    for id in ids {
        let done = settled(&w.engine, id).await;
        assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    }
}

#[tokio::test]
async fn a_child_that_fails_is_reported_to_its_parent_not_raised() {
    let w = world(2);
    let done = run(&w.engine, root("ASK FAIL now | fine")).await;
    assert_eq!(done.state, S::Completed, "the parent decides what a failure means: {:?}", done.failure);
    let text = done.result.unwrap().text;
    assert!(
        text.contains("\"state\":\"failed\"") && text.contains("the model broke") && text.contains("done: fine"),
        "{text}"
    );
}

#[tokio::test]
async fn cancelling_the_parent_cancels_everything_below_it() {
    let w = world(3);
    let started = w.engine.submit(root("ASK HANG one | HANG two")).await.unwrap();
    wait_for_state(&w.engine, started.id, S::WaitingForChildren).await;
    let kids = loop {
        let kids = tree(&w.engine, started.id).await;
        if kids.len() == 3 && kids[1..].iter().all(|k| k.state == S::Running || k.state == S::WaitingForModel) {
            break kids;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    assert_eq!(kids.len(), 3);
    w.engine.cancel(&local(), started.id, Some("stop".into())).await.unwrap();
    let all = tokio::time::timeout(Duration::from_secs(10), async {
        loop {
            let all = tree(&w.engine, started.id).await;
            if all.iter().all(|e| e.state.is_terminal()) {
                return all;
            }
            tokio::time::sleep(Duration::from_millis(10)).await;
        }
    })
    .await
    .expect("every execution of the tree ends");
    assert!(all.iter().all(|e| e.state == S::Cancelled), "{:?}", all.iter().map(|e| e.state).collect::<Vec<_>>());
    assert_eq!(all[0].cancel_reason.as_deref(), Some("stop"));
    assert!(all[1].cancel_reason.is_some());
}

#[tokio::test]
async fn a_child_cancelled_on_its_own_only_changes_what_the_parent_is_told() {
    let w = world(3);
    let started = w.engine.submit(root("ASK HANG slow | quick")).await.unwrap();
    wait_for_state(&w.engine, started.id, S::WaitingForChildren).await;
    let child = loop {
        let all = tree(&w.engine, started.id).await;
        if let Some(hung) = all.iter().skip(1).find(|e| e.request.prompt.starts_with("HANG"))
            && (hung.state == S::Running || hung.state == S::WaitingForModel)
        {
            break hung.id;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    w.engine.cancel(&local(), child, Some("not needed".into())).await.unwrap();
    let done = settled(&w.engine, started.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let text = done.result.unwrap().text;
    assert!(
        text.contains("\"state\":\"cancelled\"") && text.contains("not needed") && text.contains("done: quick"),
        "{text}"
    );
}

#[tokio::test]
async fn a_child_that_needs_a_person_keeps_the_whole_tree_waiting_and_can_be_answered_from_the_root() {
    let w = world(3);
    let started = w.engine.submit(root("ASK TOOL write it")).await.unwrap();
    // The root is waiting for its child, and `settle` says so as soon as something below waits for a person.
    let root_now = settled(&w.engine, started.id).await;
    assert_eq!(root_now.state, S::WaitingForChildren);
    let waiting = loop {
        let pending = w.engine.pending_in_tree(&local(), started.id).await.unwrap();
        if let Some(first) = pending.into_iter().next() {
            break first;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    assert_eq!((waiting.depth, waiting.approval.tool.as_str()), (1, "files.write"));
    assert_ne!(waiting.execution, started.id, "the approval belongs to the child, found from the root");

    let decision = ranzip_core::ApprovalDecision {
        approve: true,
        decided_by: "tester".into(),
        note: None,
        call_hash: Some(waiting.approval.call_hash.clone()),
        automatic: false,
        remember: false,
    };
    w.engine.decide(&local(), waiting.execution, waiting.approval.id, decision).await.unwrap();
    let done = settled(&w.engine, started.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    assert!(done.result.unwrap().text.contains("wrote it"));
    assert!(
        done.tool_calls_requested >= 2,
        "the child's tool call counts against the parent's limit: {}",
        done.tool_calls_requested
    );
}

#[tokio::test]
async fn nesting_stops_at_the_depth_limit_with_a_reason_the_model_can_read() {
    let w = world(4);
    let done = run(&w.engine, root("RECURSE")).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let all = tree(&w.engine, done.id).await;
    let deepest = all.iter().map(|e| e.depth).max().unwrap();
    assert_eq!(deepest, MAX_DEPTH, "root plus {MAX_DEPTH} levels, and no more");
    assert_eq!(all.len(), MAX_DEPTH as usize + 1);
    let bottom = all.iter().find(|e| e.depth == MAX_DEPTH).unwrap();
    let detail = w.engine.detail(&local(), bottom.id).await.unwrap();
    let refused = detail.tool_calls.iter().find(|c| c.tool == TOOL).unwrap();
    assert!(refused.error.as_deref().unwrap_or("").contains("deepest level"), "{refused:?}");
}

#[tokio::test]
async fn too_many_descendants_are_refused_before_any_starts() {
    let w = world(2);
    let parent = w.engine.create(root("ASK a | b | c")).await.unwrap();
    // Thirty descendants already exist under this root.
    for i in 0..30 {
        let mut child = request(&format!("old {i}"), &[]);
        child.parent = Some(parent.id);
        child.root = Some(parent.id);
        child.depth = 1;
        w.engine.create(child).await.unwrap();
    }
    w.engine.start(&local(), parent.id).await.unwrap();
    let done = settled(&w.engine, parent.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    assert!(done.result.unwrap().text.contains("at most 32"), "the refusal reached the model");
    assert_eq!(tree(&w.engine, parent.id).await.len(), 31, "nothing was started");
}

#[tokio::test]
async fn a_planner_that_refuses_gives_the_model_the_reason() {
    let w = world(2);
    *w.planner.refuse.lock() = Some("helper is not on your team".into());
    let done = run(&w.engine, root("ASK anything")).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    assert!(done.result.unwrap().text.contains("helper is not on your team"));
    assert_eq!(tree(&w.engine, done.id).await.len(), 1);
}

#[tokio::test]
async fn repeating_a_delegate_call_after_a_crash_finds_the_same_children() {
    let w = world(2);
    let parent = w.engine.create(root("ASK shared")).await.unwrap();
    // The child that an earlier attempt made before it stopped: same key, so the new attempt must not make a second one.
    let mut child = request("shared", &[]);
    child.parent = Some(parent.id);
    child.root = Some(parent.id);
    child.depth = 1;
    child.idempotency_key = Some(ranzip_core::child_key(&parent.id.to_string(), "call_1_0", 0));
    let earlier = w.engine.create(child).await.unwrap();
    w.engine.start(&local(), parent.id).await.unwrap();
    let done = settled(&w.engine, parent.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let all = tree(&w.engine, parent.id).await;
    assert_eq!(all.len(), 2, "one child, not two");
    assert_eq!(all[1].id, earlier.id);
    assert!(done.result.unwrap().text.contains("done: shared"));
}

#[tokio::test]
async fn recovery_gives_a_waiting_parent_the_results_of_children_that_finished_while_nobody_was_looking() {
    let w = world(3);
    let started = w.engine.submit(root("ASK HANG one")).await.unwrap();
    wait_for_state(&w.engine, started.id, S::WaitingForChildren).await;
    let child = loop {
        let all = tree(&w.engine, started.id).await;
        if all.len() == 2 {
            break all[1].clone();
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    // The child ends behind the engine's back (as if the program had stopped before it could wake its parent).
    let mut ended = w.repo.load(child.id).await.unwrap().unwrap();
    let now = ranzip_core::Timestamp(5_000);
    ended.state = S::Failed;
    ended.failure = Some(ranzip_core::Failure::new(ranzip_core::FailureKind::Internal, "the program stopped"));
    ended.finished_at = Some(now);
    let version = ended.version;
    w.repo.commit(ranzip_core::Commit::new(ended, version)).await.unwrap();
    assert_eq!(w.engine.get(&local(), started.id).await.unwrap().state, S::WaitingForChildren, "nothing woke it");

    let report = w.engine.recover().await.unwrap();
    assert!(report.requeued.contains(&started.id), "{report:?}");
    let done = settled(&w.engine, started.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    assert!(done.result.unwrap().text.contains("the program stopped"));
}

#[tokio::test]
async fn roots_are_listed_without_their_children() {
    let w = world(2);
    let done = run(&w.engine, root("ASK x | y")).await;
    let roots = w.repo.list(&local(), &ListFilter { roots_only: true, ..ListFilter::default() }).await.unwrap();
    assert_eq!(roots.iter().map(|e| e.id).collect::<Vec<_>>(), vec![done.id]);
}

#[tokio::test]
async fn cancelling_while_the_run_is_still_delegating_cancels_it_for_good() {
    let w = world(2);
    *w.planner.delay.lock() = Duration::from_millis(300);
    let created = w.engine.create(root("ASK HANG one | HANG two")).await.unwrap();
    w.engine.start(&local(), created.id).await.unwrap();
    w.planner.entered.notified().await;

    let cancelled = tokio::time::timeout(Duration::from_secs(10), w.engine.cancel(&local(), created.id, None))
        .await
        .expect("a cancel does not hang")
        .unwrap();
    assert_eq!(cancelled.state, S::Cancelled);
    // Nothing wakes it up again, and nothing below it is left working.
    tokio::time::sleep(Duration::from_millis(500)).await;
    let all = tree(&w.engine, created.id).await;
    assert!(all.iter().all(|e| e.state == S::Cancelled), "{:?}", all.iter().map(|e| e.state).collect::<Vec<_>>());
}

#[tokio::test]
async fn siblings_that_delegate_at_the_same_time_share_one_cap_for_the_tree() {
    let w = world(8);
    // Planning takes a moment, so the siblings are all between counting and creating at once.
    *w.planner.delay.lock() = Duration::from_millis(50);
    let done = run(&w.engine, root("ASK FAN 1 | FAN 2 | FAN 3 | FAN 4 | FAN 5 | FAN 6")).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let below = tree(&w.engine, done.id).await.len() - 1;
    assert!(below <= ranzip_core::MAX_DESCENDANTS, "{below} sub-runs in one tree");
    // The ones that fitted ran: 6 children and 3 fans of 8.
    assert_eq!(below, 30);
}

/// A second engine on the same repository, as the program is after it is started again.
fn restarted(w: &World) -> Engine {
    let registry = Arc::new(InMemoryToolRegistry::new());
    ranzip_core::ToolRegistry::register(&*registry, Arc::new(DelegateTool::new())).unwrap();
    let mut config = fast_config();
    config.sole_owner = true;
    Engine::builder(w.repo.clone(), Arc::new(ByPrompt))
        .tools(registry)
        .delegation(w.planner.clone())
        .config(config)
        .build()
}

#[tokio::test]
async fn children_that_a_crash_left_unstarted_are_started_at_recovery() {
    let w = world(3);
    let started = w.engine.submit(root("ASK HANG one")).await.unwrap();
    wait_for_state(&w.engine, started.id, S::WaitingForChildren).await;
    let child = loop {
        let all = tree(&w.engine, started.id).await;
        if all.len() == 2 {
            break all[1].clone();
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    };
    w.engine.abort();
    // As if the program had stopped after the parent was suspended and before the child was started.
    let mut unstarted = w.repo.load(child.id).await.unwrap().unwrap();
    unstarted.state = S::Created;
    unstarted.started_at = None;
    unstarted.request.prompt = "late".into();
    let version = unstarted.version;
    w.repo.commit(ranzip_core::Commit::new(unstarted, version)).await.unwrap();

    let again = restarted(&w);
    again.recover().await.unwrap();
    let done = settled(&again, started.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    assert!(done.result.unwrap().text.contains("done: late"));
}

#[tokio::test]
async fn a_retry_after_a_crash_does_not_count_its_own_children_against_the_cap() {
    let w = world(8);
    let parent = w.engine.create(root("FAN")).await.unwrap();
    let make = |key: Option<String>| {
        let mut child = request("x", &[]);
        child.parent = Some(parent.id);
        child.root = Some(parent.id);
        child.depth = 1;
        child.idempotency_key = key;
        child
    };
    // The eight children an earlier attempt made before it stopped, and the 24 others that fill the tree to its cap.
    for index in 0..8 {
        let key = ranzip_core::child_key(&parent.id.to_string(), "call_1_0", index);
        w.engine.create(make(Some(key))).await.unwrap();
    }
    for _ in 0..24 {
        let other = w.engine.create(make(None)).await.unwrap();
        w.engine.cancel(&local(), other.id, None).await.unwrap();
    }
    w.engine.start(&local(), parent.id).await.unwrap();
    let done = settled(&w.engine, parent.id).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let all = tree(&w.engine, parent.id).await;
    assert_eq!(all.len(), 33, "no child was made twice");
    assert!(all.iter().all(|e| e.state.is_terminal()), "and none was left behind");
}

#[tokio::test]
async fn recovery_cancels_unstarted_children_of_a_run_that_is_over() {
    let w = world(2);
    let parent = w.engine.create(root("ASK x")).await.unwrap();
    let mut child = request("x", &[]);
    child.parent = Some(parent.id);
    child.root = Some(parent.id);
    child.depth = 1;
    let child = w.engine.create(child).await.unwrap();
    // The parent ends without its child ever being started.
    let mut ended = w.repo.load(parent.id).await.unwrap().unwrap();
    ended.state = S::Failed;
    ended.finished_at = Some(ranzip_core::Timestamp(5_000));
    let version = ended.version;
    w.repo.commit(ranzip_core::Commit::new(ended, version)).await.unwrap();
    // A run a person made and has not started yet is left alone.
    let mine = w.engine.create(request("later", &[])).await.unwrap();

    w.engine.recover().await.unwrap();
    assert_eq!(w.engine.get(&local(), child.id).await.unwrap().state, S::Cancelled);
    assert_eq!(w.engine.get(&local(), mine.id).await.unwrap().state, S::Created);
}

#[tokio::test]
async fn the_time_the_children_worked_counts_against_their_parent() {
    let w = world(2);
    let done = run(&w.engine, root("ASK SLOW one | SLOW two")).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    // They ran side by side, so the tree worked for as long as the longest of them, not for the sum.
    assert!(done.active_ms >= 200, "{} ms", done.active_ms);
    assert!(done.active_ms < 400, "{} ms", done.active_ms);
}

#[tokio::test]
async fn what_a_cancelled_tree_spent_still_reaches_its_root() {
    let w = world(3);
    let started = w.engine.submit(root("ASK NEST")).await.unwrap();
    // The grandchild that finishes has done so, and the one that hangs is still working.
    tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let all = tree(&w.engine, started.id).await;
            if all.len() == 4 && all.iter().any(|e| e.state == S::Completed) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the tree is under way");
    w.engine.cancel(&local(), started.id, None).await.unwrap();
    // The root's own call, the nested lead's call and the finished grandchild's: 100 µ$ each.
    let total = tokio::time::timeout(Duration::from_secs(5), async {
        loop {
            let cost = w.engine.get(&local(), started.id).await.unwrap().usage.cost_micros;
            if cost >= 300 {
                break cost;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    })
    .await
    .expect("the cost is added up");
    assert_eq!(total, 300);
    // And only once, however often it is looked at again.
    tokio::time::sleep(Duration::from_millis(200)).await;
    let all = tree(&w.engine, started.id).await;
    assert_eq!(all[0].usage.cost_micros, 300);
    assert!(all.iter().filter(|e| e.parent == Some(started.id)).all(|e| e.usage.cost_micros == 200));
}

#[tokio::test]
async fn a_sub_run_may_borrow_what_a_finished_sibling_left_but_never_more_than_its_agent_allows() {
    // One worker runs the siblings in order: the first spends 15 of its 25 tokens, the second passes 25 before its third call.
    for (most, completes) in [(100, true), (25, false)] {
        let w = world(1);
        *w.planner.tokens.lock() = Some((25, most));
        let mut start = root("ASK quick | THRICE");
        start.limits.max_total_tokens = Some(1_000);
        let done = run(&w.engine, start).await;
        assert_eq!(done.state, S::Completed, "{:?}", done.failure);
        let all = tree(&w.engine, done.id).await;
        let second = all.iter().find(|e| e.request.prompt == "THRICE").unwrap();
        if completes {
            assert_eq!(second.state, S::Completed, "{:?}", second.failure);
            assert!(second.borrowed.tokens >= 5 && second.borrowed.tokens <= 10, "{:?}", second.borrowed);
            assert_eq!(second.limits.max_total_tokens, Some(25 + second.borrowed.tokens));
            let names = kinds(&w.engine, second.id).await;
            assert!(names.contains(&"execution.budget.extended"), "{names:?}");
        } else {
            assert_eq!(second.state, S::Failed, "its agent allows no more than 25");
            assert!(second.borrowed.is_empty());
        }
        let spent: u64 = all.iter().filter(|e| e.parent.is_some()).map(|e| e.usage.total_tokens()).sum();
        assert!(spent <= 60 || !completes, "one call may pass a limit, never more: {spent}");
    }
}
