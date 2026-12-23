//! Work the agents do in rounds (ADR-0092): the screens' commands. They hold no rules. What a round may do, what the envelope covers
//! and what only a person decides are in `ranzip-work` and `ranzip-core`; these pass a person's click to them.
//!
//! Every answer given here is a person's: the window is theirs, and no tool or model can call a command. Starting work is not here:
//! it is a step of a plan, approved with its envelope in front of the person (ADR-0090). Starting the build of a new system is: the
//! person presses Start on its review, with the hash of what they were shown (ADR-0105).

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
    stage: ranzip_core::WorkStage,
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
        stage: work.stage,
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
    /// What waits in the outbox to be sent, and what may or may not have gone out (ADR-0103).
    outbox_open: u32,
    outbox_in_doubt: u32,
}

#[tauri::command]
pub async fn work_get(state: State<'_, AppState>, id: String) -> Result<WorkView, UiError> {
    let services = state.services()?;
    let work = services.work.get(id_of(&id)?).await.map_err(text)?;
    let left = work.remaining();
    // A failure of the store is shown as one: an empty count would let a person finish a work with items that wait or may have gone out.
    let (outbox_open, outbox_in_doubt) = services.work.outbox_counts(work.id).await.map_err(text)?;
    Ok(WorkView {
        outbox_open,
        outbox_in_doubt,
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

/// What a person reviews before the build of a new system: the documents as the copy holds them now, the hash Start names, the
/// envelope proposed for the build and what the design cost.
#[tauri::command]
pub async fn work_review(state: State<'_, AppState>, id: String) -> Result<ranzip_work::ReviewView, UiError> {
    state.services()?.work.review(id_of(&id)?).await.map_err(text)
}

/// The person presses Start: the only approval of the build, bound to the hash of the review they read.
#[tauri::command]
pub async fn work_start_build(state: State<'_, AppState>, id: String, hash: String) -> Result<WorkRow, UiError> {
    let services = state.services()?;
    if let Err(error) = services.hub.manager.start_all().await {
        tracing::warn!("some MCP servers did not start: {error}");
    }
    control(&state, &id, async |work, id| work.start_build(id, &hash, PERSON, false).await).await
}

/// The person asks for a change to the requirements, screens or plan. The team changes them and the person reviews them again.
#[tauri::command]
pub async fn work_revise(
    state: State<'_, AppState>,
    id: String,
    request: String,
    plan_only: bool,
) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| {
        if plan_only { work.revise_plan(id, &request, PERSON).await } else { work.revise(id, &request, PERSON).await }
    })
    .await
}

/// The person asks for a change to what is being built (ADR-0112). The architects plan it; only the tasks it touches wait.
#[tauri::command]
pub async fn work_replan(state: State<'_, AppState>, id: String, request: String) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.replan(id, &request, PERSON, false).await).await
}

/// The person approves the change they read, under its hash.
#[tauri::command]
pub async fn work_replan_approve(state: State<'_, AppState>, id: String, hash: String) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.approve_replan(id, &hash, PERSON, false).await).await
}

/// The person drops the change: the plan stays as it was.
#[tauri::command]
pub async fn work_replan_drop(state: State<'_, AppState>, id: String) -> Result<WorkRow, UiError> {
    control(&state, &id, async |work, id| work.drop_replan(id, PERSON, false).await).await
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

/// How the criteria and approved screens of a work stand on proof (ADR-0109).
#[tauri::command]
pub async fn work_proofs(state: State<'_, AppState>, id: String) -> Result<ranzip_work::ProofsView, UiError> {
    state.services()?.work.proofs_view(id_of(&id)?).await.map_err(text)
}

/// Run every proof now, on the copy as it stands. Hands nothing over.
#[tauri::command]
pub async fn work_run_proofs(state: State<'_, AppState>, id: String) -> Result<ranzip_work::ProofsView, UiError> {
    state.services()?.work.run_proofs(id_of(&id)?).await.map_err(text)
}

/// The person accepts, by name, a criterion no machine can prove.
#[tauri::command]
pub async fn work_accept_criterion(
    state: State<'_, AppState>,
    id: String,
    criterion: String,
) -> Result<ranzip_work::ProofsView, UiError> {
    let services = state.services()?;
    let work_id = id_of(&id)?;
    services.work.accept_criterion(work_id, &criterion, PERSON).await.map_err(text)?;
    services.work.proofs_view(work_id).await.map_err(text)
}

/// The person lets a file that was held back as test data be handed over, by name. A command of the window only (ADR-0114).
#[tauri::command]
pub async fn work_accept_file(state: State<'_, AppState>, id: String, path: String) -> Result<(), UiError> {
    state.services()?.work.accept_held_file(id_of(&id)?, &path, PERSON).await.map_err(text)
}

/// The person leaves a problem as it is, with the reason. A command of the window only: no tool or MCP server reaches it.
#[tauri::command]
pub async fn work_set_problem_aside(
    state: State<'_, AppState>,
    id: String,
    problem: u32,
    reason: String,
) -> Result<(), UiError> {
    state.services()?.work.set_problem_aside(id_of(&id)?, problem, &reason, PERSON).await.map_err(text)
}

/// A picture a proof kept, as a `data:` address the page may show.
#[tauri::command]
pub async fn work_proof_picture(state: State<'_, AppState>, id: String, hash: String) -> Result<String, UiError> {
    use base64::Engine as _;
    let bytes = state.services()?.work.proof_picture(id_of(&id)?, &hash).map_err(text)?;
    // The kind is read from the bytes, never taken from the caller.
    let kind = ranzip_core::Image::read(bytes.clone()).map_err(text)?.reference("").mime;
    let mime = match kind.as_str() {
        "image/png" => "image/png",
        "image/jpeg" => "image/jpeg",
        "image/webp" => "image/webp",
        "image/gif" => "image/gif",
        _ => return Err(text(ranzip_core::Error::InvalidInput("This is not a picture Ranzip shows.".into()))),
    };
    Ok(format!("data:{mime};base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
}

/// Add the work's branch to the person's repository, as a new branch: what was handed over and looked at, nothing merged or pushed.
#[tauri::command]
pub async fn work_deliver(state: State<'_, AppState>, id: String) -> Result<String, UiError> {
    state.services()?.work.deliver_branch(id_of(&id)?).await.map_err(text)
}

// ---------------------------------------------------------------------------------------------------------------------
// The end of a work (ADR-0103): one confirmation delivers the branch and sends what the agents asked to send.

/// What waits in the outbox of a piece of work.
#[tauri::command]
pub async fn work_outbox(state: State<'_, AppState>, id: String) -> Result<Vec<ranzip_core::OutboxItem>, UiError> {
    state.services()?.work.outbox(id_of(&id)?).await.map_err(text)
}

/// One item a person chose to send, with the hash of the call that was shown: an item that is not that one is not sent.
#[derive(serde::Deserialize)]
pub struct ReleaseChoice {
    item: String,
    call_hash: String,
}

/// What came of one item.
#[derive(Serialize)]
pub struct ReleasedRow {
    item: String,
    state: ranzip_core::OutboxState,
    said: String,
}

/// What the one confirmation did.
#[derive(Serialize)]
pub struct Finished {
    /// The branch that was added to the repository, when it was.
    branch: Option<String>,
    released: Vec<ReleasedRow>,
    /// Why the items were not sent, when the branch was added but sending failed as a whole: what was done is still told.
    error: Option<String>,
}

fn item_id(text_: &str) -> Result<ranzip_core::OutboxId, UiError> {
    text_.parse().map_err(|_| UiError::message("That is not the id of an item in the outbox."))
}

/// The one confirmation at the end of a work: add its branch to the repository (when it has one that was not added yet) and send the
/// items the person chose, each exactly as it was shown. The branch goes first, because a push needs it in the repository. When the
/// branch cannot be added nothing is sent. Only this window calls it.
#[tauri::command]
pub async fn work_finish(
    state: State<'_, AppState>,
    id: String,
    deliver: bool,
    items: Vec<ReleaseChoice>,
) -> Result<Finished, UiError> {
    let services = state.services()?;
    let work_id = id_of(&id)?;
    let work = services.work.get(work_id).await.map_err(text)?;
    // What the window sent is read before anything is done, so a bad id cannot come after the branch was added.
    let chosen = items
        .into_iter()
        .map(|c| Ok(ranzip_work::outbox::Release { item: item_id(&c.item)?, call_hash: c.call_hash }))
        .collect::<Result<Vec<_>, UiError>>()?;
    let pending = work.deliverable.as_ref().is_some_and(|d| d.delivered_at.is_none());
    let branch = if deliver && work.workspace.is_some() && pending {
        Some(services.work.deliver_branch(work_id).await.map_err(text)?)
    } else {
        None
    };
    // From here on the branch is in the repository: a failure to send is reported next to it, never instead of it.
    let (released, error) = if chosen.is_empty() {
        (Vec::new(), None)
    } else {
        match services.work.release(work_id, chosen, PERSON).await {
            Ok(done) => (done, None),
            Err(why) => (Vec::new(), Some(why.to_string())),
        }
    };
    Ok(Finished {
        branch,
        released: released
            .into_iter()
            .map(|r| ReleasedRow { item: r.item.to_string(), state: r.state, said: r.said })
            .collect(),
        error,
    })
}

/// Throw away one item that waits.
#[tauri::command]
pub async fn work_outbox_discard(
    state: State<'_, AppState>,
    id: String,
    item: String,
) -> Result<ranzip_core::OutboxItem, UiError> {
    state.services()?.work.discard_item(id_of(&id)?, item_id(&item)?, PERSON).await.map_err(text)
}

/// Say whether an item that was being sent when the program stopped had gone out.
#[tauri::command]
pub async fn work_outbox_settle(
    state: State<'_, AppState>,
    id: String,
    item: String,
    sent: bool,
) -> Result<ranzip_core::OutboxItem, UiError> {
    state.services()?.work.settle_in_doubt(id_of(&id)?, item_id(&item)?, sent, PERSON).await.map_err(text)
}

/// Take back a delivery: remove the branch that was added to the repository, if it is still what was delivered.
#[tauri::command]
pub async fn work_undo_delivery(state: State<'_, AppState>, id: String) -> Result<String, UiError> {
    state.services()?.work.undo_delivery(id_of(&id)?, PERSON).await.map_err(text)
}
