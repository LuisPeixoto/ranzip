//! The assistant: the screens' commands (ADR-0090). They hold no rules. What a plan may do, which steps ask again and what
//! a yes is bound to are decided in `ranzip-assistant`; these only pass a person's click to it.
//!
//! Every answer given here is a person's: the window is theirs, and no tool or model can call a command. An approval carries the
//! fingerprint of the plan the person was shown, and a plan that changed since is refused.

use ranzip_assistant::assistant::{Ask, ConversationSummary, Screen};
use ranzip_assistant::view::behind;
use ranzip_core::plan::{Decision, Plan, PlanFilter};
use ranzip_core::{ConversationId, EraseReport, Execution, ExecutionEngine, ListFilter, PlanId};
use ranzip_store::EraseOptions;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::agent_commands::ThreadRun;
use crate::state::{AppState, Services};
use crate::ui_error::{IntoUi, UiError};

/// Who an answer is recorded as.
const PERSON: &str = "desktop";
/// What a key given by the window starts with, so that it can only match one given by the window.
const KEY_PREFIX: &str = "window:";
/// The most plans one list names.
const MAX_PLANS: usize = 100;

fn text(error: impl IntoUi) -> UiError {
    error.into_ui()
}

/// Where the person is when they ask.
#[derive(Deserialize)]
pub struct ScreenContext {
    name: String,
    subject: Option<String>,
}

/// What the person asks, and with what.
#[derive(Deserialize)]
pub struct AskAssistant {
    prompt: String,
    /// The conversation it goes on with; a new one when it is empty.
    conversation: Option<String>,
    /// A model for this question instead of the one chosen in the settings.
    model: Option<String>,
    screen: Option<ScreenContext>,
    /// Paths of files to attach.
    #[serde(default)]
    attachments: Vec<String>,
    /// Asking twice with the same key gives back the same run.
    idempotency_key: Option<String>,
}

/// Ask the assistant. Returns the run that answers; the window follows it like any other run.
#[tauri::command]
pub async fn assistant_ask(state: State<'_, AppState>, request: AskAssistant) -> Result<Execution, UiError> {
    let services = state.services()?;
    let conversation = request
        .conversation
        .as_deref()
        .map(str::trim)
        .filter(|c| !c.is_empty())
        .map(ConversationId::new)
        .transpose()
        .map_err(text)?;
    let attachments = crate::attachment_commands::read(services, &request.attachments).await?;
    let ask = Ask {
        prompt: request.prompt,
        conversation,
        model: request.model.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()),
        screen: request.screen.map(|s| Screen { name: s.name, subject: s.subject }),
        attachments,
        // Keys of runs made by other parts of Ranzip are `plan:…`, and a key that matched one would hand back that run.
        idempotency_key: request.idempotency_key.map(|key| format!("{KEY_PREFIX}{key}")),
        // The window is the person's.
        from_person: true,
        client: None,
    };
    services.assistant.ask(ask).await.map_err(text)
}

/// Whether the assistant can answer: the model it would use, or the sentence that says why not. A screen shows that before the
/// person types, instead of letting them find out by sending.
#[derive(Serialize)]
pub struct Readiness {
    model: Option<String>,
    problem: Option<String>,
}

#[tauri::command]
pub fn assistant_ready(state: State<'_, AppState>) -> Result<Readiness, UiError> {
    let services = state.services()?;
    Ok(match services.assistant.ready() {
        Ok(model) => Readiness { model: Some(model), problem: None },
        Err(error) => Readiness { model: None, problem: Some(error.to_string()) },
    })
}

/// The conversations with the assistant, newest first, grouped by the store over every run.
#[tauri::command]
pub async fn assistant_conversations(state: State<'_, AppState>) -> Result<Vec<ConversationSummary>, UiError> {
    let services = state.services()?;
    ranzip_assistant::conversations::list(&services.assistant.platform, &services.retention).await.map_err(text)
}

/// Name a conversation with the assistant, or with an empty name go back to its first question.
#[tauri::command]
pub async fn assistant_conversation_rename(
    state: State<'_, AppState>,
    conversation: String,
    title: String,
) -> Result<(), UiError> {
    let services = state.services()?;
    ranzip_assistant::conversations::rename(&services.assistant.platform, &conversation, &title).await.map_err(text)
}

/// Delete a conversation with the assistant: its runs, and its plans with them (ADR-0086). It is refused while one of its plans is
/// being applied. With `stop`, a run that is still going is cancelled first; without it, it is kept and the report says why.
#[tauri::command]
pub async fn assistant_conversation_delete(
    state: State<'_, AppState>,
    conversation: String,
    stop: bool,
) -> Result<EraseReport, UiError> {
    let services = state.services()?;
    let ids =
        ranzip_assistant::conversations::deletable(&services.assistant.platform, &conversation).await.map_err(text)?;
    crate::commands::erase(services, ids, stop, EraseOptions::default()).await
}

/// The runs of one conversation, oldest first, with what the screen draws from each.
#[tauri::command]
pub async fn assistant_thread(state: State<'_, AppState>, conversation: String) -> Result<Vec<ThreadRun>, UiError> {
    let services = state.services()?;
    let conversation = assistant_conversation(&conversation)?;
    let filter = ListFilter { conversation: Some(conversation), limit: 100, ..ListFilter::default() };
    let mut runs = services.engine.list(&services.tenant, &filter).await.map_err(text)?;
    // A conversation of an agent that was given a name like these is not read here: its runs are not the assistant's.
    runs.retain(ranzip_assistant::assistant::is_its_run);
    runs.reverse();
    let mut out = Vec::new();
    for run in runs {
        let detail = services.engine.detail(&services.tenant, run.id).await.map_err(text)?;
        out.push(ThreadRun::new(detail.execution, detail.tool_calls, detail.approvals));
    }
    Ok(out)
}

/// A conversation id that is the assistant's: the other conversations belong to agents and are read there.
fn assistant_conversation(text_of: &str) -> Result<ConversationId, UiError> {
    let given = ConversationId::new(text_of.trim()).map_err(text)?;
    if !given.as_str().starts_with(ranzip_assistant::assistant::CONVERSATION) {
        return Err(UiError::message(format!("{given} is not a conversation of the assistant.")));
    }
    Ok(given)
}

/// The plans, newest first: of one conversation, or of all; only the ones not over when `open`.
#[tauri::command]
pub async fn plans(state: State<'_, AppState>, conversation: Option<String>, open: bool) -> Result<Vec<Plan>, UiError> {
    let services = state.services()?;
    let conversation = conversation.as_deref().map(assistant_conversation).transpose()?;
    let filter = PlanFilter { conversation, open, limit: MAX_PLANS };
    services.assistant.platform.plans.plans(&services.tenant, &filter).await.map_err(text)
}

/// A plan with what stands behind each step: the whole definition a template brings, or the stored workflow a step
/// publishes, turns on or runs. The card shows both, so that nobody says yes to a name.
#[derive(Serialize)]
pub struct PlanView {
    plan: Plan,
    /// For each step, in order: what stands behind it, and what to call it (`brings` or `definition`), or nothing.
    behind: Vec<Option<Behind>>,
}

#[derive(Serialize)]
pub struct Behind {
    label: &'static str,
    value: Value,
}

async fn view(services: &Services, plan: Plan) -> Result<PlanView, UiError> {
    let flows = services.workflows.service.store();
    let mut found = Vec::with_capacity(plan.steps.len());
    for index in 0..plan.steps.len() {
        let seen = behind(&plan, index, &**flows).await.map_err(text)?;
        // What a step that is over named may have changed since: only a template still says what it brought.
        let over = plan.steps[index].status.is_over();
        found.push(seen.filter(|(label, _)| !over || *label == "brings").map(|(label, value)| Behind { label, value }));
    }
    Ok(PlanView { plan, behind: found })
}

fn plan_id(id: &str) -> Result<PlanId, UiError> {
    id.parse().map_err(text)
}

#[tauri::command]
pub async fn plan_get(state: State<'_, AppState>, id: String) -> Result<PlanView, UiError> {
    let services = state.services()?;
    let plan = services.assistant.executor.plan(plan_id(&id)?).await.map_err(text)?;
    view(services, plan).await
}

/// The answer of a person to what they were shown: bound to its fingerprint, never automatic.
fn answer(approve: bool, hash: String) -> Decision {
    Decision { approve, hash, by: PERSON.into(), automatic: false }
}

/// Approve or refuse a plan, with the fingerprint of the one that was shown. A yes is applied in the background: the
/// window learns of each change from `plans-changed` and reads the plan again.
#[tauri::command]
pub async fn plan_decide(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    hash: String,
    approve: bool,
) -> Result<Plan, UiError> {
    let services = state.services()?;
    let (id, executor) = (plan_id(&id)?, services.assistant.executor.clone());
    let decided = executor.decide(id, &answer(approve, hash)).await.map_err(text)?;
    let _ = app.emit("plans-changed", ());
    if approve {
        tauri::async_runtime::spawn(async move {
            applied(&executor, id).await;
            let _ = app.emit("plans-changed", ());
        });
    }
    Ok(decided)
}

/// Approve or refuse one step that asked again, with the fingerprint of the step that was shown. The step number is the
/// plan's own, counted from 0.
#[tauri::command]
pub async fn plan_step_decide(
    app: AppHandle,
    state: State<'_, AppState>,
    id: String,
    step: usize,
    hash: String,
    approve: bool,
) -> Result<Plan, UiError> {
    let services = state.services()?;
    let (id, executor) = (plan_id(&id)?, services.assistant.executor.clone());
    let decided = executor.decide_step(id, step, &answer(approve, hash)).await.map_err(text)?;
    let _ = app.emit("plans-changed", ());
    tauri::async_runtime::spawn(async move {
        applied(&executor, id).await;
        let _ = app.emit("plans-changed", ());
    });
    Ok(decided)
}

/// Apply what was answered. The plan itself says how it went; an error here is a plan that could not be taken up now, and it
/// is taken up again when the app starts, so it is written down instead of lost.
async fn applied(executor: &ranzip_assistant::executor::Executor, id: PlanId) {
    if let Err(error) = executor.apply(id).await {
        tracing::warn!(%error, plan = %id, "a plan could not be applied just now");
    }
}

/// Stop a plan: the step being applied ends, and nothing more starts.
#[tauri::command]
pub async fn plan_stop(app: AppHandle, state: State<'_, AppState>, id: String) -> Result<Plan, UiError> {
    let services = state.services()?;
    let stopped = services.assistant.executor.stop(plan_id(&id)?, PERSON).await.map_err(text)?;
    let _ = app.emit("plans-changed", ());
    Ok(stopped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_answer_from_the_window_is_a_persons_and_carries_the_fingerprint_it_was_given() {
        let yes = answer(true, "abc".into());
        assert_eq!((yes.approve, yes.hash.as_str(), yes.by.as_str(), yes.automatic), (true, "abc", "desktop", false));
        assert!(!answer(false, "abc".into()).approve);
    }

    #[test]
    fn a_key_from_the_window_cannot_be_one_another_part_of_ranzip_gave() {
        assert!(format!("{KEY_PREFIX}plan:0:1").starts_with("window:"));
        assert!(!"plan:0:1".starts_with(KEY_PREFIX));
    }

    #[test]
    fn only_a_conversation_of_the_assistant_can_be_asked_for() {
        assert!(assistant_conversation("assistant-0a1b2c").is_ok());
        assert!(assistant_conversation(" assistant-0a1b2c ").is_ok());
        for other in ["chat-0a1b2c", "assistantx", "", "../x"] {
            assert!(assistant_conversation(other).is_err(), "{other}");
        }
    }
}
