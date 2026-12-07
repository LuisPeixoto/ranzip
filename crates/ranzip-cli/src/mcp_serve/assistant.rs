//! The assistant over MCP (ADR-0090): ask it, read the plans it proposes, and pass on the person's answer to one.
//!
//! The assistant reads everything in Ranzip, so it is offered only with `--allow-assistant`. A client continues and answers
//! only the conversations it started; `--allow-read-runs` lets it read the others, never write into them. A plan is
//! answered only after the person said so, an approval only with the plan shown whole; the steps that ask again are
//! answered in Ranzip, never here.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ranzip_assistant::assistant::Ask;
use ranzip_core::plan::{Decision, Plan, PlanFilter, PlanStatus};
use ranzip_core::{ConversationId, PlanId, Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec};
use ranzip_mcp::Confirmation;
use serde_json::{Value, json};

use super::{MAX_WAIT_SECONDS, RunShared, failed};
use crate::assistant::{replaced_by_approving, replacement, seen, summary, text};
use crate::render::{shorten, visible};

/// The most plans one listing names.
const MAX_PLANS: usize = 20;
/// The most plans an answer of the assistant carries with their text.
const MAX_PROPOSED: usize = 3;
/// The most of a plan's text a result carries, in bytes.
const MAX_PLAN_TEXT: usize = 16 * 1024;
/// The most of the assistant's answer a result carries, in bytes.
const MAX_ANSWER: usize = 16 * 1024;
/// Room for the above with JSON around it, so a result is never cut in the middle.
const MAX_OUTPUT: usize = 192 * 1024;
/// The most of a plan put to the person, in characters. Nobody can agree to what they were not shown.
const MAX_SHOWN: usize = 4_000;
/// Who an answer given through MCP is recorded as.
const ANSWERER: &str = "mcp client, confirmed by the person";

fn cut(text: &str, max: usize) -> String {
    if text.len() <= max {
        return text.to_string();
    }
    let mut end = max;
    while !text.is_char_boundary(end) {
        end -= 1;
    }
    format!("{}\n[Ranzip cut the rest; read it in Ranzip]", &text[..end])
}

fn not_ours() -> ToolError {
    failed("That is not of this server: it can be read here, and is continued or answered in Ranzip.")
}

fn message(error: impl std::fmt::Display) -> ToolError {
    failed(error.to_string())
}

impl RunShared {
    /// Whether a conversation is this server's: it started it, so it may continue it and pass on answers to its plans.
    fn owns(&self, conversation: &ConversationId) -> bool {
        self.conversations.lock().contains(conversation)
    }

    /// Whether a client may read a conversation: its own, or any when the person allowed it to read every run.
    fn may_read(&self, conversation: &ConversationId) -> bool {
        self.read_all_runs || self.owns(conversation)
    }

    /// The plan a call names. A plan that is not the client's gets the same refusal as one that does not exist.
    async fn named_plan(&self, args: &Value) -> Result<Plan, ToolError> {
        let refused = || failed("There is no such plan, or it is not of this server.");
        let id: PlanId = args["plan_id"].as_str().and_then(|text| text.parse().ok()).ok_or_else(refused)?;
        let plan = self.app.assistant.platform.plans.plan(&self.tenant, id).await.map_err(message)?;
        plan.filter(|plan| self.may_read(&plan.conversation)).ok_or_else(refused)
    }

    /// The plan a call answers: waiting for an answer, with the very hash it was listed with.
    async fn answered_plan(&self, args: &Value) -> Result<Plan, ToolError> {
        let plan = self.named_plan(args).await?;
        if !self.owns(&plan.conversation) {
            return Err(not_ours());
        }
        if plan.status != PlanStatus::Proposed {
            return Err(failed(format!("That plan is not waiting for an answer: it is {}.", plan.status.as_str())));
        }
        if args["hash"].as_str() != Some(plan.hash.as_str()) {
            return Err(failed("hash is not that of the plan. Read it again with ranzip.plans."));
        }
        Ok(plan)
    }

    async fn written(&self, plan: &Plan) -> Result<String, ToolError> {
        let found = seen(plan, &**self.app.workflows.service.store()).await.map_err(message)?;
        text(plan, &found).map_err(message)
    }

    /// A plan as a client reads it.
    async fn described(&self, plan: &Plan) -> Result<Value, ToolError> {
        let mut out = json!({
            "plan_id": plan.id.to_string(),
            "conversation": plan.conversation.as_str(),
            "status": plan.status.as_str(),
            "hash": plan.hash,
            "title": shorten(&visible(&plan.title), 200),
            "text": cut(&self.written(plan).await?, MAX_PLAN_TEXT),
        });
        if plan.status == PlanStatus::Waiting {
            out["note"] = json!(
                "Steps that ask again wait for the person's own answer, given in Ranzip: stop this server, then use \
                 `ranzip plan step approve` or the desktop app."
            );
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------------------------------------------------

pub(super) struct AssistantTool {
    shared: Arc<RunShared>,
    /// A model for every question, when the server was started with one.
    model: Option<String>,
    spec: ToolSpec,
}

impl AssistantTool {
    pub(super) fn new(shared: Arc<RunShared>, model: Option<String>) -> Self {
        let mut spec = ToolSpec::new(
            "ranzip.assistant",
            "Ask Ranzip's assistant",
            "Ask Ranzip's own assistant about what is in Ranzip, or for something to be set up or changed. It reads and \
             proposes: nothing changes until the person approves a plan. Returns its answer, the conversation (pass it \
             back to go on) and the plans it proposed, as the person would read them.",
            json!({
                "type": "object",
                "properties": {
                    "prompt": {"type": "string", "minLength": 1, "maxLength": 20000},
                    "conversation": {"type": "string", "minLength": 1, "maxLength": 100},
                    "wait_seconds": {"type": "integer", "minimum": 0, "maximum": MAX_WAIT_SECONDS}
                },
                "required": ["prompt"],
                "additionalProperties": false
            }),
        );
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
        spec.timeout_ms = (MAX_WAIT_SECONDS + 30) * 1000;
        spec.max_output_bytes = MAX_OUTPUT;
        Self { shared, model, spec }
    }
}

#[async_trait]
impl Tool for AssistantTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let shared = &self.shared;
        let wait = args["wait_seconds"].as_u64().unwrap_or(60).min(MAX_WAIT_SECONDS);
        let conversation = match args["conversation"].as_str() {
            None => None,
            Some(given) => {
                let id = ConversationId::new(given).map_err(message)?;
                if !shared.owns(&id) {
                    return Err(not_ours());
                }
                Some(id)
            }
        };
        let ask = Ask {
            prompt: args["prompt"].as_str().unwrap_or_default().to_string(),
            conversation,
            model: self.model.clone(),
            screen: None,
            attachments: Vec::new(),
            idempotency_key: None,
            // A client is not the person.
            from_person: false,
            client: Some("mcp".into()),
        };
        // On a task of its own: a client that gives up here must not leave a run half made. The guard is made where the run
        // is, so that a run never exists without one, and it reaches this call, or is dropped, with the task's result.
        let asking = {
            let shared = shared.clone();
            tokio::spawn(async move {
                let run = shared.app.assistant.ask(ask).await?;
                shared.started.lock().insert(run.id);
                if let Some(conversation) = &run.conversation {
                    shared.conversations.lock().insert(conversation.clone());
                }
                Ok::<_, ranzip_core::Error>((shared.stopped_if_given_up(run.id), run))
            })
        };
        let (guard, run) = asking.await.map_err(message)?.map_err(message)?;
        let mut out = shared.wait_for(ctx, guard, wait).await?;
        if let Some(answer) = out["result"].as_str() {
            out["result"] = json!(cut(answer, MAX_ANSWER));
        }
        if let Some(conversation) = run.conversation {
            out["conversation"] = json!(conversation.as_str());
            let filter = PlanFilter { conversation: Some(conversation), ..PlanFilter::default() };
            let mut proposed =
                shared.app.assistant.platform.plans.plans(&shared.tenant, &filter).await.map_err(message)?;
            proposed.retain(|plan| plan.proposed_by == run.id);
            proposed.truncate(MAX_PROPOSED);
            let mut rows = Vec::with_capacity(proposed.len());
            for plan in proposed.iter().rev() {
                rows.push(shared.described(plan).await?);
            }
            out["plans"] = Value::Array(rows);
        }
        Ok(out)
    }
}

// ---------------------------------------------------------------------------------------------------------------------

pub(super) struct PlansTool {
    shared: Arc<RunShared>,
    spec: ToolSpec,
}

impl PlansTool {
    pub(super) fn new(shared: Arc<RunShared>) -> Self {
        let mut spec = ToolSpec::new(
            "ranzip.plans",
            "Read the assistant's plans",
            "The plans of the conversations this server started (or, if the person allowed it, every plan), newest first. \
             With plan_id: one plan whole, as the person would read it, with its hash.",
            json!({
                "type": "object",
                "properties": {"plan_id": {"type": "string", "minLength": 1, "maxLength": 100}},
                "additionalProperties": false
            }),
        );
        spec.annotations = ToolAnnotations::safe_read();
        spec.max_output_bytes = MAX_OUTPUT;
        Self { shared, spec }
    }
}

#[async_trait]
impl Tool for PlansTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let shared = &self.shared;
        if !args["plan_id"].is_null() {
            let plan = shared.named_plan(&args).await?;
            return shared.described(&plan).await;
        }
        let filter = PlanFilter { limit: usize::MAX, ..PlanFilter::default() };
        let plans = shared.app.assistant.platform.plans.plans(&shared.tenant, &filter).await.map_err(message)?;
        let rows: Vec<Value> = plans
            .iter()
            .filter(|plan| shared.may_read(&plan.conversation))
            .take(MAX_PLANS)
            .map(|plan| {
                json!({
                    "plan_id": plan.id.to_string(),
                    "conversation": plan.conversation.as_str(),
                    "status": plan.status.as_str(),
                    "title": shorten(&visible(&plan.title), 200),
                    "steps": plan.steps.len(),
                })
            })
            .collect();
        Ok(json!({ "plans": rows }))
    }
}

// ---------------------------------------------------------------------------------------------------------------------

/// What the person is asked before a plan is answered in their name.
pub(super) struct PlanQuestion(pub(super) Arc<RunShared>);

#[async_trait]
impl Confirmation for PlanQuestion {
    async fn question(&self, args: &Value) -> Result<String, String> {
        let shared = &self.0;
        let reason = |e: ToolError| match e {
            ToolError::Failed(message) | ToolError::Retryable(message) => message,
        };
        let plan = shared.answered_plan(args).await.map_err(reason)?;
        let approve = args["approve"].as_bool().unwrap_or(false);
        let found = seen(&plan, &**shared.app.workflows.service.store()).await.map_err(|e| e.to_string())?;
        let mut written = text(&plan, &found).map_err(|e| e.to_string())?;
        if approve {
            if written.chars().count() > MAX_SHOWN {
                return Err(
                    "This plan is too long to show here whole, so it is approved in Ranzip. Nothing was done.".into()
                );
            }
            // The steps are counted and named before the plan, where nothing written in it can push them out of sight.
            let mut asked = summary(&plan, &found).map_err(|e| e.to_string())?;
            for other in replaced_by_approving(&shared.app, &plan).await.map_err(|e| e.to_string())? {
                asked.push_str(&replacement(&other));
            }
            if plan.steps.iter().any(|step| !step.sensitivity.is_empty()) {
                asked.push_str(
                    "Steps marked \"asks again\" are not covered by this yes: each is approved only in Ranzip.\n",
                );
            }
            written = format!("{asked}\n{written}");
        } else if written.chars().count() > MAX_SHOWN {
            // Saying no changes nothing, so a plan too long for the question is refused on its beginning.
            written = written.chars().take(MAX_SHOWN).chain("\n[the rest is in Ranzip]".chars()).collect();
        }
        let verb = if approve { "APPROVE" } else { "REFUSE" };
        Ok(format!("Ranzip: {verb} this plan?\n\n{written}"))
    }
}

pub(super) struct AnswerPlanTool {
    shared: Arc<RunShared>,
    spec: ToolSpec,
}

impl AnswerPlanTool {
    pub(super) fn new(shared: Arc<RunShared>) -> Self {
        let mut spec = ToolSpec::new(
            "ranzip.answer_plan",
            "Answer a plan",
            "Approve or refuse a plan of this server's conversations. The person is asked to confirm every answer, an \
             approval with the whole plan in front of them (a very long one is refused here on its beginning, or approved \
             in Ranzip); without their yes nothing happens. Approving applies what the plan lists, except the steps that \
             ask again: those are answered in Ranzip.",
            json!({
                "type": "object",
                "properties": {
                    "plan_id": {"type": "string", "minLength": 1, "maxLength": 100},
                    "hash": {"type": "string", "minLength": 1, "maxLength": 200},
                    "approve": {"type": "boolean"}
                },
                "required": ["plan_id", "hash", "approve"],
                "additionalProperties": false
            }),
        );
        spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: true };
        spec.timeout_ms = (MAX_WAIT_SECONDS + 30) * 1000;
        spec.max_output_bytes = MAX_OUTPUT;
        Self { shared, spec }
    }
}

#[async_trait]
impl Tool for AnswerPlanTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let shared = &self.shared;
        let plan = shared.answered_plan(&args).await?;
        let approve = args["approve"].as_bool().unwrap_or(false);
        let executor = shared.app.assistant.executor.clone();
        if approve && let Err(error) = shared.app.hub.manager.start_all().await {
            eprintln!("ranzip: some MCP servers did not start: {error}");
        }
        let decision = Decision { approve, hash: plan.hash.clone(), by: ANSWERER.into(), automatic: false };
        // The answer and what follows it run on a task of their own: a client that stops waiting must not leave a plan
        // approved and never taken up, nor cut a step in half.
        let answering = tokio::spawn(async move {
            let decided = executor.decide(plan.id, &decision).await?;
            if decision.approve { executor.apply(decided.id).await } else { Ok(decided) }
        });
        let answered = tokio::select! {
            _ = ctx.cancel.cancelled() => {
                return Err(failed("You stopped waiting; what was answered goes on. Read it with ranzip.plans."));
            }
            _ = tokio::time::sleep(Duration::from_secs(MAX_WAIT_SECONDS)) => {
                return Err(failed("The plan is still being applied. Read it with ranzip.plans."));
            }
            done = answering => done.map_err(message)?.map_err(message)?,
        };
        shared.described(&answered).await
    }
}
