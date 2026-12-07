//! Proposing a plan (ADR-0090). A draft is checked against what exists and what its own earlier steps make, so a plan a
//! person reads is one that can be applied. What each step still asks is worked out here from the state at that point,
//! never taken from the model. Nothing is changed: the only thing written is the proposed plan, and the open plan it
//! takes the place of.

use std::sync::{Arc, Weak};

use async_trait::async_trait;
use ranzip_core::plan::{Known, Operation, Plan, PlanDraft, PlanFilter, PlanStatus, sensitivity};
use ranzip_core::{
    Action, ConversationId, ExecutionId, Permission, PlanId, Tool, ToolAnnotations, ToolContext, ToolError, ToolSource,
    ToolSpec, redact,
};
use serde_json::{Value, json};

use crate::tools::{Platform, because, clean, failed};

/// The resource a run must be allowed to act on to propose a plan. Only the assistant's run is given it.
pub const PLAN: &str = "platform:plan";
/// The tool that proposes.
pub const PROPOSE: &str = "plan.propose";

/// The most problems one refusal lists.
const MOST_PROBLEMS: usize = 40;
/// The most bytes of one problem or warning.
const SENTENCE: usize = 600;
/// The most bytes of a refusal given back to the model, so that it can correct every step at once.
const REFUSAL: usize = 12_000;

mod agents;
mod board;
mod sim;
mod workflows;

use sim::Sim;

/// Why a draft did not become a plan.
#[derive(Debug)]
pub enum ProposeError {
    /// The draft would not apply as written; each sentence says why, so it can be corrected.
    Invalid(Vec<String>),
    /// Ranzip could not read or write what it needed.
    Failed(String),
}

impl std::fmt::Display for ProposeError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ProposeError::Invalid(problems) => write!(f, "The plan was not accepted:\n{}", problems.join("\n")),
            ProposeError::Failed(why) => write!(f, "The plan could not be proposed: {why}"),
        }
    }
}

impl std::error::Error for ProposeError {}

/// A plan that was accepted.
#[derive(Clone, Debug)]
pub struct Proposed {
    /// As it was kept.
    pub plan: Plan,
    /// What the person should know that does not stop it.
    pub warnings: Vec<String>,
    /// The open plans of the conversation it took the place of.
    pub replaced: Vec<PlanId>,
}

/// Why one step was not accepted.
enum Problem {
    /// The step is wrong.
    Step(String),
    /// Something of Ranzip failed.
    Platform(String),
}

type Checked<T> = std::result::Result<T, Problem>;

fn no(sentence: impl Into<String>) -> Problem {
    Problem::Step(sentence.into())
}

fn broke(error: impl std::fmt::Display) -> Problem {
    Problem::Platform(error.to_string())
}

/// A rule of the core that a step broke, in its own sentence.
fn rule(error: ranzip_core::Error) -> Problem {
    Problem::Step(error.to_string())
}

/// A refusal of a step as a sentence of its own, for the person who reads why it failed.
fn sentence(why: &str) -> String {
    let mut letters = why.chars();
    letters.next().map(|first| first.to_uppercase().chain(letters).collect()).unwrap_or_default()
}

fn unreadable(error: impl std::fmt::Display) -> ProposeError {
    ProposeError::Failed(clean(&error.to_string(), SENTENCE))
}

impl Platform {
    /// What is true now about one step of an approved plan, or why it cannot be applied as things are.
    pub(crate) async fn standing(
        &self,
        index: usize,
        operation: &Operation,
    ) -> ranzip_core::Result<std::result::Result<Known, String>> {
        let storage = |why: String| ranzip_core::Error::Storage(why);
        let mut sim = Sim::read(self).await.map_err(|e| storage(e.to_string()))?;
        let mut copy = operation.clone();
        // A stored step names its model already, so none is filled in here.
        match sim.check(self, "", index, &mut copy).await {
            Ok(mut known) => {
                if known.against.is_none() {
                    known.against = self.seen(&copy).await?;
                }
                Ok(Ok(known))
            }
            Err(Problem::Step(why)) => Ok(Err(sentence(&clean(&why, SENTENCE)))),
            Err(Problem::Platform(why)) => Err(storage(clean(&why, SENTENCE))),
        }
    }

    /// Check a draft and keep it as a proposed plan of the conversation. `model` is what an agent the plan creates uses
    /// when the draft names none.
    pub async fn propose(
        &self,
        conversation: ConversationId,
        run: ExecutionId,
        model: &str,
        mut draft: PlanDraft,
    ) -> std::result::Result<Proposed, ProposeError> {
        let refuse = |sentence: &str| ProposeError::Invalid(vec![clean(sentence, SENTENCE)]);
        // First of all, so that no later sentence can quote one.
        let written = serde_json::to_value(&draft).map_err(unreadable)?;
        if redact(written.clone()) != written {
            return Err(refuse(
                "The plan holds something that looks like a secret. Never put keys or passwords in a plan: add a needs_you step so the person enters them.",
            ));
        }
        draft.validate().map_err(|e| refuse(&e.to_string()))?;
        let mut sim = Sim::read(self).await?;
        let mut problems = Vec::new();
        let mut asks = Vec::new();
        let mut bound = Vec::new();
        for (index, step) in draft.steps.iter_mut().enumerate() {
            match sim.check(self, model, index, &mut step.operation).await {
                Ok(known) => {
                    asks.push(sensitivity(&step.operation, &known));
                    bound.push((index, known.against, known.acts));
                }
                Err(Problem::Step(why)) => problems.push(clean(&format!("Step {index}: {why}"), SENTENCE)),
                Err(Problem::Platform(why)) => return Err(unreadable(why)),
            }
        }
        if !problems.is_empty() {
            problems.truncate(MOST_PROBLEMS);
            return Err(ProposeError::Invalid(problems));
        }
        // What was filled in must still fit.
        draft.validate().map_err(|e| refuse(&e.to_string()))?;
        let now = self.clock.now();
        let mut plan = Plan::propose(self.tenant.clone(), conversation.clone(), run, draft, asks, now);
        for (index, mut against, acts) in bound {
            let Some(step) = plan.steps.get(index) else { continue };
            // A step that still asks is about what is there now. What an earlier step changes first, and what a team's
            // lead may do by then, is read when it asks.
            // Deleting a task takes it out of what others wait for, which a change of that list must not trip over.
            let rewaits = matches!(step.operation, Operation::UpdateTask { depends_on: Some(_), .. });
            let later = matches!(step.operation, Operation::HireWorker { .. })
                || plan.steps.iter().take(index).any(|earlier| {
                    earlier.operation.bears_on(&step.operation)
                        || (rewaits && matches!(earlier.operation, Operation::DeleteTask { .. }))
                });
            if against.is_none() && !step.sensitivity.is_empty() && !later {
                against = self.seen(&step.operation).await.map_err(unreadable)?;
            }
            if let Some(against) = against {
                plan.bind(index, against, acts).map_err(unreadable)?;
            }
        }
        self.plans.insert_plan(&plan).await.map_err(unreadable)?;
        let filter = PlanFilter { conversation: Some(conversation), open: true, limit: usize::MAX };
        let mut warnings = sim.warnings;
        let mut replaced = Vec::new();
        for mut older in self.plans.plans(&self.tenant, &filter).await.map_err(unreadable)? {
            // Only what came before: of two proposals made at once, one must be left standing.
            if (older.created_at, older.id.to_string()) >= (plan.created_at, plan.id.to_string()) {
                continue;
            }
            let title = clean(&older.title, SENTENCE);
            if older.status == PlanStatus::Proposed {
                older.replace(plan.id, now).map_err(unreadable)?;
                // The new plan is kept already. An older one answered meanwhile is left as that answer put it.
                match self.plans.save_plan(&mut older).await {
                    Ok(()) => replaced.push(older.id),
                    Err(_) => warnings.push(format!("The plan “{title}” changed meanwhile and was not replaced.")),
                }
            } else {
                warnings.push(format!(
                    "The plan “{title}” of this conversation is still being applied. Approving this one stops what it has not done."
                ));
            }
        }
        Ok(Proposed { plan, warnings, replaced })
    }
}

/// What the assistant's run is allowed beyond reading: proposing.
pub fn plan_grants() -> ranzip_core::Grants {
    ranzip_core::Grants::none()
        .with(Permission::new(Action::Execute, PLAN))
        .with(Permission::new(Action::UseTool, PROPOSE))
}

/// The tool that proposes a plan. It holds the platform weakly, like the read tools.
pub fn plan_tool(platform: Weak<Platform>) -> Arc<dyn Tool> {
    let schema = json!({
        "type": "object",
        "properties": {
            "title": {"type": "string", "description": "A short name for the plan."},
            "summary": {"type": "string", "description": "What it achieves, for the person."},
            "reused": {
                "type": "array",
                "description": "What exists and the plan builds on.",
                "items": {
                    "type": "object",
                    "properties": {"kind": {"type": "string"}, "name": {"type": "string"}, "note": {"type": "string"}},
                    "required": ["kind", "name"],
                },
            },
            "steps": {
                "type": "array",
                "description": "What to do, in order. platform.describe lists every operation with an example.",
                "items": {
                    "type": "object",
                    "properties": {
                        "operation": {"type": "object", "properties": {"op": {"type": "string"}}, "required": ["op"]},
                        "why": {"type": "string", "description": "Why, in a line."},
                    },
                    "required": ["operation"],
                },
            },
            "not_possible": {
                "type": "array",
                "description": "What was asked that Ranzip cannot do yet.",
                "items": {"type": "string"},
            },
        },
        "required": ["title", "steps"],
        "additionalProperties": false,
    });
    let mut spec = ToolSpec::new(
        PROPOSE,
        "plan propose",
        "Propose a plan for the person to read and approve. Nothing is changed until they do. It is checked against what \
         exists; when it is refused, correct what each sentence says and propose again.",
        schema,
    );
    spec.annotations = ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: false };
    spec.required_permissions = vec![Permission::new(Action::Execute, PLAN)];
    spec.requires_approval = false;
    // No other run is shown it.
    spec.reserved = true;
    spec.source = ToolSource::Builtin;
    spec.timeout_ms = 60_000;
    Arc::new(ProposeTool { spec, platform })
}

struct ProposeTool {
    spec: ToolSpec,
    platform: Weak<Platform>,
}

#[async_trait]
impl Tool for ProposeTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> std::result::Result<Value, ToolError> {
        if !ctx.grants.allows(&Permission::new(Action::Execute, PLAN)) {
            return Err(failed("Only the assistant may propose a plan."));
        }
        let platform = self.platform.upgrade().ok_or_else(|| failed("Ranzip is closing."))?;
        if ctx.tenant != platform.tenant {
            return Err(failed("This run belongs to someone else."));
        }
        let conversation = ctx
            .conversation
            .clone()
            .ok_or_else(|| failed("A plan belongs to a conversation, and this run has none."))?;
        let draft: PlanDraft =
            serde_json::from_value(args).map_err(|e| failed(format!("The plan could not be read: {e}")))?;
        let run = platform.executions.get(&platform.tenant, ctx.execution_id).await.map_err(because)?;
        let out = platform
            .propose(conversation, ctx.execution_id, &run.request.model, draft)
            .await
            .map_err(|e| ToolError::Failed(clean(&e.to_string(), REFUSAL)))?;
        let asks: Vec<Value> = out
            .plan
            .steps
            .iter()
            .enumerate()
            .filter(|(_, step)| !step.sensitivity.is_empty())
            .map(|(index, step)| json!({"step": index, "because": step.sensitivity}))
            .collect();
        Ok(json!({
            "plan": out.plan.id.to_string(),
            "status": out.plan.status.as_str(),
            "steps": out.plan.steps.len(),
            "asks_again": asks,
            "warnings": out.warnings,
            "replaced": out.replaced.iter().map(ToString::to_string).collect::<Vec<_>>(),
            "next": "The person reads the plan and approves it. Nothing was changed yet: do not say it was done.",
        }))
    }
}
