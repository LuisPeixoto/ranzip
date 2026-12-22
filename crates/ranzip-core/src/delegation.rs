//! Delegation: an agent asking other agents to do part of the work (ADR-0029 to ADR-0031).
//!
//! The model calls the tool [`TOOL`] with a list of tasks. The runtime suspends the caller, runs one execution per task, and gives the
//! caller one [`ChildResult`] per task when they have all finished.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::AgentSlug;
use crate::allocate::{Choice, StayReason};
use crate::allocation::{ActivityKind, ActivityProfile, AllocationPolicy, Degree, ModelClass};
use crate::execution::{Execution, FailureKind, NewExecution};
use crate::ids::TenantId;
use crate::state::ExecutionState;
use crate::tool::{Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec};

/// The tool a model calls to delegate.
pub const TOOL: &str = "agents.delegate";
/// Most tasks in one call.
pub const MAX_TASKS: usize = 8;
/// The largest weight a task may be given.
pub const MAX_WEIGHT: u32 = 10;
/// The most steps a task may be given by the agent that delegates it.
pub const MAX_TASK_STEPS: u32 = 1_000;
/// The most tool calls a task may be given by the agent that delegates it.
pub const MAX_TASK_TOOL_CALLS: u32 = 10_000;

/// Deepest nesting: the root is 0, its children 1, and so on.
pub const MAX_DEPTH: u32 = 3;
/// Most descendants one root may ever have.
pub const MAX_DESCENDANTS: usize = 32;
/// Longest task text, in characters.
pub const MAX_TASK_CHARS: usize = 20_000;

/// What allocation records on a child's request, so it is kept with the run and read back when the child ends (ADR-0098).
pub mod meta {
    /// Set to `1` when the child's model was chosen by allocation, not named by a person or an agent's default.
    pub const ALLOCATED: &str = "alloc.auto";
    /// The class the model was chosen from.
    pub const CLASS: &str = "alloc.class";
    /// The codes of the reasons, in order, separated by commas.
    pub const REASONS: &str = "alloc.reasons";
    /// The kind of activity the delegating agent said.
    pub const KIND: &str = "alloc.kind";
    /// The complexity it said.
    pub const COMPLEXITY: &str = "alloc.complexity";
    /// The risk it said.
    pub const RISK: &str = "alloc.risk";
    /// The activity of a piece of work the task belongs to.
    pub const ACTIVITY: &str = "alloc.activity";
    /// How many times the task was tried again on a stronger class before this attempt.
    pub const TRIES: &str = "alloc.tries";
    /// The child this attempt replaces, when it is a retry.
    pub const ESCALATED_FROM: &str = "alloc.escalated_from";
    /// The models earlier attempts at this task could not reach, separated by commas: they are not chosen for it again.
    pub const AVOIDED: &str = "alloc.avoided";
    /// The classes the structure of a piece of work gives its agents, as `agent=class,agent=class`.
    pub const STRUCTURE: &str = "alloc.structure";
    /// The work a run belongs to, so its spend is counted for it.
    pub const WORK: &str = "work";
    /// The project a run belongs to.
    pub const PROJECT: &str = "project";
    /// The task of the plan of a piece of work a run does (ADR-0111).
    pub const PLAN_TASK: &str = "plan_task";
    /// The run does a task of a plan the person approved, so it reaches what the review said it may.
    pub const OF_THE_PLAN: &str = "of_the_plan";
    /// The only folder the run at the top of a planned build may change itself (ADR-0111).
    pub const OWN_WRITES: &str = "own_writes";
}

/// The longest id of an activity a task may name.
pub const MAX_ACTIVITY_ID: usize = 64;

/// One thing to ask of one agent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DelegateTask {
    /// The agent's slug.
    pub agent: String,
    /// The objective, written so that it can be done without the rest of the conversation.
    pub task: String,
    /// Data that goes with the task.
    #[serde(default)]
    pub input: Option<Value>,
    /// A JSON Schema the answer must satisfy.
    #[serde(default)]
    pub expected_output: Option<Value>,
    /// Notes the caller chose to pass on.
    #[serde(default)]
    pub context: Vec<String>,
    /// Workspace read patterns the agent may use, narrower than or equal to the caller's.
    #[serde(default)]
    pub files: Vec<String>,
    /// How large its share of the budget is beside the other tasks of the call, from 1 (the default) to [`MAX_WEIGHT`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight: Option<u32>,
    /// Steps and tool calls this task may use, when the share it would get is not right for it (ADR-0103). Only inside a piece of work,
    /// and never more than the delegating run has left: money, time and the envelope are not touched.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub limits: Option<TaskLimits>,
    /// In a piece of work with a plan: the task of the plan (`T1`, …) this delegation does. It decides the agent that may be asked
    /// and the steps and tool calls the run gets (ADR-0111).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub plan_task: Option<String>,
    /// What kind of activity it is. Together with `complexity` and `risk` it helps Ranzip give the task a model that is enough for it
    /// and no dearer (ADR-0098). It decides nothing about what the agent may do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<ActivityKind>,
    /// How hard it is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub complexity: Option<Degree>,
    /// How much a wrong result would cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub risk: Option<Degree>,
    /// The activity of the piece of work this task is for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub activity: Option<String>,
}

/// The steps and tool calls one task of a delegation may use.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskLimits {
    /// Most steps (model turns) of the task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub steps: Option<u32>,
    /// Most tool calls of the task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_calls: Option<u32>,
}

impl DelegateTask {
    /// What the task says about itself, with the usual value for what it leaves out.
    pub fn profile(&self) -> ActivityProfile {
        ActivityProfile {
            kind: self.kind.unwrap_or_default(),
            complexity: self.complexity.unwrap_or_default(),
            risk: self.risk.unwrap_or_default(),
        }
    }
}

/// The arguments of [`TOOL`].
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DelegateRequest {
    /// The tasks, run at the same time.
    pub tasks: Vec<DelegateTask>,
}

impl DelegateRequest {
    /// Read and check the arguments a model sent. The error is a sentence for the model.
    pub fn parse(arguments: &Value) -> Result<Self, String> {
        let request: DelegateRequest =
            serde_json::from_value(arguments.clone()).map_err(|e| format!("The delegation is not valid: {e}."))?;
        if request.tasks.is_empty() {
            return Err("Delegate at least one task.".into());
        }
        if request.tasks.len() > MAX_TASKS {
            return Err(format!("Delegate at most {MAX_TASKS} tasks in one call."));
        }
        for task in &request.tasks {
            if task.agent.trim().is_empty() {
                return Err("Every task names the agent that should do it.".into());
            }
            if task.task.trim().is_empty() {
                return Err(format!("The task for {} is empty.", task.agent));
            }
            if task.task.chars().count() > MAX_TASK_CHARS {
                return Err(format!("The task for {} is too long ({MAX_TASK_CHARS} characters at most).", task.agent));
            }
            if task.context.len() > 16 || task.context.iter().any(|c| c.chars().count() > 2_000) {
                return Err("Pass at most 16 notes of 2000 characters each.".into());
            }
            if task.files.len() > 16 {
                return Err("Name at most 16 file patterns.".into());
            }
            if task.weight.is_some_and(|w| !(1..=MAX_WEIGHT).contains(&w)) {
                return Err(format!("A task's weight is from 1 to {MAX_WEIGHT}."));
            }
            if let Some(limits) = &task.limits {
                if limits.steps.is_none() && limits.tool_calls.is_none() {
                    return Err("Name the steps or the tool calls in a task's limits, or leave limits out.".into());
                }
                if limits.steps.is_some_and(|n| !(1..=MAX_TASK_STEPS).contains(&n)) {
                    return Err(format!("A task's steps are from 1 to {MAX_TASK_STEPS}."));
                }
                if limits.tool_calls.is_some_and(|n| !(1..=MAX_TASK_TOOL_CALLS).contains(&n)) {
                    return Err(format!("A task's tool calls are from 1 to {MAX_TASK_TOOL_CALLS}."));
                }
            }
            if let Some(activity) = &task.activity
                && (activity.is_empty()
                    || activity.chars().count() > MAX_ACTIVITY_ID
                    || !activity.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')))
            {
                return Err(format!(
                    "The activity of a task is an id of 1 to {MAX_ACTIVITY_ID} letters, digits, dashes, dots and underscores."
                ));
            }
        }
        Ok(request)
    }

    /// The input schema of the tool.
    pub fn schema() -> Value {
        json!({
            "type": "object",
            "properties": {
                "tasks": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": MAX_TASKS,
                    "items": {
                        "type": "object",
                        "properties": {
                            "agent": {"type": "string", "minLength": 1, "maxLength": 48, "description": "The slug of the agent to ask."},
                            "task": {"type": "string", "minLength": 1, "maxLength": MAX_TASK_CHARS, "description": "What to do, with the goal, the form of the answer and where to look. The agent does not see this conversation."},
                            "input": {"description": "Data that goes with the task (any JSON)."},
                            "expected_output": {"type": "object", "description": "A JSON Schema the answer must satisfy."},
                            "context": {"type": "array", "maxItems": 16, "items": {"type": "string", "maxLength": 2000}, "description": "Notes to pass on."},
                            "files": {"type": "array", "maxItems": 16, "items": {"type": "string", "maxLength": 512}, "description": "Workspace patterns the agent may read."},
                            "weight": {"type": "integer", "minimum": 1, "maximum": MAX_WEIGHT, "description": "The size of this task's share of the budget beside the others (default 1). Give more to the harder tasks."},
                            "limits": {
                                "type": "object",
                                "properties": {
                                    "steps": {"type": "integer", "minimum": 1, "maximum": MAX_TASK_STEPS},
                                    "tool_calls": {"type": "integer", "minimum": 1, "maximum": MAX_TASK_TOOL_CALLS}
                                },
                                "additionalProperties": false,
                                "description": "Inside a piece of work only: the steps and tool calls this task may use, when its usual share is too small or too large for it. Never more than you have left; money and time are not touched."
                            },
                            "plan_task": {"type": "string", "maxLength": 8, "description": "In a piece of work with a plan: the id of the task of the plan this does (T1, …). Required when the agent owns a task of it."},
                            "kind": {"type": "string", "enum": ["plan", "research", "code", "review", "write", "operate", "other"], "description": "What kind of work it is. Helps pick a model that is enough for it."},
                            "complexity": {"type": "string", "enum": ["low", "medium", "high"], "description": "How hard it is. Say high only when it needs the most capable model."},
                            "risk": {"type": "string", "enum": ["low", "medium", "high"], "description": "How costly a wrong result would be."},
                            "activity": {"type": "string", "maxLength": MAX_ACTIVITY_ID, "description": "The id of the activity of the work this task belongs to, when there is one."}
                        },
                        "required": ["agent", "task"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["tasks"],
            "additionalProperties": false
        })
    }
}

/// What came back from one task. A task that failed or was cancelled is reported here, not raised.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct ChildResult {
    /// The agent that was asked.
    pub agent: String,
    /// The version of it that ran, when known.
    pub version: Option<u32>,
    /// What it was asked.
    pub task: String,
    /// Where the child ended: `completed`, `failed` or `cancelled`.
    pub state: String,
    /// Its answer.
    pub answer: Option<String>,
    /// The answer as data, when an expected output was given.
    pub structured: Option<Value>,
    /// Why it did not complete.
    pub error: Option<String>,
    /// Model steps it took.
    pub steps: u32,
    /// Tool calls it made.
    pub tool_calls: u32,
    /// What it cost, in millionths of a dollar.
    pub cost_micros: u64,
    /// Its execution, to look at.
    pub child_id: String,
    /// The model it was asked to use.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// The class that model was chosen from, when allocation chose it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<ModelClass>,
    /// How many attempts the task took, counting the ones on a weaker class that failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub attempts: Option<u32>,
    /// What kind of failure it was, when it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub failure_kind: Option<FailureKind>,
    /// The child this attempt took over from, when it is a retry on a stronger class.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub escalated_from: Option<String>,
    /// Why a task that failed was not tried again on a stronger class (a code of [`crate::StayReason`]), when it could have been.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub not_escalated: Option<String>,
}

impl ChildResult {
    /// The result of a child that has finished.
    pub fn of(task: &DelegateTask, child: &Execution) -> Self {
        let error = match child.state {
            ExecutionState::Completed => None,
            ExecutionState::Failed => {
                Some(child.failure.as_ref().map_or_else(|| "It failed.".to_string(), |f| f.message.clone()))
            }
            ExecutionState::Cancelled => {
                Some(child.cancel_reason.clone().unwrap_or_else(|| "It was cancelled.".into()))
            }
            other => Some(format!("It had not finished: it was {other}.")),
        };
        Self {
            agent: task.agent.clone(),
            version: child.agent.as_ref().map(|a| a.version),
            task: task.task.clone(),
            state: child.state.as_str().to_string(),
            answer: child.result.as_ref().map(|r| r.text.clone()),
            structured: child.result.as_ref().and_then(|r| r.structured.clone()),
            error,
            steps: child.iteration,
            tool_calls: child.usage.tool_calls,
            cost_micros: child.usage.cost_micros,
            child_id: child.id.to_string(),
            model: Some(child.request.model.clone()).filter(|m| !m.is_empty()),
            class: child.request.metadata.get(meta::CLASS).and_then(|c| c.parse().ok()),
            attempts: None,
            failure_kind: child.failure.as_ref().map(|f| f.kind),
            escalated_from: child.request.metadata.get(meta::ESCALATED_FROM).cloned(),
            not_escalated: None,
        }
    }
}

/// A task with the execution that will carry it out.
#[derive(Clone, Debug)]
pub struct PlannedChild {
    /// The task as the model wrote it.
    pub task: DelegateTask,
    /// The execution to create. Its parent, root, depth, grants, limits and agent are set by the planner.
    pub new: NewExecution,
}

/// What a planner needs to know about where the call comes from.
pub struct PlanContext<'a> {
    /// The execution that is delegating.
    pub parent: &'a Execution,
    /// The call, which names the children's idempotency keys.
    pub call_id: &'a str,
    /// The parent's ancestors, nearest first (empty for a root).
    pub ancestors: Vec<Execution>,
    /// How many descendants the root already has.
    pub descendants: usize,
}

/// Holds the delegations of a piece of work to its plan (ADR-0111): which agent does which task, in what order, and with what limits.
#[async_trait]
pub trait PlanGate: Send + Sync {
    /// The steps and tool calls each task of the call gets (`None` leaves its usual share), or why the call is refused: a sentence
    /// for the model.
    async fn gate(&self, parent: &Execution, request: &DelegateRequest) -> Result<Vec<Option<TaskLimits>>, String>;
}

/// Turns the tasks of one delegate call into executions: checks who may be asked, narrows grants, splits the budget and shapes the
/// handoff. Implemented in `ranzip-agents`; the runtime only runs what it plans.
#[async_trait]
pub trait DelegationPlanner: Send + Sync {
    /// The executions for these tasks, in the same order, or the reason the delegation is refused (a sentence for the model).
    async fn plan(&self, context: PlanContext<'_>, request: &DelegateRequest) -> Result<Vec<PlannedChild>, String>;

    /// Whether a task that failed is tried again on a stronger class of model, and the execution that does it (ADR-0098). The default
    /// never does: a planner that does not allocate has nothing stronger to offer. The engine asks only for a task of a call that is
    /// waiting for its children, never for one that was cancelled, and it carries the answer out itself.
    async fn replan(&self, _request: ReplanRequest<'_>) -> Result<Replan, String> {
        Ok(Replan::Stay(StayReason::Off))
    }
}

/// A task that failed, and what the planner needs to decide about trying it again.
pub struct ReplanRequest<'a> {
    /// Where the call comes from, as for [`DelegationPlanner::plan`].
    pub context: PlanContext<'a>,
    /// The task as it was asked.
    pub task: &'a DelegateTask,
    /// Its place among the tasks of the call.
    pub index: usize,
    /// The attempt that failed.
    pub failed: &'a Execution,
    /// How many times the task was already tried again.
    pub tries: u8,
    /// The idempotency key of the new attempt, which also seeds anything that must repeat after a restart.
    pub key: &'a str,
}

/// What to do about a failed task.
pub enum Replan {
    /// Leave it failed, for this reason.
    Stay(StayReason),
    /// Try it again.
    Retry(Box<Retry>),
}

/// A new attempt at a task, on a stronger class.
pub struct Retry {
    /// The execution to create. Its parent, root and depth are set by the runtime.
    pub child: PlannedChild,
    /// The class the failed attempt ran on, when known.
    pub from: Option<ModelClass>,
    /// The class of the new attempt.
    pub to: ModelClass,
}

/// What an allocator is asked when a child is planned.
pub struct AllocationRequest<'a> {
    /// The owner.
    pub tenant: &'a TenantId,
    /// The agent that will do the task.
    pub agent: &'a AgentSlug,
    /// That agent's own model: what is used when the allocator has no better one.
    pub agent_default: &'a str,
    /// The models the agent and the run that asked it both allow. Empty means any.
    pub allowed: &'a [String],
    /// What the delegating agent said about the task.
    pub profile: ActivityProfile,
    /// The least class the choice may have, when a failed attempt is being tried again.
    pub at_least: Option<ModelClass>,
    /// The money the child has, when it is limited.
    pub share_micros: Option<u64>,
    /// The child's key: the same task always gets the same exploration roll.
    pub key: &'a str,
    /// The activity of the work the task is for, when there is one.
    pub activity: Option<&'a str>,
    /// The rank the caller gives the agent when it is no worker (the coordinator of a piece of work is strategic).
    pub rank: Option<crate::allocation::Rank>,
    /// The class the structure of the work gives the agent, when the work has one.
    pub structure_class: Option<ModelClass>,
    /// Models not to choose: the ones earlier attempts at this task could not reach.
    pub avoid: &'a [String],
}

/// Chooses the model of a delegated child (ADR-0098). Implemented by the workforce and given to the planner after both exist; with none,
/// every child uses its agent's own model, as before. It only narrows: the planner checks what it returns against everything the
/// run above allows and keeps the agent's own model when the answer does not pass.
#[async_trait]
pub trait ModelAllocator: Send + Sync {
    /// The model for this task, or `None` to leave the agent's own.
    async fn allocate(&self, request: &AllocationRequest<'_>) -> Option<Choice>;

    /// The policy that holds for the tenant, or `None` when there is none (then nothing is escalated).
    async fn policy(&self, _tenant: &TenantId) -> Option<AllocationPolicy> {
        None
    }
}

/// The tool the model sees. The runtime handles its calls itself (it must suspend the caller), so [`Tool::call`] is never reached.
pub struct DelegateTool {
    spec: ToolSpec,
}

impl Default for DelegateTool {
    fn default() -> Self {
        Self::new()
    }
}

impl DelegateTool {
    /// The tool, described for the model.
    pub fn new() -> Self {
        let mut spec = ToolSpec::new(
            TOOL,
            "Ask other agents",
            format!(
                "Ask other agents to do part of the work, up to {MAX_TASKS} tasks at once, and wait for all of them. Each task goes to one \
                 agent you may ask (they are listed in <available_agents>). The agent does not see this conversation: write the goal, \
                 the form of the answer you need, and where to look. You get one result per task, each with its answer or the reason it \
                 failed. Ask for what can be done at the same time in one call. Work can be nested {MAX_DEPTH} levels deep."
            ),
            DelegateRequest::schema(),
        );
        // It starts work but changes nothing itself; repeating it after a crash finds the same children (idempotency keys).
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: true, open_world: false };
        spec.timeout_ms = 30_000;
        spec.max_output_bytes = 192 * 1024;
        Self { spec }
    }
}

#[async_trait]
impl Tool for DelegateTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _ctx: &ToolContext, _args: Value) -> Result<Value, ToolError> {
        Err(ToolError::Failed("Delegation is carried out by the runtime, which is not available here.".into()))
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        let request = DelegateRequest::parse(args).ok()?;
        let names: Vec<&str> = request.tasks.iter().map(|t| t.agent.as_str()).collect();
        Some(format!("Ask {} to do {} task(s)", names.join(", "), request.tasks.len()))
    }
}

/// The key that makes creating the same child twice return the first one.
pub fn child_key(parent: &str, call_id: &str, index: usize) -> String {
    format!("delegate:{parent}:{call_id}:{index}")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn task(agent: &str, text: &str) -> Value {
        json!({"agent": agent, "task": text})
    }

    #[test]
    fn a_valid_request_is_read_and_limits_are_enforced_with_sentences() {
        let ok = DelegateRequest::parse(&json!({"tasks": [task("researcher", "Find it.")]})).unwrap();
        assert_eq!(ok.tasks[0].agent, "researcher");
        assert!(ok.tasks[0].context.is_empty() && ok.tasks[0].expected_output.is_none());

        let many: Vec<Value> = (0..9).map(|_| task("a", "x")).collect();
        assert!(DelegateRequest::parse(&json!({"tasks": many})).unwrap_err().contains("at most 8"));
        assert!(DelegateRequest::parse(&json!({"tasks": []})).unwrap_err().contains("at least one"));
        assert!(DelegateRequest::parse(&json!({"tasks": [task("", "x")]})).unwrap_err().contains("names the agent"));
        assert!(DelegateRequest::parse(&json!({"tasks": [task("a", "  ")]})).unwrap_err().contains("is empty"));
        assert!(
            DelegateRequest::parse(&json!({"tasks": [{"agent": "a", "task": "x", "bogus": 1}]})).is_ok(),
            "unknown keys are ignored"
        );
        assert!(DelegateRequest::parse(&json!({"nope": 1})).unwrap_err().contains("not valid"));
        let long = "x".repeat(MAX_TASK_CHARS + 1);
        assert!(DelegateRequest::parse(&json!({"tasks": [task("a", &long)]})).unwrap_err().contains("too long"));
        let notes: Vec<String> = (0..17).map(|i| i.to_string()).collect();
        assert!(DelegateRequest::parse(&json!({"tasks": [{"agent": "a", "task": "x", "context": notes}]})).is_err());
    }

    #[test]
    fn the_schema_asks_for_tasks_and_names_the_limits() {
        let schema = DelegateRequest::schema();
        assert_eq!(schema["required"], json!(["tasks"]));
        assert_eq!(schema["properties"]["tasks"]["maxItems"], MAX_TASKS);
        assert_eq!(schema["properties"]["tasks"]["items"]["required"], json!(["agent", "task"]));
    }

    #[test]
    fn what_a_task_says_about_itself_is_read_as_words_and_taken_as_medium_when_it_says_nothing() {
        let ok = DelegateRequest::parse(&json!({"tasks": [
            {"agent": "a", "task": "x", "kind": "code", "complexity": "high", "risk": "low", "activity": "act-1.a_b"},
            {"agent": "b", "task": "y"}
        ]}))
        .unwrap();
        let p = ok.tasks[0].profile();
        assert_eq!((p.kind, p.complexity, p.risk), (ActivityKind::Code, Degree::High, Degree::Low));
        assert_eq!(ok.tasks[0].activity.as_deref(), Some("act-1.a_b"));
        assert_eq!(ok.tasks[1].profile(), ActivityProfile::default());
        assert_eq!(ok.tasks[1].profile().complexity, Degree::Medium);
    }

    #[test]
    fn a_word_a_model_invents_is_refused_with_a_sentence_and_so_is_a_bad_activity_id() {
        for bad in [json!({"kind": "rm -rf"}), json!({"complexity": "enormous"}), json!({"risk": 3})] {
            let mut t = task("a", "x");
            t.as_object_mut().unwrap().extend(bad.as_object().unwrap().clone());
            assert!(DelegateRequest::parse(&json!({"tasks": [t]})).unwrap_err().contains("not valid"));
        }
        for bad in ["", "has space", "a/b", &"x".repeat(MAX_ACTIVITY_ID + 1)] {
            let mut t = task("a", "x");
            t["activity"] = json!(bad);
            assert!(DelegateRequest::parse(&json!({"tasks": [t]})).unwrap_err().contains("activity"), "{bad:?}");
        }
    }

    #[test]
    fn the_schema_lists_the_words_a_model_may_use_for_a_profile() {
        let schema = DelegateRequest::schema();
        let props = &schema["properties"]["tasks"]["items"]["properties"];
        assert_eq!(props["complexity"]["enum"], json!(["low", "medium", "high"]));
        assert_eq!(props["kind"]["enum"].as_array().unwrap().len(), 7);
        assert_eq!(schema["properties"]["tasks"]["items"]["additionalProperties"], false);
    }

    #[test]
    fn a_finished_child_reports_the_model_it_used_the_class_and_how_it_failed() {
        let mut new = NewExecution::default();
        new.request.model = "a/small".into();
        new.request.metadata.insert(meta::CLASS.into(), "economy".into());
        new.request.metadata.insert(meta::ESCALATED_FROM.into(), "child-0".into());
        let mut child = Execution::new(crate::ids::ExecutionId::new(), new, crate::time::Timestamp(0));
        child.state = ExecutionState::Failed;
        child.failure = Some(crate::execution::Failure::new(FailureKind::Validation, "Rejected too many times."));
        let result =
            ChildResult::of(&DelegateTask { agent: "a".into(), task: "t".into(), ..Default::default() }, &child);
        assert_eq!(result.model.as_deref(), Some("a/small"));
        assert_eq!(result.class, Some(ModelClass::Economy));
        assert_eq!(result.failure_kind, Some(FailureKind::Validation));
        assert_eq!(result.escalated_from.as_deref(), Some("child-0"));
        // An older record, written before these fields, still reads.
        let old = r#"{"agent":"a","version":1,"task":"t","state":"completed","answer":"x","structured":null,"error":null,"steps":1,"tool_calls":0,"cost_micros":5,"child_id":"c"}"#;
        let again: ChildResult = serde_json::from_str(old).unwrap();
        assert_eq!((again.model, again.class, again.attempts), (None, None, None));
    }

    #[test]
    fn child_keys_are_stable_and_distinct() {
        assert_eq!(child_key("p", "call_1_0", 2), "delegate:p:call_1_0:2");
        assert_ne!(child_key("p", "call_1_0", 0), child_key("p", "call_1_0", 1));
    }
}
