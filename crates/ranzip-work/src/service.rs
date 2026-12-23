//! The service of the work: it makes a piece of work and its copy of the repository, runs it in rounds, follows each round to its end,
//! decides what comes next inside the envelope, and takes questions, answers, pauses and a wider envelope from a person (ADR-0092).
//!
//! Every change to a piece of work is made on a fresh read and written with its revision, so the app and `ranzip serve` can both have it
//! open, and a tool that records progress while the ticker settles a round never loses either. What a model says about its own work
//! is a claim; what is kept as proof is read from the record of the runs.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use ranzip_agents::ModelResolver;
use ranzip_core::{
    Activity, Clock, ConversationId, Envelope, Error, Evidence, ExecutionEngine, ExecutionId, ExecutionState,
    FailureKind, Limits, MemoryOptions, NewExecution, NewWork, PlanId, RecallMode, Result, RoundOutcome, RoundState,
    TaskRequest, TenantId, Timestamp, ToolCallStatus, ToolError, Work, WorkDeliverable, WorkEvent, WorkEventKind,
    WorkFilter, WorkId, WorkKind, WorkStatus, WorkStore, Workspace,
};
use ranzip_sandbox::ExecConfig;
use ranzip_tools::copy;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::coordinator;
use crate::design::{self as documents, Documents};
use crate::preflight::Preflight;

mod architecture;
pub(crate) mod plan_gate;
mod plan_view;
mod proofs;
mod replan;
mod review;
pub use plan_view::{ChangeView, ContractChange, PlanCost};
pub use proofs::{CriterionState, ProofsView, ScreenState};

/// The most time a single round may work, in milliseconds, whatever the envelope has left.
const ROUND_MS: u64 = 2 * 60 * 60 * 1000;
/// Who Ranzip is when it asks for a change itself, after a check of the documents: kept apart from what a person asked for.
const RANZIP: &str = "ranzip";
/// How long one model call may take, in milliseconds.
const MODEL_MS: u64 = 180_000;
/// Rounds that fail one after the other before a person is asked.
const FAILURES_IN_A_ROW: usize = 3;
/// Rounds that change nothing one after the other before a person is asked.
const IDLE_IN_A_ROW: usize = 2;
/// How many times a write is tried again when somebody else wrote first.
const TRIES: u32 = 6;
/// How long the first retry of a failed round waits, in milliseconds; each one waits twice as long, up to ten minutes.
const BACKOFF_MS: u64 = 30_000;
const MAX_BACKOFF_MS: u64 = 600_000;

/// What the person chose for the coordinator.
#[derive(Clone, Debug)]
pub struct WorkSettings {
    /// The model the coordinator runs on. The default model when there is none.
    pub model: Option<String>,
    /// The most steps of a round.
    pub max_iterations: u32,
}

impl Default for WorkSettings {
    fn default() -> Self {
        Self { model: None, max_iterations: 200 }
    }
}

/// Where lessons of earlier work come from and go to. A lesson is proposed and waits for a person.
#[async_trait::async_trait]
pub trait Lessons: Send + Sync {
    /// The lessons a person approved for work on this repository, with their age, oldest information last.
    async fn approved(&self, repository: Option<&str>) -> Vec<String>;
    /// Propose a lesson. It is kept for a person to review and is not trusted until then.
    async fn propose(&self, work: &Work, round: u32, text: &str, global: bool) -> Result<()>;
}

/// No memory: nothing is offered and nothing is kept.
pub struct NoLessons;

#[async_trait::async_trait]
impl Lessons for NoLessons {
    async fn approved(&self, _: Option<&str>) -> Vec<String> {
        Vec::new()
    }

    async fn propose(&self, _: &Work, _: u32, _: &str, _: bool) -> Result<()> {
        Ok(())
    }
}

/// What it takes to make a piece of work.
#[derive(Clone, Debug)]
pub struct CreateWork {
    /// A short name.
    pub title: String,
    /// What was asked for.
    pub goal: String,
    /// How to tell it was met.
    pub criteria: Vec<String>,
    /// What kind of job.
    pub kind: WorkKind,
    /// The conversation it came from.
    pub conversation: Option<ConversationId>,
    /// The plan whose approval started it.
    pub plan: Option<PlanId>,
    /// What the person approved.
    pub envelope: Envelope,
    /// Who approved it.
    pub approved_by: String,
    /// The repository to make a copy of, when the work is on code.
    pub repository: Option<PathBuf>,
    /// How the agents of the envelope are arranged, when a person gave an arrangement. Without one it is derived from the organisation.
    pub structure: Option<ranzip_core::Structure>,
    /// When the work begins with requirements and screens (ADR-0105): what the interview found. `envelope` is then the envelope proposed
    /// for the build, which waits for the person's Start; the work runs on the design envelope until then.
    pub design: Option<DesignStart>,
}

/// What a work that begins with requirements needs (ADR-0105).
#[derive(Clone, Debug)]
pub struct DesignStart {
    /// What the interview found, confirmed by the person.
    pub brief: ranzip_core::DesignBrief,
    /// The files the person attached during the interview, as text. They are put in `docs/sources/` of the copy.
    pub sources: Vec<ranzip_core::Attachment>,
    /// Make `repository` as a new, empty git repository first (a new project in a folder that does not exist yet, or is empty).
    pub new_repository: bool,
    /// The project whose board shows the tasks of the plan; without one, Start makes a project for the work.
    pub project: Option<ranzip_core::ProjectKey>,
}

/// What a person reviews before they press Start (ADR-0105), read from the copy.
#[derive(Clone, Debug, serde::Serialize)]
pub struct ReviewView {
    /// Where the work stands.
    pub stage: ranzip_core::WorkStage,
    /// The hash Start must name, when the documents are ready for review.
    pub hash: Option<String>,
    /// Whether the documents in the copy are still what was reviewed.
    pub current: bool,
    /// `docs/requirements.md`.
    pub requirements: Option<String>,
    /// `docs/plan.md`.
    pub plan: Option<String>,
    /// The index of the screens: each requirement and its screens.
    pub index: Vec<documents::IndexRow>,
    /// The screens (`.html` files), relative to `docs/screens/`.
    pub screens: Vec<String>,
    /// What the interview found.
    pub brief: Option<ranzip_core::DesignBrief>,
    /// The envelope proposed for the build.
    pub build: Option<Envelope>,
    /// What the design stages spent, and their limit, in millionths.
    pub design_cost_micros: u64,
    /// The limit of the design stages while they run; the build's envelope once started.
    pub design_limit_micros: u64,
    /// The architects of the work (ADR-0111).
    pub architects: Vec<String>,
    /// What the architects decided and closed, as Ranzip read it from the files.
    pub architecture: Option<crate::architecture::Architecture>,
    /// The tasks of the build.
    pub tasks: Vec<ranzip_core::PlanTask>,
    /// What each owner of a task may reach in the build.
    pub access: std::collections::BTreeMap<String, Vec<String>>,
    /// How big the tasks are and what they are expected to cost.
    pub cost: Option<PlanCost>,
    /// A change to the plan asked for after Start, when one waits.
    pub change: Option<ChangeView>,
    /// What changed in the plan since the last change the person asked for.
    pub changed: Option<ranzip_core::PlanDiff>,
    /// The changes the person asked for.
    pub revisions: Vec<ranzip_core::Revision>,
    /// The other files under `docs/` that the review covers (the sources, notes): the build reads them too.
    pub others: Vec<String>,
    /// What is wrong with the documents now, if anything.
    pub problems: Vec<String>,
}

/// What comes after a round.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Next {
    /// The deliverable is in: the work is done.
    Finish,
    /// A person has to decide something, and why.
    Ask(String),
    /// A round failed: the next one waits until this moment.
    Wait(Timestamp),
    /// The next round starts now.
    Begin,
}

/// The milliseconds a retry waits after `failures` rounds failed in a row.
fn backoff_ms(failures: usize) -> u64 {
    let doubled = BACKOFF_MS.saturating_mul(1u64 << failures.saturating_sub(1).min(10));
    doubled.min(MAX_BACKOFF_MS)
}

/// A work sent back while it waited for the review no longer waits for Start: what it says has to say what to do instead. (A round
/// that just ended is still running here, and the next one follows by itself.)
fn say_it_went_back(work: &mut Work, now: Timestamp) -> ranzip_core::Result<()> {
    if work.status == WorkStatus::WaitingYou {
        let said = "The documents no longer pass Ranzip's checks: continue the work, and the team fixes them before your review.";
        work.note = Some(said.into());
        work.updated_at = now;
    }
    Ok(())
}

/// What a check found, cut to the length of a request.
fn clipped(problems: &[String]) -> String {
    let found: String = problems.iter().take(20).cloned().collect::<Vec<_>>().join(" ");
    found.chars().take(ranzip_core::design::MAX_REVISION - 200).collect()
}

/// What to do after the last round that ended. A pure rule: it reads only the record and the time.
pub fn next_step(work: &Work, now: Timestamp) -> Next {
    if !work.open_decisions().is_empty() {
        return Next::Ask("A question is waiting for you.".into());
    }
    if work.stage == ranzip_core::WorkStage::AwaitingApproval {
        return Next::Ask(
            "The requirements, screens and plan are ready for your review: press Start, or ask for a change.".into(),
        );
    }
    // A hand-over closes the work only while no critical or high problem stands: one recorded after it (by the coordinator in the same
    // round, or by a person while it ran) has to be dealt with by another round first.
    if work.deliverable.is_some() && work.problems_in_the_way().is_empty() && work.replan.is_none() {
        return Next::Finish;
    }
    // With a change waiting and nothing left that it does not touch, a round would have nothing to do.
    if work.replan.as_ref().is_some_and(|r| r.proposed.is_some()) {
        let frozen = work.frozen_tasks();
        let left = work
            .activities
            .iter()
            .any(|a| a.status != ranzip_core::ActivityStatus::Done && !frozen.contains(&format!("T{}", a.id)));
        if !left {
            return Next::Ask("A change to the plan waits for your approval.".into());
        }
    }
    if let Some(spent) = work.exhausted() {
        let what = match spent {
            ranzip_core::Spent::Cost => "the money",
            ranzip_core::Spent::Time => "the time",
            ranzip_core::Spent::Rounds => "the rounds",
        };
        return Next::Ask(format!("The envelope has no more of {what}. Widen it to go on, or stop here."));
    }
    let ended: Vec<_> = work.rounds.iter().filter(|r| r.state != RoundState::Running).collect();
    let failures = ended.iter().rev().take_while(|r| r.state == RoundState::Failed).count();
    if failures >= FAILURES_IN_A_ROW {
        let why = ended.last().and_then(|r| r.failure.clone()).unwrap_or_default();
        return Next::Ask(format!("{FAILURES_IN_A_ROW} rounds in a row failed. The last said: {why}"));
    }
    if failures > 0 {
        let at = ended.last().and_then(|r| r.finished_at).unwrap_or(now).plus_millis(backoff_ms(failures));
        if now < at {
            return Next::Wait(at);
        }
    }
    let idle = ended.iter().rev().take_while(|r| r.state == RoundState::Done && !r.progress).count();
    if idle >= IDLE_IN_A_ROW {
        return Next::Ask(format!(
            "{IDLE_IN_A_ROW} rounds in a row changed nothing. Say what is in the way, or stop here."
        ));
    }
    Next::Begin
}

/// Refuses with the list when a critical or high problem is still in the way of a hand-over.
fn standing_problems(work: &Work) -> Result<()> {
    let in_the_way = work.problems_in_the_way();
    if in_the_way.is_empty() {
        return Ok(());
    }
    let list: Vec<String> =
        in_the_way.iter().map(|p| format!("#{} ({}, {})", p.id, p.severity.as_str(), p.status.as_str())).collect();
    Err(Error::InvalidInput(format!(
        "The work cannot be handed over with these problems still standing: {}. Prove each fix with a command that ran after it (work.problem update with retest_call), or leave it as it is on purpose (wont_fix, with the reason; not for what a person reported, which only the person sets aside), then hand the work over.",
        list.join(", ")
    )))
}

fn tool_error(error: ToolError) -> Error {
    match error {
        ToolError::Failed(text) | ToolError::Retryable(text) => Error::InvalidInput(text),
    }
}

/// A word safe in the name of a branch.
fn slug(title: &str) -> String {
    let cleaned: String = title
        .to_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|part| !part.is_empty())
        .collect::<Vec<_>>()
        .join("-");
    let cut: String = cleaned.chars().take(30).collect();
    if cut.is_empty() { "work".into() } else { cut.trim_end_matches('-').to_string() }
}

/// The name of the branch a piece of work is done on.
pub fn branch_name(work: &Work) -> String {
    let id = work.id.to_string().replace('-', "");
    format!("ranzip/work-{}-{}", slug(&work.title), &id[id.len() - 8..])
}

/// The service.
pub struct WorkService {
    store: Arc<dyn WorkStore>,
    engine: Arc<dyn ExecutionEngine>,
    resolver: Arc<dyn ModelResolver>,
    tenant: TenantId,
    clock: Arc<dyn Clock>,
    home: PathBuf,
    exec: ExecConfig,
    settings: Mutex<WorkSettings>,
    lessons: Mutex<Arc<dyn Lessons>>,
    /// Chooses the model of the coordinator when nobody named one (ADR-0098).
    allocator: Mutex<Option<Arc<dyn ranzip_core::ModelAllocator>>>,
    /// Where the structure of a piece of work comes from when a person gave none (ADR-0097).
    organisation: Mutex<Option<Arc<dyn ranzip_core::Organisation>>>,
    /// The agents, to know the limits each builder has when the tasks of a plan are sized (ADR-0111).
    pub(crate) agents: Mutex<Option<Arc<dyn ranzip_core::AgentStore>>>,
    /// The board that mirrors the plans of the builds (ADR-0112).
    board: Mutex<Option<Arc<dyn ranzip_core::WorkBoard>>>,
    /// One mirror at a time: two at once would each make the task the other has not written down yet.
    pub(crate) mirroring: tokio::sync::Mutex<()>,
    /// The works whose board could not be written, tried again on every look.
    pub(crate) stale_boards: Mutex<std::collections::HashSet<WorkId>>,
    /// Whether the boards of the works that are not running were looked at since the program started.
    pub(crate) boards_checked: std::sync::atomic::AtomicBool,
    /// The pieces of work whose approvals the coordinator is deciding now, so that two callers (the tick and a waiting command) never
    /// decide the same approval at once.
    judging: Mutex<std::collections::HashSet<WorkId>>,
    /// How many times the model could not be reached for each approval being judged.
    judge_failures: Mutex<std::collections::HashMap<String, u8>>,
    /// The settings of the program, where the person's ceiling lives (ADR-0103). Read each time, so a change takes effect at once.
    app_settings: Mutex<Option<ranzip_core::SettingsCell>>,
    /// Where the ceiling is kept when a plan's approval saves one.
    settings_store: Mutex<Option<Arc<dyn ranzip_core::SettingsStore>>>,
    /// Where what leaves the computer waits, and what sends it (ADR-0103).
    pub(crate) outbox: Mutex<Option<Arc<dyn ranzip_core::OutboxStore>>>,
    pub(crate) runner: Mutex<Option<Arc<dyn crate::outbox::OutboxRunner>>>,
    /// The tree each reviewer last read with `review.diff`, by work and reviewer: a verdict is about that tree (ADR-0110).
    pub(crate) read_trees: Mutex<std::collections::HashMap<(WorkId, String), String>>,
}

impl WorkService {
    /// A service. `home` is Ranzip's data folder: the copies are made in `home/work`.
    pub fn new(
        store: Arc<dyn WorkStore>,
        engine: Arc<dyn ExecutionEngine>,
        resolver: Arc<dyn ModelResolver>,
        tenant: TenantId,
        clock: Arc<dyn Clock>,
        home: &Path,
    ) -> Self {
        Self {
            store,
            engine,
            resolver,
            tenant,
            clock,
            home: home.to_path_buf(),
            exec: ExecConfig { state_dir: home.join("exec"), data_home: home.to_path_buf() },
            settings: Mutex::new(WorkSettings::default()),
            lessons: Mutex::new(Arc::new(NoLessons)),
            allocator: Mutex::new(None),
            organisation: Mutex::new(None),
            agents: Mutex::new(None),
            board: Mutex::new(None),
            mirroring: tokio::sync::Mutex::new(()),
            stale_boards: Mutex::default(),
            boards_checked: std::sync::atomic::AtomicBool::new(false),
            judging: Mutex::new(std::collections::HashSet::new()),
            judge_failures: Mutex::new(std::collections::HashMap::new()),
            app_settings: Mutex::new(None),
            settings_store: Mutex::new(None),
            outbox: Mutex::new(None),
            runner: Mutex::new(None),
            read_trees: Mutex::new(std::collections::HashMap::new()),
        }
    }

    /// Hold every envelope to the ceiling saved in these settings.
    pub fn set_app_settings(&self, settings: Option<ranzip_core::SettingsCell>) {
        *self.app_settings.lock() = settings;
    }

    /// Where a ceiling is saved when the approval of a plan carries one.
    pub fn set_settings_store(&self, store: Option<Arc<dyn ranzip_core::SettingsStore>>) {
        *self.settings_store.lock() = store;
    }

    /// Save the ceiling that came with a plan, when the person has none yet. A ceiling that is already saved is never replaced here:
    /// only the person changes it, in Settings or at a terminal. Returns whether it was saved.
    pub async fn save_allowance_if_none(&self, allowance: &ranzip_core::Allowance) -> Result<bool> {
        allowance.validate().map_err(Error::InvalidInput)?;
        let (cell, store) = (self.app_settings.lock().clone(), self.settings_store.lock().clone());
        let (Some(cell), Some(store)) = (cell, store) else { return Ok(false) };
        let mut settings = store.settings(&self.tenant).await?;
        if settings.allowance.is_some() || cell.get().allowance.is_some() {
            return Ok(false);
        }
        settings.allowance = Some(allowance.clone());
        store.put_settings(&self.tenant, &settings).await?;
        let mut live = cell.get();
        live.allowance = settings.allowance;
        cell.set(live);
        Ok(true)
    }

    /// The ceiling the person set, when there is one.
    pub fn allowance(&self) -> Option<ranzip_core::Allowance> {
        self.app_settings.lock().as_ref().and_then(|cell| cell.get().allowance)
    }

    /// Refuse an envelope that goes past the ceiling, naming each limit and where to change it. With no ceiling saved nothing is
    /// refused here: the plan that starts the first piece of work proposes one, and approving it saves it.
    ///
    /// When `before` is given (an extension), only what the new envelope adds past the ceiling is refused, so a person who lowered
    /// the ceiling later can still tighten or change the mode of a work that was already over it.
    pub fn hold_to_allowance(&self, envelope: &Envelope, before: Option<&Envelope>) -> Result<()> {
        let Some(allowance) = self.allowance() else { return Ok(()) };
        let excess = match before {
            Some(before) => allowance.admits_added(envelope, before),
            None => allowance.admits(envelope),
        };
        let new: Vec<String> = excess.into_iter().map(|e| e.message).collect();
        if new.is_empty() {
            return Ok(());
        }
        Err(Error::InvalidInput(format!(
            "This goes past the ceiling you set: {} Lower what the work asks for, or raise the ceiling in Settings › Permissions (or with `ranzip allowance set`) first.",
            new.join(" ")
        )))
    }

    /// Let `allocator` choose the model of the coordinator of each round when no model was named for it.
    pub fn set_allocator(&self, allocator: Option<Arc<dyn ranzip_core::ModelAllocator>>) {
        *self.allocator.lock() = allocator;
    }

    /// Where the agents of the builds are kept, for their limits.
    pub fn set_agents(&self, agents: Option<Arc<dyn ranzip_core::AgentStore>>) {
        *self.agents.lock() = agents;
    }

    /// Where the tasks of a plan are shown beside the other work of a project.
    pub fn set_board(&self, board: Option<Arc<dyn ranzip_core::WorkBoard>>) {
        *self.board.lock() = board;
    }

    /// Where the structure of a piece of work comes from when a person gave none.
    pub fn set_organisation(&self, organisation: Option<Arc<dyn ranzip_core::Organisation>>) {
        *self.organisation.lock() = organisation;
    }

    /// Where lessons come from and go to.
    pub fn set_lessons(&self, lessons: Arc<dyn Lessons>) {
        *self.lessons.lock() = lessons;
    }

    /// What the person chose for the coordinator.
    pub fn set_settings(&self, settings: WorkSettings) {
        *self.settings.lock() = settings;
    }

    /// The tenant it works for.
    pub fn tenant(&self) -> &TenantId {
        &self.tenant
    }

    pub(crate) fn now(&self) -> Timestamp {
        self.clock.now()
    }

    /// The folder all copies are made in.
    pub fn copies_dir(&self) -> PathBuf {
        self.home.join("work")
    }

    /// The folder a piece of work happens in: its copy, or a folder of files when it has no repository.
    pub fn workspace_dir(&self, work: &Work) -> PathBuf {
        match &work.workspace {
            Some(space) => PathBuf::from(&space.copy),
            None => self.copies_dir().join(work.id.to_string()).join("files"),
        }
    }

    // ---------------------------------------------------------------------------------------------------------------
    // Reading

    /// One piece of work.
    pub async fn get(&self, id: WorkId) -> Result<Work> {
        self.store
            .work(&self.tenant, id)
            .await?
            .ok_or_else(|| Error::Missing(format!("There is no piece of work {id}.")))
    }

    /// The approvals a person must answer before the round that is going can go on, anywhere in the tree of its run. Empty when the
    /// work is not running or nothing waits. The work stays `Running` while it waits, because the round is still its own: this is what
    /// a program that follows it reads to tell a person, instead of waiting for ever.
    pub async fn pending_approvals(&self, id: WorkId) -> Result<Vec<ranzip_core::TreeApproval>> {
        let work = self.get(id).await?;
        if work.status != WorkStatus::Running {
            return Ok(Vec::new());
        }
        let Some(execution) = work.running_round().and_then(|r| r.execution) else { return Ok(Vec::new()) };
        match self.engine.pending_in_tree(&self.tenant, execution).await {
            Ok(pending) => Ok(pending),
            Err(Error::Missing(_) | Error::NotFound(_)) => Ok(Vec::new()),
            Err(e) => Err(e),
        }
    }

    /// The approvals that wait for a person: all of them in manual mode, and in automatic mode only those the coordinator handed to a
    /// person (it decides the rest itself).
    pub async fn approvals_for_person(&self, id: WorkId) -> Result<Vec<ranzip_core::TreeApproval>> {
        let work = self.get(id).await?;
        let pending = self.pending_approvals(id).await?;
        Ok(match work.envelope.permissions {
            ranzip_core::PermissionMode::Automatic => pending
                .into_iter()
                .filter(|p| {
                    work.judgement(&p.approval.id.to_string())
                        .is_some_and(|j| j.verdict == ranzip_core::Verdict::Person)
                })
                .collect(),
            _ => pending,
        })
    }

    /// In automatic mode, let the coordinator decide every approval of the round's tree it has not decided yet (ADR-0102). Each is a
    /// short run of the coordinator's model with no tools, made once per approval. One caller at a time per work.
    async fn judge_pending(&self, id: WorkId, round_run: &ranzip_core::Execution) {
        if !self.judging.lock().insert(id) {
            return;
        }
        self.judge_all(id, round_run).await;
        self.judging.lock().remove(&id);
    }

    async fn judge_all(&self, id: WorkId, round_run: &ranzip_core::Execution) {
        use ranzip_core::{ApprovalDecision, Verdict};
        let Ok(pending) = self.engine.pending_in_tree(&self.tenant, round_run.id).await else { return };
        for item in pending {
            // Read the work again for each one: a person may have changed the mode, widened the envelope or spent the money meanwhile.
            let Ok(work) = self.get(id).await else { return };
            if work.envelope.permissions != ranzip_core::PermissionMode::Automatic {
                return;
            }
            // A stop, a pause or the end of the round that went on while the model was being asked leaves nothing to decide.
            if work.status != WorkStatus::Running || work.rounds.last().and_then(|r| r.execution) != Some(round_run.id)
            {
                return;
            }
            let approval = item.approval.id.to_string();
            if work.judgement(&approval).is_some() {
                continue;
            }
            let round = work.rounds.last().map_or(0, |r| r.number);
            let this_round = work.judgements.iter().filter(|j| j.round == round).count();
            // Past its cap, out of money or time, or shown a call it cannot see whole: no model call, it goes to a person.
            let unaffordable =
                this_round >= crate::judge::MAX_PER_ROUND || work.exhausted().is_some() || !crate::judge::fits(&item);
            // A model that cannot be reached is not an answer: it is asked again (the next time round), and after a few tries the call
            // goes to a person. It is never refused for it.
            let mut unreachable = false;
            let (answer, cost) = if unaffordable {
                (String::new(), 0)
            } else {
                let attempt = self.judge_failures.lock().get(&approval).copied().unwrap_or(0);
                match self.ask_the_coordinator(&work, round_run, &item, attempt).await {
                    Ok(done) => done,
                    Err(e) => {
                        tracing::warn!(work = %work.id, "the coordinator could not decide an approval: {e}");
                        let tries = {
                            let mut failures = self.judge_failures.lock();
                            let tries = failures.entry(approval.clone()).or_insert(0);
                            *tries += 1;
                            *tries
                        };
                        if tries < crate::judge::MAX_TRIES {
                            continue;
                        }
                        unreachable = true;
                        (String::new(), 0)
                    }
                }
            };
            self.judge_failures.lock().remove(&approval);
            let (mut verdict, mut reason) = if unaffordable {
                (Verdict::Person, "The coordinator did not decide it (too many to judge, nothing left to spend, or too long to read).".to_string())
            } else if unreachable {
                (Verdict::Person, "The coordinator could not be reached to decide it, so a person must.".to_string())
            } else {
                let (verdict, reason) = crate::judge::read(&answer);
                crate::judge::bounded(&item, verdict, reason)
            };
            if verdict != Verdict::Person {
                let decision = ApprovalDecision {
                    approve: verdict == Verdict::Approve,
                    decided_by: "coordinator".into(),
                    note: Some(reason.clone()),
                    call_hash: Some(item.approval.call_hash.clone()),
                    automatic: true,
                    remember: false,
                };
                if let Err(e) = self.engine.decide(&self.tenant, item.execution, item.approval.id, decision).await {
                    let said = e.to_string();
                    if said.contains("already answered") {
                        // A person (or another caller) answered it first: that answer stands and there is nothing to record.
                        continue;
                    }
                    // The engine refuses an automatic answer to a tool only a person may approve: it goes to a person.
                    (verdict, reason) = (Verdict::Person, format!("A person must decide it: {said}"));
                }
            }
            let now = self.now();
            let record = crate::judge::judgement(&item, round, verdict, reason.clone(), now);
            let _ = self
                .update(work.id, |w| {
                    w.record_judgement(record.clone(), cost, now);
                    Ok(())
                })
                .await;
            let who = item.agent.as_deref().unwrap_or("the coordinator");
            self.note(
                work.id,
                WorkEventKind::Problem,
                &format!("The coordinator decided {} for {who}: {} — {reason}", item.approval.tool, verdict.as_str()),
            )
            .await;
        }
    }

    /// Put what the agents above gave to the agents below in the work's journal (ADR-0103): each answer to `access.request` the runtime
    /// recorded as an approval decided by `agent:<name>@<run>` becomes one decision of the work, once. The approvals stay the proof; this
    /// is what the person reads at the end.
    async fn record_superiors(&self, id: WorkId, round_run: &ranzip_core::Execution, round: u32) {
        let all = match self.engine.tree(&self.tenant, round_run.id).await {
            Ok(all) => all,
            Err(why) => {
                tracing::warn!(work = %id, %why, "could not read the runs of the round to record what superiors gave");
                return;
            }
        };
        for member in all {
            let detail = match self.engine.detail(&self.tenant, member.id).await {
                Ok(detail) => detail,
                Err(why) => {
                    tracing::warn!(work = %id, run = %member.id, %why, "could not read a run to record what superiors gave");
                    continue;
                }
            };
            let who = detail.execution.agent.as_ref().map(|a| a.slug.as_str().to_string());
            for approval in detail.approvals.iter().filter(|a| {
                a.tool == ranzip_core::access_request::TOOL
                    && a.decided_by
                        .as_deref()
                        .is_some_and(|by| by.starts_with(ranzip_core::access_request::DECIDER_PREFIX))
            }) {
                let key = approval.id.to_string();
                let work = match self.get(id).await {
                    Ok(work) => work,
                    Err(why) => {
                        tracing::warn!(work = %id, %why, "could not read the work to record what superiors gave");
                        return;
                    }
                };
                if work.judgement(&key).is_some() {
                    continue;
                }
                let by = approval.decided_by.clone().unwrap_or_default();
                let asked = approval.arguments["access"][0].as_str().unwrap_or("an access").to_string();
                let why = approval.note.clone().unwrap_or_else(|| "the request was inside what the work holds".into());
                let reason = format!(
                    "{} gave {asked}: {why}",
                    by.trim_start_matches(ranzip_core::access_request::DECIDER_PREFIX)
                );
                let now = self.now();
                let record = ranzip_core::Judgement {
                    round,
                    approval: key,
                    agent: who.clone(),
                    tool: approval.tool.clone(),
                    verdict: ranzip_core::Verdict::Superior,
                    reason: reason.clone(),
                    at: now,
                };
                // The journal says it only when it was kept; a decision that could not be kept is tried again with the next round.
                if let Err(why) = self
                    .update(id, |w| {
                        w.record_judgement(record.clone(), 0, now);
                        Ok(())
                    })
                    .await
                {
                    tracing::warn!(work = %id, approval = %approval.id, %why, "could not record what a superior gave");
                    continue;
                }
                let name = who.as_deref().unwrap_or("an agent");
                self.note(id, WorkEventKind::Problem, &format!("A superior gave {name} access, by rule: {reason}"))
                    .await;
            }
        }
    }

    /// One short run of the coordinator's model that decides one approval. Returns its answer and what it cost.
    async fn ask_the_coordinator(
        &self,
        work: &Work,
        round_run: &ranzip_core::Execution,
        item: &ranzip_core::TreeApproval,
        attempt: u8,
    ) -> Result<(String, u64)> {
        let mut metadata = std::collections::BTreeMap::new();
        metadata.insert(ranzip_core::delegation::meta::WORK.to_string(), work.id.to_string());
        metadata.insert("work_judge".to_string(), item.approval.id.to_string());
        let new = NewExecution {
            tenant: Some(self.tenant.clone()),
            request: TaskRequest {
                instructions: Some(crate::judge::INSTRUCTIONS.to_string()),
                prompt: crate::judge::prompt(work, item),
                model: round_run.request.model.clone(),
                metadata,
                ..TaskRequest::default()
            },
            limits: Limits {
                max_iterations: 2,
                max_tool_calls: 1,
                max_cost_micros: Some(work.remaining().cost_micros.clamp(1, 500_000)),
                max_active_ms: MODEL_MS,
                model_timeout_ms: MODEL_MS,
                ..Limits::default()
            },
            idempotency_key: Some(format!("work:{}:judge:{}:{attempt}", work.id, item.approval.id)),
            memory: MemoryOptions {
                conversation: false,
                long_term: false,
                knowledge: RecallMode::Off,
                operations: RecallMode::Off,
            },
            ..NewExecution::default()
        };
        let created = self.engine.create(new).await?;
        if created.state == ExecutionState::Created {
            self.engine.start(&self.tenant, created.id).await?;
        }
        let settled = tokio::time::timeout(
            std::time::Duration::from_millis(MODEL_MS + 30_000),
            self.engine.settle(&self.tenant, created.id),
        )
        .await
        .map_err(|_| Error::Internal("The coordinator took too long to decide.".into()))??;
        // A run that failed (a provider down, a limit) has no answer: that is an outage to try again, not a reply to read.
        let Some(result) = settled.result.as_ref() else {
            return Err(Error::Internal("The coordinator did not answer.".into()));
        };
        Ok((result.text.clone(), settled.usage.cost_micros))
    }

    /// Pieces of work, newest first.
    pub async fn list(&self, filter: &WorkFilter) -> Result<Vec<Work>> {
        self.store.works(&self.tenant, filter).await
    }

    /// The journal of a piece of work.
    pub async fn events(&self, id: WorkId, after: u64, limit: u32) -> Result<Vec<WorkEvent>> {
        self.store.events(&self.tenant, id, after, limit).await
    }

    pub(crate) async fn note(&self, id: WorkId, kind: WorkEventKind, text: &str) {
        if let Err(e) = self.store.append_event(WorkEvent::new(id, self.now(), kind, text)).await {
            tracing::warn!(work = %id, "the journal could not be written: {e}");
        }
    }

    /// Change a piece of work on a fresh read and write it with its revision; try again when somebody wrote first. `change` is run
    /// again on the new read, so it must not have effects of its own.
    async fn update<T>(&self, id: WorkId, change: impl Fn(&mut Work) -> Result<T>) -> Result<(Work, T)> {
        for _ in 0..TRIES {
            let mut work = self.get(id).await?;
            let out = change(&mut work)?;
            match self.store.save_work(&mut work).await {
                Ok(()) => return Ok((work, out)),
                Err(Error::Refused(_)) => tokio::task::yield_now().await,
                Err(e) => return Err(e),
            }
        }
        Err(Error::Internal("The piece of work kept changing while it was being written.".into()))
    }

    // ---------------------------------------------------------------------------------------------------------------
    // Making

    /// Make a piece of work the person approved, with its copy of the repository when it has one. Nothing is left behind when it fails.
    pub async fn create(&self, mut request: CreateWork) -> Result<Work> {
        self.hold_to_allowance(&request.envelope, None)?;
        request.kind.fits(&request.envelope).map_err(Error::InvalidInput)?;
        let new_repository = request.design.as_ref().is_some_and(|d| d.new_repository);
        // Everything the work needs is checked once, here, so what is missing is said before it starts and not in the middle of it. A
        // new project has no folder yet, so it is checked before the folder is made: a refusal leaves nothing behind.
        let checked =
            self.preflight(&request.envelope, if new_repository { None } else { request.repository.as_deref() }).await;
        if let Some(refusal) = checked.refusal() {
            return Err(Error::InvalidInput(refusal));
        }
        // A new project is a folder made for it, as the person confirmed. When the work cannot be made after all, what was made for
        // it goes again, so the same plan can be approved once more.
        let mut made: Option<(PathBuf, bool)> = None;
        if new_repository && let Some(repository) = request.repository.clone() {
            let existed = std::fs::symlink_metadata(&repository).is_ok();
            let path = copy::new_repository(&repository, &CancellationToken::new()).await.map_err(tool_error)?;
            made = Some((path.clone(), !existed));
            request.repository = Some(path);
        }
        match Box::pin(self.create_checked(request, checked)).await {
            Ok(work) => Ok(work),
            Err(e) => match made {
                Some((path, created)) => match undo_new_repository(&path, created) {
                    Ok(()) => Err(e),
                    Err(left) => Err(Error::Storage(format!(
                        "{e} The new project at {} could not be removed: {left}",
                        path.display()
                    ))),
                },
                None => Err(e),
            },
        }
    }

    async fn create_checked(&self, request: CreateWork, checked: Preflight) -> Result<Work> {
        let now = self.now();
        // A work that begins with requirements runs on the design envelope Ranzip writes, inside the ceiling; the one the person saw,
        // with the arrangement of its agents, waits for Start.
        let given = request.structure.clone().filter(|s| !s.is_empty()).map(|mut s| {
            s.derived = false;
            s
        });
        let (envelope, build) = match &request.design {
            Some(design) => {
                let build = ranzip_core::BuildProposal::new(&request.envelope)
                    .and_then(|b| b.with_structure(given.clone()))
                    .map_err(Error::InvalidInput)?;
                let architects = ranzip_core::architects_for(&design.brief.cleaned());
                (self.design_envelope(request.envelope.disk_mb, &architects)?, Some(build))
            }
            None => (request.envelope.clone(), None),
        };
        let mut work = Work::new(
            NewWork {
                tenant: self.tenant.clone(),
                title: request.title,
                goal: request.goal,
                criteria: request.criteria,
                kind: request.kind,
                conversation: request.conversation,
                plan: request.plan,
                envelope,
                approved_by: request.approved_by,
            },
            now,
        )?;
        if let (Some(design), Some(build)) = (&request.design, build) {
            work.begin_design(&design.brief, build, now)?;
            work.project.clone_from(&design.project);
        } else {
            // An empty arrangement says nothing, and one a person gave is never labelled as derived from the organisation.
            work.set_structure(given, now)?;
        }
        self.derive_structure(&mut work, now).await;
        let dir = self.copies_dir().join(work.id.to_string());
        if let Some(repository) = &request.repository {
            let copy = Box::pin(copy::make_copy(
                repository,
                &dir.join("tree"),
                &branch_name(&work),
                &CancellationToken::new(),
            ))
            .await
            .map_err(tool_error)?;
            work.set_workspace(
                Workspace {
                    repository: repository.display().to_string(),
                    copy: copy.dir.display().to_string(),
                    branch: copy.branch,
                    base: copy.base,
                    dirty: copy.dirty,
                },
                now,
            )?;
        } else {
            std::fs::create_dir_all(dir.join("files"))
                .map_err(|e| Error::Storage(format!("The folder of the work could not be made: {e}")))?;
        }
        let mut left_out = None;
        if let Some(design) = &request.design {
            match put_sources(&self.workspace_dir(&work), &design.sources) {
                Ok(dropped) => left_out = (dropped > 0).then_some(dropped),
                Err(e) => {
                    let _ = self.remove_files(&work);
                    return Err(e);
                }
            }
        }
        if let Err(e) = self.store.insert_work(&work).await {
            let _ = self.remove_files(&work);
            return Err(e);
        }
        if work.stage.is_design() {
            self.note(
                work.id,
                WorkEventKind::Created,
                &format!(
                    "{} confirmed the summary. The work begins with requirements and screens: no code before the build is approved.",
                    work.approved_by
                ),
            )
            .await;
        } else {
            self.note(work.id, WorkEventKind::Created, &format!("Approved by {}.", work.approved_by)).await;
        }
        for warning in checked.warnings() {
            self.note(work.id, WorkEventKind::Note, &warning.sentence()).await;
        }
        if let Some(dropped) = left_out {
            self.note(
                work.id,
                WorkEventKind::Note,
                &format!(
                    "{dropped} attached file(s) were left out: a work takes at most {} sources.",
                    ranzip_core::MAX_ATTACHMENTS
                ),
            )
            .await;
        }
        if let Some(space) = &work.workspace {
            let dirty = if space.dirty { " Changes not committed in the repository are not in it." } else { "" };
            self.note(work.id, WorkEventKind::CopyMade, &format!("A copy on {}.{dirty}", space.branch)).await;
        }
        Ok(work)
    }

    /// End the application of the work and the browser that looks at it. They live as long as a round and no longer: a round that ends,
    /// a work that is stopped or discarded leaves nothing running.
    async fn stop_application(&self, work: &Work) {
        if let Some(space) = &work.workspace {
            let copy = PathBuf::from(&space.copy);
            let key = std::fs::canonicalize(&copy).unwrap_or(copy);
            ranzip_browser::stop_under(&key).await;
        }
    }

    fn remove_files(&self, work: &Work) -> Result<()> {
        let dir = self.copies_dir().join(work.id.to_string());
        if let Some(space) = &work.workspace {
            let copy_dir = PathBuf::from(&space.copy);
            ranzip_sandbox::trial::forget(&self.exec, &copy_dir);
            let _ = std::fs::remove_dir_all(self.exec.state_for(&copy_dir));
            if copy_dir.exists() {
                copy::remove_copy(&copy_dir, &self.copies_dir().join(work.id.to_string())).map_err(tool_error)?;
            }
        }
        if dir.exists() {
            let _ = std::fs::remove_dir_all(&dir);
        }
        Ok(())
    }

    // ---------------------------------------------------------------------------------------------------------------
    // Rounds

    /// Whether the coordinator has a model it can use. Used before a work starts, so a missing key is found then and not in round one.
    pub(crate) fn model_check(&self) -> Result<String> {
        self.model()
    }

    fn model(&self) -> Result<String> {
        let settings = self.settings.lock().clone();
        let named = settings.model.as_deref().map(str::trim).filter(|m| !m.is_empty());
        let model = named.unwrap_or("default");
        self.resolver
            .candidates(model)
            .map_err(|why| Error::InvalidInput(format!("The coordinator cannot use {model}: {why}")))?;
        Ok(model.to_string())
    }

    /// The model of a round and what says why. A model a person named wins; otherwise the allocator chooses one that suits planning
    /// and deciding (the first round is the hardest), within what the router can use. Without an allocator, the default model.
    async fn round_model(
        &self,
        work: &Work,
        number: u32,
        share_micros: u64,
    ) -> Result<(String, std::collections::BTreeMap<String, String>)> {
        let named = self.settings.lock().model.as_deref().map(str::trim).is_some_and(|m| !m.is_empty());
        let allocator = self.allocator.lock().clone();
        let mut metadata = std::collections::BTreeMap::new();
        if !named && let Some(allocator) = allocator {
            let coordinator =
                ranzip_core::AgentSlug::new("work-coordinator").map_err(|e| Error::Internal(e.to_string()))?;
            let profile = ranzip_core::ActivityProfile {
                kind: ranzip_core::ActivityKind::Plan,
                complexity: if number <= 1 { ranzip_core::Degree::High } else { ranzip_core::Degree::Medium },
                risk: ranzip_core::Degree::Medium,
            };
            let key = format!("work-round:{number}");
            // Only the models the default route of the person would have tried: where a person sent the data, the coordinator, which
            // sees all of it, does not send it somewhere else.
            let allowed: Vec<String> = self
                .resolver
                .candidates("default")
                .unwrap_or_default()
                .into_iter()
                .map(|(provider, model)| provider.map_or(model.clone(), |p| format!("{p}/{model}")))
                .collect();
            if allowed.is_empty() {
                return Ok((self.model_or_the_last(work, named).await?, metadata));
            }
            let asked = ranzip_core::AllocationRequest {
                tenant: &self.tenant,
                agent: &coordinator,
                agent_default: "default",
                allowed: &allowed,
                profile,
                at_least: None,
                // The run is held to what is left of the work's money, so the model must be one whose calls are priced and fit it.
                share_micros: Some(share_micros),
                key: &key,
                activity: None,
                rank: Some(ranzip_core::Rank::Strategic),
                structure_class: None,
                avoid: &[],
            };
            if let Some(choice) = allocator.allocate(&asked).await.filter(|c| c.allocated)
                && self.resolver.candidates(&choice.selector).is_ok_and(|c| !c.is_empty())
            {
                metadata.insert(ranzip_core::delegation::meta::ALLOCATED.to_string(), "1".to_string());
                metadata.insert(ranzip_core::delegation::meta::CLASS.to_string(), choice.class.as_str().to_string());
                metadata.insert(
                    ranzip_core::delegation::meta::REASONS.to_string(),
                    choice.reasons.iter().map(|w| w.code()).collect::<Vec<_>>().join(","),
                );
                return Ok((choice.selector, metadata));
            }
        }
        Ok((self.model_or_the_last(work, named).await?, metadata))
    }

    /// The model a person named, or the default; with neither, the model the last round of this work ran on.
    async fn model_or_the_last(&self, work: &Work, named: bool) -> Result<String> {
        let none = match self.model() {
            Ok(model) => return Ok(model),
            Err(error) => error,
        };
        if named {
            return Err(none);
        }
        for run in work.rounds.iter().rev().filter_map(|r| r.execution) {
            let Ok(last) = self.engine.get(&self.tenant, run).await else { continue };
            if self.resolver.candidates(&last.request.model).is_ok_and(|c| !c.is_empty()) {
                return Ok(last.request.model);
            }
        }
        Err(none)
    }

    /// The run that does a round. The caller creates and starts it.
    pub async fn round_request(&self, work: &Work, number: u32) -> Result<NewExecution> {
        let settings = self.settings.lock().clone();
        let left = work.remaining();
        let source = self.lessons.lock().clone();
        let lessons = source.approved(work.workspace.as_ref().map(|w| w.repository.as_str())).await;
        let mut metadata = std::collections::BTreeMap::new();
        metadata.insert(coordinator::LABEL.to_string(), work.id.to_string());
        metadata.insert("work_round".to_string(), number.to_string());
        if work.stage == ranzip_core::WorkStage::Building && work.task_plan.is_some() {
            metadata.insert(ranzip_core::delegation::meta::OWN_WRITES.to_string(), "docs/".to_string());
        }
        // The structure tells the planner which class each agent of this work works with.
        if let Some(structure) = &work.structure {
            metadata.insert(ranzip_core::delegation::meta::STRUCTURE.to_string(), structure.encode_lines());
        }
        let (model, chosen) = self.round_model(work, number, left.cost_micros).await?;
        metadata.extend(chosen);
        let workspace = self.workspace_dir(work);
        std::fs::create_dir_all(&workspace)
            .map_err(|e| Error::Storage(format!("The folder of the work is missing: {e}")))?;
        let grants = coordinator::grants(work).map_err(Error::InvalidInput)?;
        Ok(NewExecution {
            tenant: Some(self.tenant.clone()),
            request: TaskRequest {
                instructions: Some(coordinator::INSTRUCTIONS.to_string()),
                prompt: coordinator::prompt(work, number, &lessons, &Box::pin(self.builder_limits(work)).await?),
                model,
                metadata,
                ..TaskRequest::default()
            },
            limits: Limits {
                max_iterations: settings.max_iterations.clamp(1, 1000),
                max_tool_calls: settings.max_iterations.saturating_mul(5).clamp(1, 10_000),
                max_cost_micros: Some(left.cost_micros),
                max_active_ms: left.active_ms.min(ROUND_MS),
                model_timeout_ms: MODEL_MS,
                ..Limits::default()
            },
            grants,
            workspace: Some(std::fs::canonicalize(&workspace).unwrap_or(workspace)),
            idempotency_key: Some(format!("work:{}:round:{number}", work.id)),
            memory: MemoryOptions {
                conversation: false,
                long_term: true,
                knowledge: RecallMode::Off,
                operations: RecallMode::Off,
            },
            envelope: Some(coordinator::round_envelope(work)),
            ..NewExecution::default()
        })
    }

    /// Start the first round of a piece of work that was just made.
    pub async fn start_round(&self, id: WorkId) -> Result<Work> {
        self.begin(id, &[WorkStatus::Planned]).await
    }

    /// Start the next round, only from one of these states. It is refused when the envelope is spent, a question is open or a round is
    /// running.
    async fn begin(&self, id: WorkId, from: &[WorkStatus]) -> Result<Work> {
        // A round with no model would be spent doing nothing, so that is looked at before one is opened.
        let before = self.get(id).await?;
        if from.contains(&before.status) && before.running_round().is_none() && before.open_decisions().is_empty() {
            let number = before.rounds.len() as u32 + 1;
            if let Err(why) = self.round_model(&before, number, before.remaining().cost_micros).await {
                return self.hold_for_a_model(id, &why).await;
            }
        }
        let now = self.now();
        let (work, number) = self.update(id, |w| w.begin_round_from(from, now)).await?;
        self.note(id, WorkEventKind::RoundStarted, &format!("Round {number} started.")).await;
        // The board is taken back before anything runs, so nobody moves by hand what the round is about to build.
        Box::pin(self.sync_board(id)).await;
        Box::pin(self.launch(&work, number)).await;
        self.get(id).await
    }

    /// Keep the work where it is, with why no round was started. One that was running waits for a person.
    async fn hold_for_a_model(&self, id: WorkId, why: &Error) -> Result<Work> {
        let why = format!(
            "No round was started, and none was spent. {why} Name a model (`--model` on the command line) or set a default, then continue."
        );
        let now = self.now();
        let note = why.clone();
        let (work, ()) = self
            .update(id, |w| {
                if w.status == WorkStatus::Running {
                    return w.become_(WorkStatus::WaitingYou, Some(note.clone()), now);
                }
                w.note = Some(note.clone());
                w.updated_at = now;
                Ok(())
            })
            .await?;
        self.note(id, WorkEventKind::Note, &why).await;
        Ok(work)
    }

    /// Make and start the run of a round. When that cannot be done the round fails, and a person is told why, so nothing is left
    /// running with nothing running it.
    async fn launch(&self, work: &Work, number: u32) {
        let launched = async {
            let new = Box::pin(self.round_request(work, number)).await?;
            let created = self.engine.create(new).await?;
            if let Err(e) = self.update(work.id, |w| w.attach_execution(number, created.id)).await {
                // The round was ended while its run was being made (a person stopped it): the run must not go on.
                let _ = self.engine.cancel(&self.tenant, created.id, Some("The round was ended.".into())).await;
                return Err(e);
            }
            if created.state == ExecutionState::Created {
                self.engine.start(&self.tenant, created.id).await?;
            }
            Ok::<(), Error>(())
        }
        .await;
        if let Err(e) = launched {
            tracing::warn!(work = %work.id, "a round could not be started: {e}");
            self.fail_round(work.id, number, &format!("The round could not be started: {e}")).await;
        }
    }

    /// End a round as failed and ask a person, when its run cannot be followed any more.
    async fn fail_round(&self, id: WorkId, number: u32, why: &str) {
        let now = self.now();
        let why = why.to_string();
        let ended = self
            .update(id, |w| {
                if w.rounds.iter().any(|r| r.number == number && r.state == RoundState::Running) {
                    w.finish_round(
                        number,
                        RoundOutcome {
                            state: RoundState::Failed,
                            cost_micros: 0,
                            active_ms: 0,
                            summary: None,
                            failure: Some(why.clone()),
                            progress: false,
                        },
                        now,
                    )?;
                    w.report_problem(number, &why, now)?;
                }
                if w.status == WorkStatus::Running {
                    w.become_(WorkStatus::WaitingYou, Some(why.clone()), now)?;
                }
                Ok(())
            })
            .await;
        if let Err(e) = ended {
            tracing::warn!(work = %id, "a failed round could not be recorded: {e}");
        }
        self.note(id, WorkEventKind::Failed, &why).await;
    }

    /// One look at every piece of work that is running: the rounds that ended are settled and the next steps taken. It never fails
    /// loudly.
    pub async fn tick(&self) {
        Box::pin(self.retry_boards()).await;
        let running = match self.store.running(&self.tenant).await {
            Ok(running) => running,
            Err(e) => {
                tracing::warn!("the work that is running could not be read: {e}");
                return;
            }
        };
        for work in running {
            if let Err(e) = self.reconcile(work.id).await {
                tracing::warn!(work = %work.id, "a piece of work could not be followed: {e}");
            }
        }
    }

    /// Follow one piece of work that is running.
    pub async fn reconcile(&self, id: WorkId) -> Result<()> {
        let work = self.get(id).await?;
        if work.status != WorkStatus::Running {
            return Ok(());
        }
        let Some(round) = work.running_round().cloned() else {
            return self.after_round_on_board(id).await;
        };
        let Some(execution) = round.execution else {
            // The round was written before its run was made (the program stopped between the two): make it now.
            self.launch(&work, round.number).await;
            return Ok(());
        };
        let run = match self.engine.get(&self.tenant, execution).await {
            Ok(run) => run,
            Err(Error::Missing(_) | Error::NotFound(_)) => {
                self.fail_round(id, round.number, "The run of this round is gone.").await;
                return Ok(());
            }
            Err(e) => return Err(e),
        };
        if !run.state.is_terminal() {
            if work.envelope.permissions == ranzip_core::PermissionMode::Automatic {
                self.judge_pending(id, &run).await;
            }
            if let Some(over) = self.over_disk(&work) {
                self.end_round(&work, &over).await?;
                let now = self.now();
                let _ = self.update(id, |w| w.become_(WorkStatus::WaitingYou, Some(over.clone()), now)).await;
                self.note(id, WorkEventKind::Failed, &over).await;
            }
            return Ok(());
        }
        let (state, failure) = match run.state {
            ExecutionState::Completed => (RoundState::Done, None),
            ExecutionState::Cancelled => (RoundState::Cancelled, run.cancel_reason.clone()),
            _ => (
                RoundState::Failed,
                Some(run.failure.as_ref().map_or_else(|| "The round failed.".to_string(), |f| f.message.clone())),
            ),
        };
        let limit_only = run.failure.as_ref().is_some_and(|f| f.kind == FailureKind::LimitExceeded);
        self.record_superiors(id, &run, round.number).await;
        self.record_oversized(&work, run.id, round.number).await;
        let progress = self.checkpoint(&work, round.number).await;
        // What the round handed over is kept in its summary: a deliverable belongs to the round that made it, and a round that goes on
        // from here starts from the record, not from a deliverable that is no longer this round's.
        let summary = match (run.result.as_ref().map(|r| r.text.clone()), work.deliverable.as_ref()) {
            (said, Some(handed)) => {
                let mut text = format!("Handed over: {}", handed.summary);
                if let Some(said) = said.filter(|s| !s.trim().is_empty()) {
                    text.push_str(&format!(" {said}"));
                }
                Some(text)
            }
            (said, None) => said,
        };
        let now = self.now();
        let outcome = RoundOutcome {
            state: if limit_only { RoundState::Done } else { state },
            cost_micros: run.usage.cost_micros,
            active_ms: run.active_ms,
            summary: summary.or_else(|| failure.clone().filter(|_| limit_only)),
            failure: failure.filter(|_| !limit_only),
            progress,
        };
        let number = round.number;
        let kept = self
            .update(id, |w| {
                if w.rounds.iter().any(|r| r.number == number && r.state == RoundState::Running) {
                    w.finish_round(number, outcome.clone(), now)?;
                }
                Ok(())
            })
            .await;
        kept?;
        self.note(
            id,
            WorkEventKind::RoundEnded,
            &format!("Round {number} ended ({:?}), {} micro-units spent.", outcome.state, outcome.cost_micros),
        )
        .await;
        self.after_round_on_board(id).await
    }

    /// Decide what comes next, then bring the board in step with where the plan stands.
    async fn after_round_on_board(&self, id: WorkId) -> Result<()> {
        let decided = Box::pin(self.after_round(id)).await;
        Box::pin(self.sync_board(id)).await;
        decided
    }

    /// Commit what a round changed in the copy. Says whether the round changed anything, in the copy or in what the work lists.
    async fn checkpoint(&self, work: &Work, number: u32) -> bool {
        let Some(space) = &work.workspace else { return !work.activities.is_empty() };
        let dir = PathBuf::from(&space.copy);
        let message = format!("Round {number}: {}", work.title);
        match copy::checkpoint(&dir, &space.branch, &message, &CancellationToken::new()).await {
            Ok(Some(tip)) => {
                self.note(
                    work.id,
                    WorkEventKind::Checkpoint,
                    &format!("Committed {}.", tip.chars().take(12).collect::<String>()),
                )
                .await;
                true
            }
            Ok(None) => false,
            Err(e) => {
                let why = match e {
                    ToolError::Failed(text) | ToolError::Retryable(text) => text,
                };
                let now = self.now();
                let said = format!("The copy could not be committed: {why}");
                let _ = self.update(work.id, |w| w.report_problem(number, &said, now)).await;
                false
            }
        }
    }

    /// Decide what comes after a round that ended, and do it.
    async fn after_round(&self, id: WorkId) -> Result<()> {
        let work = self.get(id).await?;
        if work.status != WorkStatus::Running || work.running_round().is_some() {
            return Ok(());
        }
        self.stop_application(&work).await;
        // A round that ended may have touched the files of a change that waits.
        if let Err(e) = Box::pin(self.renew_change(&work)).await {
            tracing::warn!(work = %id, "the change that waits could not be read again: {e}");
            let said = format!("The change that waits could not be read again: {e}");
            self.note(id, WorkEventKind::Failed, &said).await;
        }
        let work = self.get(id).await?;
        let now = self.now();
        if let Some(over) = self.over_disk(&work) {
            let _ = self.update(id, |w| w.become_(WorkStatus::WaitingYou, Some(over.clone()), now)).await;
            self.note(id, WorkEventKind::Failed, &over).await;
            return Ok(());
        }
        let work = if work.stage == ranzip_core::WorkStage::AwaitingApproval {
            match self.settle_review(work).await {
                Ok(work) => work,
                // A work that cannot be settled waits for a person with the reason, instead of being tried again on every pass.
                Err(e) => {
                    let why = format!("The documents could not be checked again after the round: {e}");
                    let _ = self.update(id, |w| w.become_(WorkStatus::WaitingYou, Some(why.clone()), now)).await?;
                    self.note(id, WorkEventKind::Failed, &why).await;
                    return Ok(());
                }
            }
        } else {
            work
        };
        match next_step(&work, now) {
            Next::Finish => self.finish(id).await,
            Next::Ask(why) => {
                // What was read may be older than the record: a Start or a change the person asked for meanwhile wins.
                let (stage, round_count) = (work.stage, work.rounds.len());
                let (_, asked) = self
                    .update(id, |w| {
                        if w.stage != stage || w.status != WorkStatus::Running || w.rounds.len() != round_count {
                            return Ok(false);
                        }
                        w.become_(WorkStatus::WaitingYou, Some(why.clone()), now).map(|()| true)
                    })
                    .await?;
                if asked {
                    self.note(id, WorkEventKind::Note, &why).await;
                }
                Ok(())
            }
            Next::Wait(_) => Ok(()),
            Next::Begin => self.begin(id, &[WorkStatus::Running]).await.map(|_| ()),
        }
    }

    fn over_disk(&self, work: &Work) -> Option<String> {
        let space = work.workspace.as_ref()?;
        let cap = u64::from(work.envelope.disk_mb) * 1024 * 1024;
        let copy_dir = PathBuf::from(&space.copy);
        let used = copy::size_of(&copy_dir, cap).saturating_add(copy::size_of(&self.exec.state_for(&copy_dir), cap));
        (used > cap).then(|| format!("The copy and what a build made are larger than the {} MB the envelope allows. Widen it, or clear what is not needed.", work.envelope.disk_mb))
    }

    /// The work is done: what it changed is taken from the copy, by the platform and not by the coordinator, and a person is told.
    async fn finish(&self, id: WorkId) -> Result<()> {
        let work = self.get(id).await?;
        let mut figures = (None, 0u32, 0u64, 0u64);
        if let Some(space) = &work.workspace {
            let dir = PathBuf::from(&space.copy);
            let cancel = CancellationToken::new();
            // What is handed over is what the copy holds now: the last changes are committed, or the work does not end.
            let read = async {
                copy::checkpoint(&dir, &space.branch, &format!("Done: {}", work.title), &cancel).await?;
                let summary = copy::summary(&dir, &space.base, &space.branch, &cancel).await?;
                let tip = copy::branch_tip(&dir, &space.branch, &cancel).await?;
                Ok::<_, ToolError>((tip, summary))
            }
            .await;
            match read {
                Ok((tip, summary)) => figures = (Some(tip), summary.total_files as u32, summary.added, summary.removed),
                Err(e) => {
                    let (ToolError::Failed(why) | ToolError::Retryable(why)) = e;
                    let now = self.now();
                    let said = format!("The work could not be closed: the copy could not be read ({why}).");
                    let _ = self.update(id, |w| w.become_(WorkStatus::WaitingYou, Some(said.clone()), now)).await;
                    self.note(id, WorkEventKind::Failed, &said).await;
                    return Ok(());
                }
            }
        }
        let now = self.now();
        let (tip, files, added, removed) = figures;
        let (_, done) = self
            .update(id, |w| {
                // A change asked while the copy was being read is planned first: the work does not end over it.
                if w.replan.is_some() {
                    return Ok(false);
                }
                if let Some(d) = w.deliverable.as_mut() {
                    d.tip = tip.clone();
                    d.files_changed = files;
                    d.added = added;
                    d.removed = removed;
                }
                w.become_(WorkStatus::Done, None, now).map(|()| true)
            })
            .await?;
        if done {
            self.note(id, WorkEventKind::Done, "The work is done.").await;
        }
        Ok(())
    }
}

/// Take back a new project that was made for a work that could not be made after all: the folder when it was made for it, only the
/// repository when the folder was there (empty) before. Anything else in it now is left alone and said.
fn undo_new_repository(path: &Path, created: bool) -> std::io::Result<()> {
    let only_git = std::fs::read_dir(path)?.all(|entry| entry.is_ok_and(|e| e.file_name() == ".git"));
    if !only_git {
        return Err(std::io::Error::other("it holds more than the repository that was made"));
    }
    if created { std::fs::remove_dir_all(path) } else { std::fs::remove_dir_all(path.join(".git")) }
}

/// Put the files the person attached in `docs/sources/` of the copy, each under a plain name, as text. Says how many were left out.
fn put_sources(root: &Path, sources: &[ranzip_core::Attachment]) -> Result<usize> {
    if sources.is_empty() {
        return Ok(0);
    }
    // `docs` and `docs/sources` are folders of the copy: a link there would put the files somewhere else.
    for folder in [root.join("docs"), root.join(documents::SOURCES)] {
        if std::fs::symlink_metadata(&folder).is_ok_and(|m| !m.file_type().is_dir()) {
            return Err(Error::InvalidInput(format!(
                "{} is not a plain folder in the repository, so the attached files were not put there.",
                folder.strip_prefix(root).unwrap_or(&folder).display()
            )));
        }
    }
    let dir = root.join(documents::SOURCES);
    std::fs::create_dir_all(&dir).map_err(|e| Error::Storage(format!("docs/sources could not be made: {e}")))?;
    let mut used = std::collections::BTreeSet::new();
    for (n, source) in sources.iter().take(ranzip_core::MAX_ATTACHMENTS).enumerate() {
        if let Some(image) = &source.image {
            // A picture is kept as the original file, so the team can look at it (`image.view`) and the screens can use it.
            let Some(bytes) = &source.image_data else {
                return Err(Error::InvalidInput(format!(
                    "The picture “{}” is no longer kept, so it was not put in docs/sources. Attach it again.",
                    source.name
                )));
            };
            let extension = match image.mime.as_str() {
                "image/jpeg" => "jpg",
                "image/webp" => "webp",
                "image/gif" => "gif",
                _ => "png",
            };
            let name = source_name_as(&source.name, n, &mut used, extension);
            std::fs::write(dir.join(&name), bytes.as_slice())
                .map_err(|e| Error::Storage(format!("{name} could not be written: {e}")))?;
            continue;
        }
        let name = source_name(&source.name, n, &mut used);
        // The name the person gave goes in a comment: it never closes it.
        let mut shown: String = source.name.chars().filter(|c| !c.is_control() && *c != '>').collect();
        while shown.contains("--") {
            shown = shown.replace("--", "-");
        }
        let mut text = format!("<!-- Attached by the person during the interview: {shown} -->\n\n");
        text.push_str(&source.text);
        if source.truncated {
            text.push_str("\n\n<!-- The file was longer: this is its beginning. -->\n");
        }
        std::fs::write(dir.join(&name), text)
            .map_err(|e| Error::Storage(format!("{name} could not be written: {e}")))?;
    }
    Ok(sources.len().saturating_sub(ranzip_core::MAX_ATTACHMENTS))
}

/// A plain file name for an attached file, the same on every system: letters, digits, `-` and `_`, never a name Windows keeps for a
/// device, never one already used.
fn source_name(given: &str, n: usize, used: &mut std::collections::BTreeSet<String>) -> String {
    source_name_as(given, n, used, "md")
}

/// [`source_name`] with the extension the file keeps: `md` for text, the picture's own for a picture.
fn source_name_as(given: &str, n: usize, used: &mut std::collections::BTreeSet<String>, extension: &str) -> String {
    let base = given.rsplit(['/', '\\']).next().unwrap_or_default();
    // The extension goes: the file is kept as text whatever it was.
    let base = base.rsplit_once('.').map_or(base, |(stem, _)| stem);
    let stem: String = base
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '-' || c == '_' { c } else { '-' })
        .take(60)
        .collect();
    let mut stem = stem.trim_matches('-').to_string();
    while stem.contains("--") {
        stem = stem.replace("--", "-");
    }
    let upper = stem.to_ascii_uppercase();
    let reserved = matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ((upper.starts_with("COM") || upper.starts_with("LPT"))
            && upper.len() == 4
            && upper.as_bytes()[3].is_ascii_digit());
    let stem = if stem.is_empty() || reserved { format!("source-{}", n + 1) } else { stem };
    let mut name = format!("{stem}.{extension}");
    let mut k = n + 1;
    while !used.insert(name.clone()) {
        name = format!("{stem}-{k}.{extension}");
        k += 1;
    }
    name
}

/// The stages before the build (ADR-0105): what the coordinator's `work.stage_done` does, and what a person does to review and start.
impl WorkService {
    /// The money the design stages of a new work may spend, from the settings.
    pub fn design_limit(&self) -> u64 {
        self.app_settings
            .lock()
            .as_ref()
            .map_or(ranzip_core::design::DEFAULT_DESIGN_COST_MICROS, |cell| cell.get().design.max_cost_micros)
    }

    /// The envelope of the design stages: the limit of the settings, held to the ceiling a person set, so the requirements and screens
    /// never spend or reach more than any work may.
    fn design_envelope(&self, disk_mb: u32, architects: &[String]) -> Result<Envelope> {
        let mut envelope = ranzip_core::design_envelope(self.design_limit(), disk_mb, architects);
        if let Some(ceiling) = self.allowance() {
            envelope.max_cost_micros = envelope.max_cost_micros.min(ceiling.max_cost_micros);
            envelope.max_active_minutes = envelope.max_active_minutes.min(ceiling.max_active_minutes);
            envelope.max_rounds = envelope.max_rounds.min(ceiling.max_rounds);
            // How many at once, not how many: every architect still takes a turn.
            envelope.max_agents = envelope.max_agents.min(ceiling.max_agents);
            envelope.disk_mb = envelope.disk_mb.min(ceiling.disk_mb);
        }
        self.hold_to_allowance(&envelope, None)?;
        Ok(envelope)
    }

    /// When a work has no arrangement of its agents, the one the organisation gives for the agents of its envelope, if it holds.
    async fn derive_structure(&self, work: &mut Work, now: Timestamp) {
        if work.structure.is_some() {
            return;
        }
        if let Some(derived) = self.organisation_structure(&work.envelope.agents).await {
            // What the organisation says is kept only if it makes a structure that holds; otherwise the work has none.
            if let Err(e) = work.set_structure(Some(derived), now) {
                tracing::debug!(work = %work.id, "the organisation's structure does not hold for this work: {e}");
            }
        }
    }

    /// The arrangement the organisation gives for these agents, when it gives one.
    async fn organisation_structure(&self, agents: &[String]) -> Option<ranzip_core::allocation::Structure> {
        let organisation = self.organisation.lock().clone()?;
        organisation.structure(&self.tenant, agents).await.filter(|s| !s.is_empty())
    }

    /// Whether this envelope could be proposed for a build: inside the ceiling, and one a build can run on. Nothing is changed.
    pub fn check_build(&self, envelope: &Envelope) -> Result<()> {
        self.hold_to_allowance(envelope, None)?;
        // Only a new system has a build to approve, and a new system is software.
        WorkKind::Software.fits(envelope).map_err(Error::InvalidInput)?;
        ranzip_core::BuildProposal::new(envelope).map(|_| ()).map_err(Error::InvalidInput)
    }

    /// The documents of a work's copy, read now, off the threads that serve everything else: up to some tens of MB are read and
    /// hashed.
    async fn documents(&self, work: &Work) -> Result<Documents> {
        let root = self.workspace_dir(work);
        tokio::task::spawn_blocking(move || documents::read_documents(&root))
            .await
            .map_err(|e| Error::Storage(format!("The documents could not be read: {e}")))
    }

    /// The review the documents of the copy make now: their files, and the hash Start must name.
    fn review_now(&self, work: &Work, docs: &Documents) -> Result<ranzip_core::Review> {
        let build =
            work.build.as_ref().ok_or_else(|| Error::InvalidInput("No envelope was proposed for the build.".into()))?;
        let files = docs.reviewed();
        let plan = work.task_plan.as_ref().map(|p| p.hash());
        let hash = ranzip_core::review_hash(&work.id, &files, build, &work.criteria, plan.as_deref());
        Ok(ranzip_core::Review { hash, at: self.now(), files })
    }

    /// The coordinator says a stage is done. Ranzip reads the documents from the copy and checks them for that stage; only when they
    /// hold does the work move on. When the next stage is the person's review, the review is made from the files as they are.
    pub async fn stage_done(&self, id: WorkId) -> Result<ranzip_core::WorkStage> {
        let (work, _) = self.running_round(id).await?;
        if work.architects_are_planning() && !work.stage.is_design() {
            return self.replan_done(work).await;
        }
        if !work.stage.is_design() || work.stage == ranzip_core::WorkStage::AwaitingApproval {
            return Err(Error::InvalidInput(
                "There is no stage to end: the documents are with the person, or the build has started.".into(),
            ));
        }
        // A change asked after this round started has not been looked at: the stage is ended by the round that reads it.
        let started = work.running_round().map(|r| r.started_at);
        if work.revisions.last().is_some_and(|r| started.is_some_and(|at| r.at > at)) {
            return Err(Error::InvalidInput(
                "The person asked for a change after this round started: end your turn, and the next round takes it up.".into(),
            ));
        }
        let next = work.next_stage().ok_or_else(|| Error::InvalidInput("There is no stage to end.".into()))?;
        let review_due = next == ranzip_core::WorkStage::AwaitingApproval;
        // The plan in words is due once the documents are done: when the stage goes on to the architects or to the review.
        let plan_due = next != ranzip_core::WorkStage::Screens;
        let with_screens = work.screens_are_due();
        let docs = self.documents(&work).await?;
        let mut problems = documents::check_documents(&docs, plan_due, with_screens);
        let mut plan = None;
        if problems.is_empty() && work.stage == ranzip_core::WorkStage::Architecture {
            match self.checked_plan(&work, &docs).await? {
                Ok((found, _)) => plan = Some(found),
                Err(found) => problems = found,
            }
        }
        if !problems.is_empty() {
            return Err(Error::InvalidInput(format!(
                "The stage cannot end yet. Fix these, then call work.stage_done again: {}",
                problems.iter().take(40).cloned().collect::<Vec<_>>().join(" ")
            )));
        }
        let now = self.now();
        let review = if review_due {
            let mut reviewed = work.clone();
            if let Some(plan) = &plan {
                reviewed.set_plan(plan.clone(), now)?;
            }
            Some(self.review_now(&reviewed, &docs)?)
        } else {
            None
        };
        let (_, stage) = self
            .update(id, |w| {
                if w.stage != work.stage {
                    return Err(Error::InvalidInput("The stage changed meanwhile: look at the record again.".into()));
                }
                if let Some(plan) = &plan {
                    w.set_plan(plan.clone(), now)?;
                }
                w.advance_stage(review.clone(), now)
            })
            .await?;
        let said = match stage {
            ranzip_core::WorkStage::Screens => "The requirements are written; the screens are next.",
            ranzip_core::WorkStage::Architecture => "The documents are written; the architects are next.",
            _ => "The requirements, screens and plan are ready for the person's review.",
        };
        self.note(id, WorkEventKind::Stage, said).await;
        Ok(stage)
    }

    /// After the round that ended a stage with the review: what the person reviews is what the copy holds once the round is over, not
    /// what it held when the stage ended. When the documents changed and still hold, the review is made again; when they no longer
    /// hold, the work goes back for a round that fixes them, and the reason is on record.
    async fn settle_review(&self, work: Work) -> Result<Work> {
        let docs = self.documents(&work).await?;
        let interface = work.brief.as_ref().is_some_and(|b| b.interface);
        let problems = documents::check_documents(&docs, true, interface);
        let now = self.now();
        if problems.is_empty() {
            let mut work = work;
            if !work.architects.is_empty() {
                match self.checked_plan(&work, &docs).await? {
                    Ok((plan, _)) if work.task_plan.as_ref().is_some_and(|p| p.hash() == plan.hash()) => {}
                    Ok((plan, _)) => (work, ()) = self.update(work.id, |w| w.set_plan(plan.clone(), now)).await?,
                    Err(found) => {
                        let why = format!(
                            "Ranzip checked the architecture again when the round ended and found: {}",
                            clipped(&found)
                        );
                        let (work, ()) = self
                            .update(work.id, |w| {
                                w.send_back_to_architects(&why, now)?;
                                say_it_went_back(w, now)
                            })
                            .await?;
                        self.note(work.id, WorkEventKind::Revision, &why).await;
                        return Ok(work);
                    }
                }
            }
            let review = self.review_now(&work, &docs)?;
            if work.review.as_ref().is_some_and(|r| r.hash == review.hash) {
                return Ok(work);
            }
            let (work, ()) = self.update(work.id, |w| w.set_review(review.clone())).await?;
            self.note(
                work.id,
                WorkEventKind::Stage,
                "The documents changed after the stage ended: the review was made again from what the copy holds now.",
            )
            .await;
            return Ok(work);
        }
        // Ranzip's own request is kept apart from the person's by who made it (`ranzip`), and cut to the length of a request.
        let why = format!("Ranzip checked the documents again when the round ended and found: {}", clipped(&problems));
        let (work, ()) = self
            .update(work.id, |w| {
                w.revise(&why, RANZIP, now)?;
                say_it_went_back(w, now)
            })
            .await?;
        self.note(work.id, WorkEventKind::Revision, &why).await;
        Ok(work)
    }

    /// What the person reviews: the documents as the copy holds them now, the proposal of the build and what the design cost.
    pub async fn review(&self, id: WorkId) -> Result<ReviewView> {
        let mut work = self.get(id).await?;
        if work.brief.is_none() {
            return Err(Error::InvalidInput("This work did not begin with requirements and screens.".into()));
        }
        let waiting = work.stage == ranzip_core::WorkStage::AwaitingApproval;
        // A review that went stale while no round was running (the work was paused, a file changed) is made again here when the
        // documents still hold, so the person reads, and Start names, what the copy holds now. Never while a round runs.
        if waiting && work.running_round().is_none() && work.status != WorkStatus::Running {
            work = self.settle_review(work).await?;
        }
        let docs = self.documents(&work).await?;
        let interface = work.brief.as_ref().is_some_and(|b| b.interface);
        let mut problems = Vec::new();
        let review = match self.review_now(&work, &docs) {
            Ok(review) => Some(review),
            Err(e) => {
                problems.push(e.to_string());
                None
            }
        };
        let current = match (&work.review, &review) {
            (Some(kept), Some(now)) => kept.hash == now.hash,
            _ => false,
        };
        let architecture =
            (!docs.architecture.is_empty()).then(|| crate::architecture::read_architecture(&docs.architecture).0);
        let changed = match (&work.previous_plan, &work.task_plan) {
            (Some(before), Some(now)) => Some(ranzip_core::architecture::diff_plans(before, now)),
            _ => None,
        };
        if waiting {
            problems.extend(documents::check_documents(&docs, true, interface));
            if problems.is_empty()
                && !work.architects.is_empty()
                && let Err(found) = self.checked_plan(&work, &docs).await?
            {
                problems.extend(found);
            }
        } else {
            problems.extend(docs.problems.iter().cloned());
        }
        problems.dedup();
        let others = docs.others.keys().cloned().collect();
        let tasks = work.task_plan.as_ref().map(|p| p.tasks.clone()).unwrap_or_default();
        let envelope = work.build.as_ref().filter(|_| work.stage.is_design()).map_or(&work.envelope, |b| &b.envelope);
        let access = plan_view::access_of(envelope, &tasks);
        let cost = self.plan_cost(&work).await?;
        let change = self.change_view(&work).await?;
        Ok(ReviewView {
            stage: work.stage,
            hash: work.review.as_ref().map(|r| r.hash.clone()),
            current,
            index: docs.index().map(|i| documents::index_rows(&i)).unwrap_or_default(),
            screens: docs.screen_names().into_iter().collect(),
            others,
            requirements: docs.requirements,
            plan: docs.plan,
            brief: work.brief.clone(),
            build: work.build.as_ref().map(|b| b.envelope.clone()),
            design_cost_micros: work.design_cost_micros(),
            design_limit_micros: if work.stage.is_design() { work.envelope.max_cost_micros } else { 0 },
            architects: work.architects.clone(),
            architecture,
            tasks,
            access,
            cost,
            change,
            changed,
            revisions: work.revisions.iter().filter(|r| r.by != RANZIP).cloned().collect(),
            problems,
        })
    }

    /// The person presses Start (ADR-0105): the only approval of the build. Refused unless the hash is the one of the review they were
    /// shown and the documents in the copy still make it now, and unless the build's envelope fits the ceiling and the preflight finds
    /// nothing in the way. Then the build's envelope goes in force and the first round of the build starts.
    pub async fn start_build(&self, id: WorkId, hash: &str, by: &str, automatic: bool) -> Result<Work> {
        let work = self.get(id).await?;
        let build =
            work.build.clone().ok_or_else(|| Error::InvalidInput("No envelope was proposed for the build.".into()))?;
        self.hold_to_allowance(&build.envelope, None)?;
        let repository = work.workspace.as_ref().map(|w| PathBuf::from(&w.repository));
        let checked = self.preflight(&build.envelope, repository.as_deref()).await;
        if let Some(refusal) = checked.refusal() {
            return Err(Error::InvalidInput(refusal));
        }
        if work.running_round().is_some() || work.status == WorkStatus::Running {
            return Err(Error::InvalidInput(
                "A round is still going: wait until it ends, then look at the documents again.".into(),
            ));
        }
        let docs = self.documents(&work).await?;
        let current = self.review_now(&work, &docs)?;
        // With no arrangement approved for the build, the organisation's for the build's agents, as a work that starts building has.
        let derived =
            if build.structure.is_none() { self.organisation_structure(&build.envelope.agents).await } else { None };
        let now = self.now();
        let (_, ()) = self
            .update(id, |w| {
                w.start_build(hash, &current, by, automatic, now)?;
                if w.structure.is_none()
                    && let Some(derived) = derived.clone()
                    && let Err(e) = w.set_structure(Some(derived), now)
                {
                    tracing::debug!(work = %w.id, "the organisation's structure does not hold for this build: {e}");
                }
                Ok(())
            })
            .await?;
        self.note(
            id,
            WorkEventKind::Stage,
            &format!("{by} reviewed the requirements, screens and plan, and started the build."),
        )
        .await;
        self.sync_board(id).await;
        self.begin(id, &[WorkStatus::WaitingYou, WorkStatus::Paused, WorkStatus::Stopped]).await
    }

    /// The person asks for a change to what they review. The work goes back to a design round, under the same design limit; when the
    /// round is over the documents are checked and reviewed again.
    pub async fn revise(&self, id: WorkId, request: &str, by: &str) -> Result<Work> {
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.revise(request, by, now)).await?;
        self.note(id, WorkEventKind::Revision, &format!("{by} asked for a change.")).await;
        if work.running_round().is_none() && work.open_decisions().is_empty() && work.exhausted().is_none() {
            use WorkStatus::*;
            return self.begin(id, &[WaitingYou, Paused, Stopped, Planned]).await;
        }
        Ok(work)
    }

    /// A change only to how the system will be built: the architects plan it again, and the person reviews it again.
    pub async fn revise_plan(&self, id: WorkId, request: &str, by: &str) -> Result<Work> {
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.revise_plan(request, by, now)).await?;
        self.note(id, WorkEventKind::Revision, &format!("{by} asked for a change to the plan.")).await;
        if work.running_round().is_none() && work.open_decisions().is_empty() && work.exhausted().is_none() {
            use WorkStatus::*;
            return self.begin(id, &[WaitingYou, Paused, Stopped, Planned]).await;
        }
        Ok(work)
    }

    /// Propose another envelope for the build. It is held to the ceiling, and what the person reviews is made again from the same
    /// documents, so a Start names the new one.
    pub async fn revise_build(&self, id: WorkId, envelope: &Envelope, by: &str) -> Result<Work> {
        self.hold_to_allowance(envelope, None)?;
        let build = ranzip_core::BuildProposal::new(envelope).map_err(Error::InvalidInput)?;
        let now = self.now();
        let (work, ()) = self
            .update(id, |w| {
                // The arrangement approved with the summary stays while it names only agents of the new envelope.
                let kept = w.build.as_ref().and_then(|b| b.structure.clone());
                let build = build.clone().with_structure(kept.clone()).or_else(|_| build.clone().with_structure(None));
                w.set_build(build.map_err(Error::InvalidInput)?, now)
            })
            .await?;
        self.note(id, WorkEventKind::Revision, &format!("{by} proposed another envelope for the build.")).await;
        if work.stage == ranzip_core::WorkStage::AwaitingApproval {
            let docs = self.documents(&work).await?;
            let review = self.review_now(&work, &docs)?;
            let (work, ()) = self.update(id, |w| w.set_review(review.clone())).await?;
            return Ok(work);
        }
        Ok(work)
    }
}

/// What a person does with a piece of work, and what the coordinator's tools do to it.
impl WorkService {
    /// Stop the run of the round that is going, and everything it started. Says what the run had spent, so that ending a round never
    /// gives the budget back.
    async fn cancel_round(&self, work: &Work, why: &str) -> (u64, u64) {
        let Some(round) = work.running_round() else { return (0, 0) };
        let Some(execution) = round.execution else { return (0, 0) };
        if let Ok(run) = self.engine.get(&self.tenant, execution).await
            && !run.state.is_terminal()
            && let Err(e) = self.engine.cancel(&self.tenant, execution, Some(why.to_string())).await
        {
            tracing::warn!(work = %work.id, "the run of a round could not be cancelled: {e}");
        }
        match self.engine.get(&self.tenant, execution).await {
            Ok(run) => (run.usage.cost_micros, run.active_ms),
            Err(_) => (0, 0),
        }
    }

    /// End the round that is going, whatever state its run is in, and leave what it did in the copy.
    async fn end_round(&self, work: &Work, why: &str) -> Result<()> {
        let Some(round) = work.running_round().cloned() else { return Ok(()) };
        let (cost_micros, active_ms) = self.cancel_round(work, why).await;
        self.stop_application(work).await;
        let progress = self.checkpoint(work, round.number).await;
        let (now, why) = (self.now(), why.to_string());
        self.update(work.id, |w| {
            if w.rounds.iter().any(|r| r.number == round.number && r.state == RoundState::Running) {
                w.finish_round(
                    round.number,
                    RoundOutcome {
                        state: RoundState::Cancelled,
                        cost_micros,
                        active_ms,
                        summary: None,
                        failure: Some(why.clone()),
                        progress,
                    },
                    now,
                )?;
            }
            Ok(())
        })
        .await?;
        Ok(())
    }

    /// Stop it for now. The round that is going ends; what it did stays in the copy, and a person can continue later.
    pub async fn pause(&self, id: WorkId) -> Result<Work> {
        let work = self.get(id).await?;
        self.end_round(&work, "Paused by a person.").await?;
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.become_(WorkStatus::Paused, None, now)).await?;
        self.note(id, WorkEventKind::Paused, "Paused.").await;
        Ok(work)
    }

    /// End it. What it did stays in the copy until it is discarded.
    pub async fn stop(&self, id: WorkId) -> Result<Work> {
        let work = self.get(id).await?;
        self.end_round(&work, "Stopped by a person.").await?;
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.become_(WorkStatus::Stopped, None, now)).await?;
        self.note(id, WorkEventKind::Stopped, "Stopped.").await;
        self.sync_board(id).await;
        Ok(work)
    }

    /// Go on from where it was: the next round starts with the record as it stands. A piece of work that ended is continued the same way,
    /// while the envelope has what a round needs.
    pub async fn resume(&self, id: WorkId) -> Result<Work> {
        self.note(id, WorkEventKind::Resumed, "Continued by a person.").await;
        use WorkStatus::*;
        self.begin(id, &[Planned, Paused, Stopped, Done, Failed, WaitingYou]).await
    }

    /// A person answers a question the work asked. When it was the last one open, the next round starts with the answer.
    pub async fn answer(
        &self,
        id: WorkId,
        decision: u32,
        hash: &str,
        answer: &str,
        by: &str,
        automatic: bool,
    ) -> Result<Work> {
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.answer(decision, hash, answer, by, automatic, now)).await?;
        self.note(id, WorkEventKind::Answer, &format!("{by} answered question {decision}.")).await;
        if work.open_decisions().is_empty() && work.status == WorkStatus::WaitingYou {
            return self.begin(id, &[WorkStatus::WaitingYou]).await;
        }
        Ok(work)
    }

    /// A person widens the envelope. When the work was waiting only for that, it goes on.
    pub async fn extend(&self, id: WorkId, envelope: Envelope, by: &str) -> Result<Work> {
        let before = self.get(id).await?.envelope;
        self.hold_to_allowance(&envelope, Some(&before))?;
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.extend(envelope.clone(), by, now)).await?;
        self.note(id, WorkEventKind::Extended, &format!("{by} changed the envelope.")).await;
        if work.status == WorkStatus::WaitingYou && work.open_decisions().is_empty() && work.exhausted().is_none() {
            return self.begin(id, &[WorkStatus::WaitingYou]).await;
        }
        Ok(work)
    }

    /// Remove the copy and what a build made, and keep the record. The branch is not removed from the person's repository.
    pub async fn discard(&self, id: WorkId) -> Result<Work> {
        let work = self.get(id).await?;
        if work.status == WorkStatus::Running {
            self.stop(id).await?;
        }
        let work = self.get(id).await?;
        self.stop_application(&work).await;
        self.remove_files(&work)?;
        let now = self.now();
        let (work, ()) = self
            .update(id, |w| {
                w.workspace = None;
                w.updated_at = now;
                Ok(())
            })
            .await?;
        self.note(id, WorkEventKind::Note, "The copy was removed.").await;
        // What was waiting to be sent came from that copy, and goes with it.
        self.discard_open_items(id).await;
        Ok(work)
    }

    /// What the work changed, file by file.
    pub async fn changes(&self, id: WorkId) -> Result<copy::Summary> {
        let work = self.get(id).await?;
        let space =
            work.workspace.ok_or_else(|| Error::InvalidInput("This work has no copy of a repository.".into()))?;
        copy::summary(Path::new(&space.copy), &space.base, &space.branch, &CancellationToken::new())
            .await
            .map_err(tool_error)
    }

    /// The patch the work made, of one file or of all of it.
    pub async fn patch(&self, id: WorkId, file: Option<&str>) -> Result<(String, bool)> {
        let work = self.get(id).await?;
        let space =
            work.workspace.ok_or_else(|| Error::InvalidInput("This work has no copy of a repository.".into()))?;
        copy::patch(Path::new(&space.copy), &space.base, &space.branch, file, &CancellationToken::new())
            .await
            .map_err(tool_error)
    }

    /// Put the work's branch in the person's repository, as a new branch, and give its name. Only what was handed over and looked
    /// at: the commit that was delivered.
    pub async fn deliver_branch(&self, id: WorkId) -> Result<String> {
        let work = self.get(id).await?;
        if work.stage.is_design() {
            return Err(Error::InvalidInput(
                "This work has not started its build: there is nothing to deliver or send before you press Start."
                    .into(),
            ));
        }
        let space = work
            .workspace
            .clone()
            .ok_or_else(|| Error::InvalidInput("This work has no copy of a repository.".into()))?;
        let deliverable =
            work.deliverable.as_ref().ok_or_else(|| Error::InvalidInput("Nothing was handed over yet.".into()))?;
        let tip =
            deliverable.tip.clone().ok_or_else(|| Error::InvalidInput("The deliverable has no commit.".into()))?;
        self.proofs_hold_on(&work, &tip).await?;
        self.review_holds_on(&work, &tip).await?;
        Box::pin(self.data_gate(&work, &tip)).await?;
        let cancel = CancellationToken::new();
        // Asked twice for the same hand-over, the branch that is there is refused as any other.
        let before = work.delivered.as_deref().filter(|_| deliverable.delivered_at.is_none());
        let got = copy::deliver(
            Path::new(&space.repository),
            Path::new(&space.copy),
            &space.branch,
            &space.base,
            &tip,
            before,
            &cancel,
        )
        .await
        .map_err(tool_error)?;
        let now = self.now();
        self.update(id, |w| {
            if let Some(d) = w.deliverable.as_mut() {
                d.delivered_at = Some(now);
            }
            w.delivered = Some(got.clone());
            w.updated_at = now;
            Ok(())
        })
        .await?;
        self.note(id, WorkEventKind::Branch, &format!("The branch {} is in the repository.", space.branch)).await;
        Ok(space.branch)
    }

    /// Take back a delivery: remove the branch [`WorkService::deliver_branch`] put in the person's repository, if it is still what was
    /// delivered and is not checked out. Nothing else of the repository is touched; the work keeps its copy, so it can be delivered
    /// again. Only a person calls this (the desktop button or a terminal).
    pub async fn undo_delivery(&self, id: WorkId, by: &str) -> Result<String> {
        let by = by.trim();
        if by.is_empty() || by.chars().count() > 128 || ranzip_core::access_request::claims_to_be_an_agent(by) {
            return Err(Error::InvalidInput(
                "Only a person can take a delivery back (say who, in 1 to 128 characters).".into(),
            ));
        }
        let work = self.get(id).await?;
        if work.status == WorkStatus::Running {
            return Err(Error::InvalidInput(
                "The work is still running. Pause it before taking the delivery back.".into(),
            ));
        }
        let space = work
            .workspace
            .clone()
            .ok_or_else(|| Error::InvalidInput("This work has no copy of a repository.".into()))?;
        // What is in the repository is what was delivered, which a later hand-over does not change.
        let handed = work.deliverable.as_ref().filter(|d| d.delivered_at.is_some()).and_then(|d| d.tip.clone());
        let tip = work.delivered.clone().or(handed).ok_or_else(|| {
            Error::InvalidInput("Nothing was delivered to the repository, so there is nothing to take back.".into())
        })?;
        let removed = copy::undeliver(Path::new(&space.repository), &space.branch, &tip, &CancellationToken::new())
            .await
            .map_err(tool_error)?;
        let now = self.now();
        self.update(id, |w| {
            if let Some(d) = w.deliverable.as_mut() {
                d.delivered_at = None;
            }
            w.delivered = None;
            w.updated_at = now;
            Ok(())
        })
        .await?;
        let how = if removed { "took the branch" } else { "found the branch already gone and took the delivery" };
        let mut line = format!("{by} {how} {} back out of the repository.", space.branch);
        // A push that already went out is not taken back with the branch.
        let pushed = match self.outbox_store() {
            Ok(store) => store
                .items(self.tenant(), id)
                .await
                .map(|items| {
                    items.iter().any(|i| i.tool.starts_with("git.") && i.state == ranzip_core::OutboxState::Sent)
                })
                .unwrap_or(false),
            Err(_) => false,
        };
        if pushed {
            line.push_str(" A push of it was already sent and stays where it went.");
        }
        self.note(id, WorkEventKind::Note, &line).await;
        Ok(space.branch)
    }

    // ---------------------------------------------------------------------------------------------------------------
    // What the coordinator's tools do

    /// The piece of work a run belongs to, from the run at the top of its tree.
    pub async fn work_of_run(&self, execution: ExecutionId, root: Option<ExecutionId>) -> Result<WorkId> {
        let top = self.engine.get(&self.tenant, root.unwrap_or(execution)).await?;
        let id: WorkId = top
            .request
            .metadata
            .get(coordinator::LABEL)
            .ok_or_else(|| Error::InvalidInput("This run is not part of a piece of work.".into()))?
            .parse()
            .map_err(|_| Error::InvalidInput("This run names a piece of work that is not valid.".into()))?;
        // Only the run of the round that is going speaks for the work: a late call of a round that was ended changes nothing.
        let work = self.get(id).await?;
        if work.running_round().and_then(|r| r.execution) != Some(top.id) {
            return Err(Error::InvalidInput("This round is over, so it can no longer change the work.".into()));
        }
        Ok(id)
    }

    /// The round that is going.
    pub async fn running_round(&self, id: WorkId) -> Result<(Work, u32)> {
        let work = self.get(id).await?;
        let number =
            work.running_round().map(|r| r.number).ok_or_else(|| Error::InvalidInput("No round is running.".into()))?;
        Ok((work, number))
    }

    /// The coordinator arranges the agents of the work. It may only name the agents of the envelope, and it may lower the class of a
    /// member or leave it, never raise it above what the member has now: that costs money, and a person decides it (the envelope's
    /// money is all there is, and a model that was led astray must not be able to spend it on the best models). What changed is
    /// written in the journal.
    pub async fn organise(&self, id: WorkId, structure: ranzip_core::Structure) -> Result<usize> {
        let now = self.now();
        let count = structure.members.len();
        let mut set = structure;
        set.derived = false;
        let (_, changes) = self
            .update(id, |w| {
                let changes = describe_changes(w.structure.as_ref(), &set)?;
                w.set_structure(Some(set.clone()), now)?;
                Ok(changes)
            })
            .await?;
        let said = format!(
            "{count} members arranged{}.",
            if changes.is_empty() { String::new() } else { format!(" ({changes})") }
        );
        self.note(id, WorkEventKind::Organised, &said.chars().take(500).collect::<String>()).await;
        Ok(count)
    }

    /// The coordinator lists the activities, with owners and what they wait for.
    pub async fn record_activities(&self, id: WorkId, activities: Vec<Activity>) -> Result<usize> {
        let now = self.now();
        let count = activities.len();
        let built = self.built_by_owners(&self.get(id).await?, &activities).await?;
        self.update(id, |w| w.report_progress(activities.clone(), &built, now)).await?;
        self.note(id, WorkEventKind::Activities, &format!("{count} activities.")).await;
        self.sync_board(id).await;
        Ok(count)
    }

    /// The coordinator records a problem the work found. Returns its number.
    pub async fn record_problem(&self, id: WorkId, new: ranzip_core::NewProblem) -> Result<u32> {
        let (_, number) = self.running_round(id).await?;
        let now = self.now();
        let text = new.text.clone();
        let (_, problem) = self.update(id, |w| w.record_problem(number, new.clone(), now)).await?;
        self.note(id, WorkEventKind::Problem, &text).await;
        Ok(problem)
    }

    /// A person, or a check made from outside the work, reports a problem it found in what the work made. It starts open, so the next
    /// round has to deal with it and prove the fix: a work that ended is not finished while a finding like this is open.
    pub async fn report_problem(&self, id: WorkId, new: ranzip_core::NewProblem) -> Result<u32> {
        let now = self.now();
        let text = new.text.clone();
        let (_, number) = self
            .update(id, |w| {
                let round = w.rounds.last().map_or(0, |r| r.number);
                w.record_outside_problem(round, new.clone(), now)
            })
            .await?;
        self.note(id, WorkEventKind::Problem, &text).await;
        Ok(number)
    }

    /// A person leaves a problem as it is, by name and with the reason.
    pub async fn set_problem_aside(&self, id: WorkId, problem: u32, reason: &str, by: &str) -> Result<()> {
        let now = self.now();
        self.update(id, |w| w.set_problem_aside(problem, reason, by, now)).await?;
        self.note(id, WorkEventKind::Problem, &format!("{by} set problem {problem} aside.")).await;
        Ok(())
    }

    /// The coordinator changes a problem. A retest is a call id of this round: what it ran and how it ended is read from the record.
    pub async fn change_problem(
        &self,
        id: WorkId,
        mut change: ranzip_core::ProblemChange,
        retest_call: Option<&str>,
    ) -> Result<ranzip_core::ProblemStatus> {
        if let Some(call) = retest_call {
            let (work, number) = self.running_round(id).await?;
            let execution = work
                .rounds
                .iter()
                .find(|r| r.number == number)
                .and_then(|r| r.execution)
                .ok_or_else(|| Error::InvalidInput("The round has no run.".into()))?;
            let calls = self.calls_of(execution).await?;
            change.retest = Some(proof_of_call(&calls, call)?);
        }
        let now = self.now();
        let number = change.id;
        let (_, status) = self.update(id, |w| w.change_problem(change.clone(), now)).await?;
        self.note(id, WorkEventKind::Problem, &format!("Problem {number} is {}.", status.as_str())).await;
        Ok(status)
    }

    /// The coordinator asks a person. The question waits; when the round ends, the work waits for the answer.
    pub async fn ask_person(&self, id: WorkId, question: &str, options: &[String]) -> Result<u32> {
        let (_, number) = self.running_round(id).await?;
        let now = self.now();
        let (_, asked) = self.update(id, |w| w.ask(number, question, options, now)).await?;
        self.note(id, WorkEventKind::Question, question).await;
        Ok(asked)
    }

    /// The coordinator proposes a lesson. It waits for a person.
    pub async fn propose_lesson(&self, id: WorkId, text: &str, global: bool) -> Result<()> {
        let (work, number) = self.running_round(id).await?;
        let lessons = self.lessons.lock().clone();
        lessons.propose(&work, number, text, global).await?;
        self.note(id, WorkEventKind::Lesson, text).await;
        Ok(())
    }

    /// Every record of a tool call in the run of the round that is going and everything it started, by call.
    async fn calls_of(&self, execution: ExecutionId) -> Result<Vec<ranzip_core::ToolCallRecord>> {
        let mut calls = Vec::new();
        for run in self.engine.tree(&self.tenant, execution).await? {
            calls.extend(self.engine.detail(&self.tenant, run.id).await?.tool_calls);
        }
        Ok(calls)
    }

    /// The proof of a deliverable, read from the record of the runs: each call named must be a command that ran in this round, as
    /// the platform recorded it. What a model says about a command is never taken in its place.
    async fn evidence(&self, work: &Work, execution: ExecutionId, call_ids: &[String]) -> Result<Vec<Evidence>> {
        let calls = self.calls_of(execution).await?;
        let mut proof = Vec::new();
        for id in call_ids {
            if proof.iter().any(|e: &Evidence| &e.call_id == id) {
                continue;
            }
            proof.push(proof_of_call(&calls, id)?);
        }
        if work.kind == WorkKind::Software && !proof.iter().any(|e| e.exit_code == 0) {
            return Err(Error::InvalidInput(
                "Software is handed over with proof: run the checks (the tests, the build) with exec.run, and pass the call ids of the ones that passed.".into(),
            ));
        }
        Ok(proof)
    }

    /// The coordinator hands the work over, with the call ids of the commands that prove it.
    pub async fn hand_over(&self, id: WorkId, summary: &str, call_ids: &[String]) -> Result<WorkDeliverable> {
        if self.get(id).await?.replan.is_some() {
            return Err(Error::InvalidInput(
                "A change to the plan waits for the person: the work is handed over after they approve or drop it."
                    .into(),
            ));
        }
        let (work, number) = self.running_round(id).await?;
        let execution = work
            .rounds
            .iter()
            .find(|r| r.number == number)
            .and_then(|r| r.execution)
            .ok_or_else(|| Error::InvalidInput("The round has no run.".into()))?;
        standing_problems(&work)?;
        self.proof_gate(id).await?;
        self.review_gate(id).await?;
        Box::pin(self.gate_before_hand_over(id, number)).await?;
        let evidence = self.evidence(&work, execution, call_ids).await?;
        let unbuilt = work.unbuilt_tasks();
        if !unbuilt.is_empty() {
            return Err(Error::InvalidInput(format!(
                "The plan is not built yet: {} not done. Delegate them to their owners with plan_task, then hand over.",
                unbuilt.join(", ")
            )));
        }
        let now = self.now();
        let deliverable = WorkDeliverable {
            summary: summary.to_string(),
            evidence,
            tip: None,
            files_changed: 0,
            added: 0,
            removed: 0,
            at: now,
            delivered_at: None,
        };
        // Checked again on the fresh read that is written: a problem recorded since the first look is still in the way.
        let (saved, ()) = self
            .update(id, |w| {
                standing_problems(w)?;
                w.set_deliverable(deliverable.clone(), now)
            })
            .await?;
        self.note(id, WorkEventKind::Delivered, "A deliverable was handed over.").await;
        saved.deliverable.ok_or_else(|| Error::Internal("The deliverable was not kept.".into()))
    }

    /// Commit what is in the copy, so what is looked at is what would be handed over, and refuse it while it holds test data.
    async fn gate_before_hand_over(&self, id: WorkId, number: u32) -> Result<()> {
        let work = self.get(id).await?;
        let Some(space) = &work.workspace else { return Ok(()) };
        let dir = PathBuf::from(&space.copy);
        let message = format!("Round {number}: {}", work.title);
        let cancel = CancellationToken::new();
        if copy::checkpoint(&dir, &space.branch, &message, &cancel).await.map_err(tool_error)?.is_some() {
            self.update(id, |w| {
                w.round_changed_the_copy();
                Ok(())
            })
            .await?;
        }
        let tip = copy::branch_tip(&dir, &space.branch, &cancel).await.map_err(tool_error)?;
        self.data_gate(&work, &tip).await
    }

    /// A line about where a piece of work stands, as JSON, for a tool or a screen.
    pub fn brief(work: &Work) -> Value {
        let (cost, time, rounds) = work.spent();
        json!({
            "id": work.id.to_string(),
            "title": work.title,
            "status": work.status.as_str(),
            "note": work.note,
            "rounds": rounds,
            "spent": {"cost_micros": cost, "active_ms": time},
            "open_questions": work.open_decisions().len(),
            "activities": work.activities.len(),
            "delivered": work.deliverable.is_some(),
        })
    }
}

/// What a command that ran says, read from the record of the run: the call must be an `exec.run` of this round that ended by itself.
fn proof_of_call(calls: &[ranzip_core::ToolCallRecord], id: &str) -> Result<Evidence> {
    let call = calls
        .iter()
        .find(|c| c.call_id.0 == id)
        .ok_or_else(|| Error::InvalidInput(format!("The call {id} is not one of this round's.")))?;
    if call.tool != ranzip_core::EXEC_TOOL {
        return Err(Error::InvalidInput(format!("The call {id} is not a command that ran.")));
    }
    if call.status != ToolCallStatus::Succeeded {
        return Err(Error::InvalidInput(format!("The call {id} did not run.")));
    }
    let exit = call
        .result
        .as_ref()
        .and_then(|r| r.get("exit_code"))
        .and_then(Value::as_i64)
        .and_then(|n| i32::try_from(n).ok())
        .ok_or_else(|| Error::InvalidInput(format!("The call {id} did not end by itself, so it proves nothing.")))?;
    Ok(Evidence {
        call_id: id.to_string(),
        command: ranzip_core::command_line(&call.arguments).unwrap_or_default(),
        exit_code: exit,
        at: call.finished_at.unwrap_or(call.requested_at),
    })
}

/// What an arrangement changes, in words, and a refusal when it would give a member a class above the one it has.
fn describe_changes(before: Option<&ranzip_core::Structure>, after: &ranzip_core::Structure) -> Result<String> {
    let mut said = Vec::new();
    for member in &after.members {
        let had = before.and_then(|s| s.member(&member.agent));
        let had_class =
            before.and_then(|s| s.class_of(member.agent.as_str())).unwrap_or(ranzip_core::ModelClass::Standard);
        if let Some(wanted) = member.class
            && wanted > had_class
        {
            return Err(Error::InvalidInput(format!(
                "{} works with {had_class} models. Only a person can give it {wanted}: you may lower it or leave it.",
                member.agent
            )));
        }
        let now = member.class.map_or_else(|| member.rank.as_str().to_string(), |c| format!("{}/{c}", member.rank));
        let was = had.map(|m| m.class.map_or_else(|| m.rank.as_str().to_string(), |c| format!("{}/{c}", m.rank)));
        if was.as_deref() != Some(now.as_str()) {
            said.push(format!("{}: {now}", member.agent));
        }
    }
    Ok(said.join(", "))
}

#[cfg(test)]
mod source_tests {
    use super::*;

    #[test]
    fn an_attached_file_gets_a_plain_name_on_every_system() {
        let mut used = std::collections::BTreeSet::new();
        assert_eq!(source_name("../../etc/rooms.csv", 0, &mut used), "rooms.md");
        assert_eq!(source_name("rooms.txt", 1, &mut used), "rooms-2.md", "a second file of the same name");
        assert_eq!(source_name("rooms.pdf", 2, &mut used), "rooms-3.md");
        assert_eq!(source_name("CON.txt", 3, &mut used), "source-4.md", "a device name on Windows");
        assert_eq!(source_name("lpt1", 4, &mut used), "source-5.md");
        assert_eq!(source_name("…", 5, &mut used), "source-6.md");
    }

    #[test]
    fn an_attached_picture_is_copied_as_its_own_bytes_under_a_plain_name_and_the_review_covers_it() {
        let dir = tempfile::tempdir().unwrap();
        let image = ranzip_core::Image::read(ranzip_core::sample_png()).unwrap();
        let logo = ranzip_core::Attachment {
            name: "Brand Logo (v2).png".into(),
            bytes: image.bytes().len() as u64,
            image: Some(image.reference("Brand Logo (v2).png")),
            image_data: Some(std::sync::Arc::new(image.bytes().to_vec())),
            ..Default::default()
        };
        assert_eq!(put_sources(dir.path(), std::slice::from_ref(&logo)).unwrap(), 0);
        let written = std::fs::read(dir.path().join("docs/sources/Brand-Logo-v2.png")).unwrap();
        assert_eq!(written, ranzip_core::sample_png(), "the original bytes, not text");
        let reviewed = crate::design::read_documents(dir.path()).reviewed();
        assert!(reviewed.iter().any(|f| f.path == "docs/sources/Brand-Logo-v2.png"), "{reviewed:?}");
        // A picture whose bytes are not at hand is left out and said, never written as an empty file.
        let mut gone = logo.clone();
        gone.image_data = None;
        assert!(put_sources(tempfile::tempdir().unwrap().path(), &[gone]).is_err());
    }

    #[test]
    fn the_name_of_an_attached_file_cannot_close_its_comment() {
        let dir = tempfile::tempdir().unwrap();
        let source = ranzip_core::Attachment {
            name: "a--->b---->.csv".into(),
            text: "x".into(),
            bytes: 1,
            ..Default::default()
        };
        assert_eq!(put_sources(dir.path(), std::slice::from_ref(&source)).unwrap(), 0);
        let text = std::fs::read_to_string(dir.path().join("docs/sources/a-b.md")).unwrap();
        assert_eq!(text.matches("-->").count(), 1, "{text}");
    }
}
