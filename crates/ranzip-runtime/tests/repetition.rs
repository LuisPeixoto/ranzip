//! A call that gives the same result again and again, with nothing else changing, is told about and then stops the run (#195). What is
//! repeated after something changed is not.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use common::*;
use ranzip_core::{
    Execution, ExecutionState as S, LimitKind, Limits, Tool, ToolAnnotations, ToolContext, ToolError, ToolRegistry,
    ToolSpec,
};
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use ranzip_sim::{ScriptedModel, Turn};
use serde_json::{Value, json};

const WARNING: &str = "[Ranzip: this call has now given the same result";

fn say(text: &str) -> Value {
    json!({ "text": text })
}

/// `look` reads and always says the same, `broken` always fails the same way, `edit` changes something, and `poll` asks outside.
struct Probe {
    spec: ToolSpec,
    runs: AtomicU32,
}

impl Probe {
    fn new(id: &str, read_only: bool, open_world: bool) -> Arc<Self> {
        let schema =
            json!({"type": "object", "properties": {"text": {"type": "string"}}, "additionalProperties": false});
        let mut spec = ToolSpec::new(id, id, "A test tool", schema);
        spec.annotations = ToolAnnotations { read_only, destructive: false, idempotent: read_only, open_world };
        Arc::new(Self { spec, runs: AtomicU32::new(0) })
    }

    fn count(&self) -> u32 {
        self.runs.load(Ordering::SeqCst)
    }
}

#[async_trait]
impl Tool for Probe {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _: &ToolContext, args: Value) -> Result<Value, ToolError> {
        self.runs.fetch_add(1, Ordering::SeqCst);
        match self.spec.id.as_str() {
            "broken" => Err(ToolError::Failed("the disk is full".into())),
            _ => Ok(json!({ "said": args.get("text").cloned().unwrap_or(Value::Null) })),
        }
    }
}

struct Ran {
    model: Arc<ScriptedModel>,
    look: Arc<Probe>,
    broken: Arc<Probe>,
    edit: Arc<Probe>,
    poll: Arc<Probe>,
    done: Execution,
}

/// Run these calls, one a turn, and then an answer, with room for all of them.
async fn run_calls(calls: Vec<(&str, Value)>) -> Ran {
    let mut turns: Vec<Turn> = calls.iter().map(|(tool, args)| Turn::call(tool, args.clone())).collect();
    turns.push(Turn::Say("done".into()));
    let model = Arc::new(ScriptedModel::new(turns));
    let tools = [
        Probe::new("look", true, false),
        Probe::new("broken", false, false),
        Probe::new("edit", false, false),
        Probe::new("poll", true, true),
    ];
    let registry = Arc::new(InMemoryToolRegistry::new());
    for tool in &tools {
        registry.register(tool.clone()).unwrap();
    }
    let engine =
        Engine::builder(Arc::new(MemoryRepository::new()), model.clone()).tools(registry).config(fast_config()).build();
    let limits = Limits { max_iterations: 100, max_tool_calls: 100, ..Limits::default() };
    let done = run(&engine, with_limits(request("go", &["look", "broken", "edit", "poll"]), limits)).await;
    let [look, broken, edit, poll] = tools;
    Ran { model, look, broken, edit, poll, done }
}

/// How many of the results the model was shown last carry the warning.
fn warned(ran: &Ran) -> usize {
    let last = ran.model.requests().last().cloned().expect("a request");
    serde_json::to_string(&last.messages).unwrap().matches(WARNING).count()
}

fn stopped_for_repetition(done: &Execution, tool: &str) {
    assert_eq!(done.state, S::Failed, "{:?}", done.failure);
    let failure = done.failure.as_ref().unwrap();
    assert_eq!(failure.limit, Some(LimitKind::Repetition), "{}", failure.message);
    assert!(failure.message.contains(tool) && failure.message.contains("10 times"), "{}", failure.message);
}

#[tokio::test]
async fn the_same_call_with_the_same_result_is_warned_about_and_then_stops_the_run() {
    let ran = run_calls(vec![("look", say("a")); 14]).await;
    stopped_for_repetition(&ran.done, "look");
    assert_eq!(ran.look.count(), 10);
    // The third to the ninth result were shown to the model with the warning.
    assert_eq!(warned(&ran), 7);
}

#[tokio::test]
async fn an_error_that_comes_back_the_same_counts_too() {
    let ran = run_calls(vec![("broken", json!({})); 14]).await;
    stopped_for_repetition(&ran.done, "broken");
    assert_eq!(ran.broken.count(), 10);
}

#[tokio::test]
async fn going_round_two_calls_counts_each_of_them() {
    let calls = (0..24).map(|i| ("look", say(if i % 2 == 0 { "a" } else { "b" }))).collect();
    let ran = run_calls(calls).await;
    stopped_for_repetition(&ran.done, "look");
    assert_eq!(ran.look.count(), 19);
}

#[tokio::test]
async fn going_round_two_calls_that_may_change_something_counts_too() {
    // Writing one thing and then putting back the other brings nothing new after the first of each.
    let calls = (0..24).map(|i| ("edit", say(if i % 2 == 0 { "x" } else { "y" }))).collect();
    let ran = run_calls(calls).await;
    stopped_for_repetition(&ran.done, "edit");
    // The second call is the first thing that is new after the first, so it is the one that gets to ten.
    assert_eq!(ran.edit.count(), 20);
}

#[tokio::test]
async fn running_something_again_after_a_change_is_not_repeating() {
    let mut calls = Vec::new();
    for change in 0..15 {
        calls.push(("broken", json!({})));
        calls.push(("edit", say(&format!("change {change}"))));
    }
    let ran = run_calls(calls).await;
    assert_eq!(ran.done.state, S::Completed, "{:?}", ran.done.failure);
    assert_eq!((ran.broken.count(), ran.edit.count()), (15, 15));
    assert_eq!(warned(&ran), 0);
}

#[tokio::test]
async fn asking_outside_until_it_is_done_is_only_warned_about() {
    let ran = run_calls(vec![("poll", json!({})); 14]).await;
    assert_eq!(ran.done.state, S::Completed, "{:?}", ran.done.failure);
    assert_eq!((ran.poll.count(), warned(&ran)), (14, 12));
}
