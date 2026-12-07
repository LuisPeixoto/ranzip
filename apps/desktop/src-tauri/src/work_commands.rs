//! Work the agents do in rounds (ADR-0092): the screens' commands. They hold no rules. What a round may do, what the envelope covers
//! and what only a person decides are in `ranzip-work` and `ranzip-core`; these pass a person's click to them.
//!
//! Every answer given here is a person's: the window is theirs, and no tool or model can call a command. Starting work is not here:
//! it is a step of a plan, approved with its envelope in front of the person (ADR-0090).

use ranzip_core::{ConversationId, Envelope, Work, WorkEvent, WorkFilter, WorkId, WorkStatus};
use serde::Serialize;
use tauri::State;

use crate::state::AppState;
use crate::ui_error::{IntoUi, UiError};

/// Who an answer is recorded as.
const PERSON: &str = "desktop";
/// The most work one list carries.
const MOST: u32 = 200;

fn text(error: impl IntoUi) -> UiError {
    error.into_ui()
}

fn id_of(text_: &str) -> Result<WorkId, UiError> {
    text_.parse().map_err(|_| UiError::message("That is not the id of a piece of work."))
}

/// A piece of work as the list reads it.
#[derive(Serialize)]
pub struct WorkRow {
    id: String,
    title: String,
    kind: ranzip_core::WorkKind,
    status: WorkStatus,
    note: Option<String>,
    conversation: Option<String>,
    rounds: u32,
    max_rounds: u32,
    cost_micros: u64,
    max_cost_micros: u64,
    active_ms: u64,
    max_active_minutes: u32,
    open_questions: u32,
    agents: Vec<String>,
    updated_at: i64,
    handed_over: bool,
    files_changed: u32,
}

fn row(work: &Work) -> WorkRow {
    let (cost_micros, active_ms, rounds) = work.spent();
    WorkRow {
        id: work.id.to_string(),
        title: work.title.clone(),
        kind: work.kind,
        status: work.status,
        note: work.note.clone(),
        conversation: work.conversation.as_ref().map(ToString::to_string),
        rounds,
        max_rounds: work.envelope.max_rounds,
        cost_micros,
        max_cost_micros: work.envelope.max_cost_micros,
        active_ms,
        max_active_minutes: work.envelope.max_active_minutes,
        open_questions: work.open_decisions().len() as u32,
        agents: work.envelope.agents.clone(),
        updated_at: work.updated_at.0,
        handed_over: work.deliverable.is_some(),
        files_changed: work.deliverable.as_ref().map_or(0, |d| d.files_changed),
    }
}

/// The work, newest first. Work that waits for the person comes first among what is open.
#[tauri::command]
pub async fn works(
    state: State<'_, AppState>,
    open: bool,
    conversation: Option<String>,
) -> Result<Vec<WorkRow>, UiError> {
    use WorkStatus::*;
    let services = state.services()?;
    let filter = WorkFilter {
        status: open.then(|| vec![Planned, Running, WaitingYou, Paused]),
        conversation: conversation.map(ConversationId::new).transpose().map_err(text)?,
        limit: Some(MOST),
    };
    let mut works = services.work.list(&filter).await.map_err(text)?;
    if open {
        works.sort_by_key(|w| (w.status != WaitingYou, std::cmp::Reverse(w.updated_at)));
    }
    Ok(works.iter().map(row).collect())
}

/// One piece of work, whole, with what is left of its envelope.
#[derive(Serialize)]
pub struct WorkView {
    work: Work,
    left_cost_micros: u64,
    left_active_ms: u64,
    left_rounds: u32,
    /// The folder of the copy, to show and to copy, when it still exists.
    copy: Option<String>,
}

#[tauri::command]
pub async fn work_get(state: State<'_, AppState>, id: String) -> Result<WorkView, UiError> {
    let services = state.services()?;
    let work = services.work.get(id_of(&id)?).await.map_err(text)?;
    let left = work.remaining();
    Ok(WorkView {
        copy: work.workspace.as_ref().map(|w| w.copy.clone()),
        left_cost_micros: left.cost_micros,
        left_active_ms: left.active_ms,
        left_rounds: left.rounds,
        work,
    })
}

/// The journal of a piece of work, oldest first, after `after`.
#[tauri::command]
pub async fn work_events(state: State<'_, AppState>, id: String, after: u64) -> Result<Vec<WorkEvent>, UiError> {
    state.services()?.work.events(id_of(&id)?, after, 200).await.map_err(text)
}

async fn control(
    state: &State<'_, AppState>,
    id: &str,
    act: impl AsyncFnOnce(&ranzip_work::WorkService, WorkId) -> ranzip_core::Result<Work>,
) -> Result<WorkRow, UiError> {
    let services = state.services()?;
    let work = act(&services.work, id_of(id)?).await.map_err(text)?;
    Ok(row(&work))
}

/// Stop the round that is going and keep the work for later.
#[tauri::command]
pub async fn work_pause(state: State<'_, AppState>, id: String) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.pause(id).await).await
}

/// End a piece of work. Its copy is kept.
#[tauri::command]
pub async fn work_stop(state: State<'_, AppState>, id: String) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.stop(id).await).await
}

/// Go on from where it stopped, inside the envelope it has.
#[tauri::command]
pub async fn work_continue(state: State<'_, AppState>, id: String) -> Result<WorkRow, UiError> {
    let services = state.services()?;
    if let Err(error) = services.hub.manager.start_all().await {
        tracing::warn!("some MCP servers did not start: {error}");
    }
    control(&state, &id, async |work, id| work.resume(id).await).await
}

/// A person's answer to a question the work asked, bound to the question's fingerprint.
#[tauri::command]
pub async fn work_answer(
    state: State<'_, AppState>,
    id: String,
    question: u32,
    hash: String,
    answer: String,
) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.answer(id, question, &hash, &answer, PERSON, false).await).await
}

/// A person widens the envelope. It counts from the next round.
#[tauri::command]
pub async fn work_extend(state: State<'_, AppState>, id: String, envelope: Envelope) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.extend(id, envelope, PERSON).await).await
}

/// Delete the copy of the repository and what a build made there. The record stays.
#[tauri::command]
pub async fn work_discard(state: State<'_, AppState>, id: String) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.discard(id).await).await
}

/// What the work changed, file by file.
#[derive(Serialize)]
pub struct Changes {
    files: Vec<ChangedFile>,
    total_files: usize,
    added: u64,
    removed: u64,
    truncated: bool,
}

#[derive(Serialize)]
pub struct ChangedFile {
    path: String,
    added: Option<u64>,
    removed: Option<u64>,
}

#[tauri::command]
pub async fn work_changes(state: State<'_, AppState>, id: String) -> Result<Changes, UiError> {
    let summary = state.services()?.work.changes(id_of(&id)?).await.map_err(text)?;
    Ok(Changes {
        files: summary
            .files
            .into_iter()
            .map(|f| ChangedFile { path: f.path, added: f.added, removed: f.removed })
            .collect(),
        total_files: summary.total_files,
        added: summary.added,
        removed: summary.removed,
        truncated: summary.truncated,
    })
}

/// The patch of one file, or of all of it, and whether it was cut.
#[derive(Serialize)]
pub struct Patch {
    text: String,
    truncated: bool,
}

#[tauri::command]
pub async fn work_patch(state: State<'_, AppState>, id: String, file: Option<String>) -> Result<Patch, UiError> {
    let (text_, truncated) = state.services()?.work.patch(id_of(&id)?, file.as_deref()).await.map_err(text)?;
    Ok(Patch { text: text_, truncated })
}

/// Add the work's branch to the person's repository, as a new branch: what was handed over and looked at, nothing merged or pushed.
#[tauri::command]
pub async fn work_deliver(state: State<'_, AppState>, id: String) -> Result<String, UiError> {
    state.services()?.work.deliver_branch(id_of(&id)?).await.map_err(text)
}
