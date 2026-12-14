//! Applying a plan a person approved (ADR-0090). The model takes no part: the platform does exactly what was approved,
//! step by step, through the same services the screens use. Before each step what is true now is worked out again, so a
//! step that became sensitive since the plan was read asks, and one that can no longer be applied fails and says why.
//! A step is written as being applied before it is, so a program that ended meanwhile finds out what happened instead
//! of doing it twice.
//!
//! One program uses a data folder at a time (`DataDirLock`), so one lock for each plan in this process is enough. Writes
//! are still checked against the stored revision: a plan is stopped or replaced while a step of it is being applied.

use std::collections::{BTreeMap, HashMap};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use ranzip_agents::AgentAsk;
use ranzip_core::plan::{Decision, Operation, Plan, PlanStep, StepStatus, TaskRef, sensitivity};
use ranzip_core::{
    AgentSlug, ConversationId, Error, ExecutionId, ExecutionState, ListFilter, MemoryOrigin, MemoryStore, NewExecution,
    NewMemory, PlanId, ProjectEventKind, Result, Scope, TaskKey, Timestamp,
};
use ranzip_projects::{Move, NewProject, NewTask, ProjectFields, TaskFields};
use ranzip_workflows::{StartRequest, WorkflowEngine, WorkflowService};
use ranzip_workforce::{NewWorker, WorkerFields};
use serde_json::{Value, json};

use crate::shape;
use crate::tools::{Platform, clean};

/// The most bytes of why a step failed.
const WHY: usize = 600;
/// How often a write is tried again when the plan was written meanwhile.
const TRIES: usize = 5;
/// The most events of a task looked through for what an interrupted step did.
const RECENT: usize = 100;
/// The most runs looked through for the one an interrupted step started.
const RECENT_RUNS: usize = 1_000;
/// Why a step that is about something else by now is not applied.
const CHANGED: &str = "What this step is about changed since it was read. Ask for a new plan.";

/// What [`Executor::recover`] did.
#[derive(Debug, Default)]
pub struct Recovery {
    /// The plans that were taken further, as they are now. One that only waits for the person is not among them.
    pub plans: Vec<Plan>,
    /// Those that could not be, with why. They are tried again the next time.
    pub failed: Vec<(PlanId, String)>,
}

impl Recovery {
    /// The runs that the steps of the plans taken up have started, for a program that wants to follow them.
    pub fn runs(&self) -> Vec<ExecutionId> {
        self.plans.iter().flat_map(started_runs).collect()
    }
}

/// The runs that the steps of a plan have started.
pub fn started_runs(plan: &Plan) -> Vec<ExecutionId> {
    plan.steps
        .iter()
        .filter(|step| matches!(step.operation, Operation::RunAgent { .. } | Operation::RunTeam { .. }))
        .filter_map(|step| step.result.as_deref().and_then(|id| id.parse().ok()))
        .collect()
}

/// Applies approved plans.
pub struct Executor {
    platform: Arc<Platform>,
    memory: Arc<dyn MemoryStore>,
    flows: Arc<WorkflowEngine>,
    busy: Mutex<HashMap<PlanId, Arc<tokio::sync::Mutex<()>>>>,
    /// Set when the program is ending: no step is started after that.
    closing: AtomicBool,
}

/// How a step ended: what it made, or why it failed.
type Outcome = std::result::Result<Option<String>, String>;

fn said(error: impl std::fmt::Display) -> String {
    clean(&error.to_string(), WHY)
}

/// The note a version carries when a plan made it, by which an interrupted step recognises its own work.
fn mark(plan: &Plan, index: usize) -> String {
    format!("Plan {}, step {}.", plan.id, index + 1)
}

/// Who answered for a step: its own answer, or the plan's.
fn answered_by(plan: &Plan, step: &PlanStep) -> String {
    step.decided_by.clone().or_else(|| plan.decided_by.clone()).unwrap_or_else(|| "you".to_string())
}

/// The key a run a step starts is made under, so that asking again returns the run that exists, and so that it is found.
fn run_key(plan: &Plan, index: usize) -> String {
    format!("plan:{}:{index}", plan.id)
}

/// The key of the task a step points at; a task an earlier step made is named by what that step recorded.
fn key_of(plan: &Plan, reference: &TaskRef) -> std::result::Result<TaskKey, String> {
    match reference {
        TaskRef::Key(key) => Ok(key.clone()),
        TaskRef::Step { step } => plan
            .steps
            .get(*step)
            .and_then(|s| s.result.as_deref())
            .and_then(|key| key.parse().ok())
            .ok_or_else(|| format!("Step {step} made no task.")),
    }
}

/// The step's operation with every task named by its key.
fn resolved(plan: &Plan, index: usize) -> std::result::Result<Operation, String> {
    let mut operation = plan.steps.get(index).ok_or("The plan has no such step.")?.operation.clone();
    let name = |reference: &mut TaskRef| -> std::result::Result<(), String> {
        *reference = TaskRef::Key(key_of(plan, reference)?);
        Ok(())
    };
    match &mut operation {
        Operation::CreateTask { depends_on, .. } => depends_on.iter_mut().try_for_each(name)?,
        Operation::UpdateTask { task, depends_on, .. } => {
            name(task)?;
            depends_on.iter_mut().flatten().try_for_each(name)?;
        }
        Operation::MoveTask { task, .. } | Operation::CommentTask { task, .. } | Operation::DeleteTask { task } => {
            name(task)?
        }
        _ => {}
    }
    Ok(operation)
}

fn keys(plan: &Plan, references: &[TaskRef]) -> std::result::Result<Vec<TaskKey>, String> {
    references.iter().map(|r| key_of(plan, r)).collect()
}

/// The input a workflow run is started with.
fn payload(input: &Option<Value>) -> Value {
    input.clone().unwrap_or_else(|| json!({}))
}

impl Executor {
    /// An executor over a platform. `memory` takes what a plan remembers and `flows` runs what it runs.
    pub fn new(platform: Arc<Platform>, memory: Arc<dyn MemoryStore>, flows: Arc<WorkflowEngine>) -> Self {
        Self { platform, memory, flows, busy: Mutex::new(HashMap::new()), closing: AtomicBool::new(false) }
    }

    fn now(&self) -> Timestamp {
        self.platform.clock.now()
    }

    /// One plan.
    pub async fn plan(&self, id: PlanId) -> Result<Plan> {
        self.platform
            .plans
            .plan(&self.platform.tenant, id)
            .await?
            .ok_or_else(|| Error::Missing("There is no plan with that id.".to_string()))
    }

    /// Read a plan, change it and write it, starting over when it was written meanwhile.
    async fn change(&self, id: PlanId, what: impl Fn(&mut Plan, Timestamp) -> Result<()>) -> Result<Plan> {
        let mut tries = 0;
        loop {
            let mut plan = self.plan(id).await?;
            let read = plan.revision;
            what(&mut plan, self.now())?;
            match self.platform.plans.save_plan(&mut plan).await {
                Ok(()) => return Ok(plan),
                Err(error) => {
                    tries += 1;
                    if tries >= TRIES || self.plan(id).await?.revision == read {
                        return Err(error);
                    }
                }
            }
        }
    }

    /// The person's answer to a plan. A yes ends what is still being applied of earlier plans of the conversation.
    pub async fn decide(&self, id: PlanId, decision: &Decision) -> Result<Plan> {
        let plan = self.change(id, |plan, now| plan.decide(decision, now)).await?;
        if decision.approve {
            // The answer is kept: ending the earlier plans is tried again before anything more is applied.
            let _ = self.keep_the_newest(&plan.conversation).await;
        }
        Ok(plan)
    }

    /// Of the plans of a conversation being applied, only the one approved last goes on; it replaces the others.
    async fn keep_the_newest(&self, conversation: &ConversationId) -> Result<()> {
        let mut running = self.platform.plans.unfinished(&self.platform.tenant).await?;
        running.retain(|plan| plan.conversation == *conversation && plan.status.is_running());
        running.sort_by_key(|plan| (plan.decided_at, plan.created_at, plan.id.to_string()));
        let Some(newest) = running.pop() else { return Ok(()) };
        for older in running {
            self.change(
                older.id,
                |older, now| {
                    if older.status.is_running() { older.replace(newest.id, now) } else { Ok(()) }
                },
            )
            .await?;
        }
        Ok(())
    }

    /// The person's answer to a step that waits for it.
    pub async fn decide_step(&self, id: PlanId, index: usize, decision: &Decision) -> Result<Plan> {
        self.change(id, |plan, now| plan.decide_step(index, decision, now)).await
    }

    /// Stop a plan: a step being applied ends, and nothing more starts.
    pub async fn stop(&self, id: PlanId, by: &str) -> Result<Plan> {
        self.change(id, |plan, now| plan.stop(by, now)).await
    }

    fn lock(&self, id: PlanId) -> Arc<tokio::sync::Mutex<()>> {
        let mut busy = self.busy.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
        busy.entry(id).or_default().clone()
    }

    /// Start no more steps, and wait for those in hand to end. A program calls this before it closes what steps use, so
    /// that a step is never recorded as failed only because the program was ending. What is left is taken up the next time.
    pub async fn close(&self) {
        self.closing.store(true, Ordering::SeqCst);
        let held: Vec<_> = {
            let busy = self.busy.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
            busy.values().cloned().collect()
        };
        for lock in held {
            drop(lock.lock().await);
        }
    }

    fn closed(&self) -> bool {
        self.closing.load(Ordering::SeqCst)
    }

    /// Apply what may be applied of a plan: until it is over, or a step waits for the person. A plan that was not
    /// approved is returned as it is.
    pub async fn apply(&self, id: PlanId) -> Result<Plan> {
        let lock = self.lock(id);
        let _held = lock.lock().await;
        let first = self.plan(id).await?;
        if self.closed() {
            return Ok(first);
        }
        if first.status.is_running() {
            self.keep_the_newest(&first.conversation).await?;
        }
        loop {
            let plan = self.plan(id).await?;
            if self.closed() {
                return Ok(plan);
            }
            // Nothing else applies this plan while the lock is held, so a step found like this was left behind.
            if let Some(index) = plan.steps.iter().position(|s| s.status == StepStatus::Applying) {
                self.take_up(&plan, index).await?;
                continue;
            }
            if !plan.status.is_running() {
                return Ok(plan);
            }
            let Some(index) = plan.steps.iter().position(|s| !s.status.is_over()) else { return Ok(plan) };
            if plan.steps[index].status == StepStatus::Waiting {
                return Ok(plan);
            }
            if let Err(error) = self.advance(&plan, index).await {
                // Stopped or replaced while this was being done: that is how it ends, unless a result is still unwritten.
                let latest = self.plan(id).await?;
                let unwritten = latest.steps.iter().any(|s| s.status == StepStatus::Applying);
                return if latest.status.is_running() || unwritten { Err(error) } else { Ok(latest) };
            }
        }
    }

    /// Take the next step of a running plan one move further.
    async fn advance(&self, plan: &Plan, index: usize) -> Result<()> {
        let step = &plan.steps[index];
        if let Some(blocker) = plan.blocked_by(index) {
            let why = format!("It needs step {}, which was not done.", blocker + 1);
            self.change(plan.id, |p, now| p.skip_step(index, &why, now)).await?;
            return Ok(());
        }
        if matches!(step.operation, Operation::NeedsYou { .. }) {
            self.change(plan.id, |p, now| p.ask_person(index, now)).await?;
            return Ok(());
        }
        let checked = match resolved(plan, index) {
            Ok(operation) => self.platform.standing(index, &operation).await?.map(|known| (operation, known)),
            Err(why) => Err(why),
        };
        let (operation, known) = match checked {
            Ok(found) => found,
            Err(why) => {
                self.change(plan.id, |p, now| p.fail_before(index, &why, now)).await?;
                return Ok(());
            }
        };
        if step.against.is_some() && known.against != step.against {
            self.change(plan.id, |p, now| p.fail_before(index, CHANGED, now)).await?;
            return Ok(());
        }
        let found = sensitivity(&operation, &known);
        if found.iter().any(|reason| !step.sensitivity.contains(reason)) {
            self.change(plan.id, |p, now| p.reassess(index, &found, now).map(|_| ())).await?;
            return Ok(());
        }
        if step.status == StepStatus::Pending && !step.sensitivity.is_empty() {
            self.change(plan.id, |p, now| p.wait_on(index, known.against.clone(), now)).await?;
            return Ok(());
        }
        let started = self.change(plan.id, |p, now| p.begin_step(index, &found, now)).await?;
        let outcome = self.perform(&started, index, &operation).await.map_err(|why| clean(&why, WHY));
        self.change(plan.id, |p, now| p.finish_step(index, outcome.clone(), now)).await?;
        Ok(())
    }

    /// A step that was being applied when the program ended, or whose result could not be written: record what happened
    /// when that can be shown, and otherwise put it back to be done again, asking again if it asked.
    async fn take_up(&self, plan: &Plan, index: usize) -> Result<()> {
        let done = match resolved(plan, index) {
            Ok(operation) => match self.happened(plan, index, &operation).await {
                Ok(done) => done,
                // What it was about is gone: that is what a deletion leaves, and nothing else can be shown.
                Err(Error::Missing(_)) => matches!(operation, Operation::DeleteTask { .. }).then_some(None),
                Err(error) => return Err(error),
            },
            Err(_) => None,
        };
        match done {
            Some(result) => {
                self.change(plan.id, |p, now| p.finish_step(index, Ok(result.clone()), now)).await?;
            }
            None if plan.status.is_running() => {
                self.change(plan.id, |p, now| p.reset_interrupted(index, now)).await?;
            }
            None => {
                let why = "Ranzip could not tell whether this step happened. Check before doing it again.".to_string();
                self.change(plan.id, |p, now| p.finish_step(index, Err(why.clone()), now)).await?;
            }
        }
        Ok(())
    }

    /// Take up again what was left when the program ended. A plan that waits for the person goes on waiting.
    pub async fn recover(&self) -> Result<Recovery> {
        let left = self.platform.plans.unfinished(&self.platform.tenant).await?;
        let mut recovery = Recovery::default();
        // Oldest first, as they were proposed.
        for plan in left.into_iter().rev() {
            let read = plan.revision;
            match self.apply(plan.id).await {
                Ok(plan) if plan.revision == read => {}
                Ok(plan) => recovery.plans.push(plan),
                Err(error) => recovery.failed.push((plan.id, said(error))),
            }
        }
        Ok(recovery)
    }

    /// What an interrupted step left behind: `Some` with its result when it can be shown to have happened.
    async fn happened(&self, plan: &Plan, index: usize, operation: &Operation) -> Result<Option<Option<String>>> {
        let platform = &self.platform;
        let tenant = &platform.tenant;
        let Some(since) = plan.steps.get(index).and_then(|s| s.changed_at) else { return Ok(None) };
        let store = platform.workflows.store();
        let made = |name: &str| Some(Some(name.to_string()));
        let gone = |there: bool| (!there).then_some(None);
        let hub = |e: ranzip_hub::HubError| Error::Storage(said(e));
        Ok(match operation {
            Operation::CreateAgent { slug, .. } | Operation::AgentFromTemplate { slug: Some(slug), .. } => {
                if self.agent_card(slug).await?.is_none() {
                    return Ok(None);
                }
                let (_, first) = platform.hub.agent_version(slug.as_str(), Some(1)).await.map_err(hub)?;
                if first.note.as_deref() != Some(mark(plan, index).as_str()) {
                    return Ok(None);
                }
                if let Operation::AgentFromTemplate { template, .. } = operation {
                    platform.hub.add_template_cases(template, slug.as_str()).await.map_err(hub)?;
                }
                made(slug.as_str())
            }
            Operation::ArchiveAgent { agent } => {
                self.agent_card(agent).await?.filter(|archived| *archived).map(|_| None)
            }
            Operation::DeleteAgent { agent } => gone(self.agent_card(agent).await?.is_some()),
            Operation::CreateTeam { slug, .. } => {
                if !self.has_team(slug).await? {
                    return Ok(None);
                }
                let history = platform.hub.team_history(slug.as_str()).await.map_err(hub)?;
                let note = mark(plan, index);
                history.iter().any(|v| v.note.as_deref() == Some(note.as_str())).then(|| Some(slug.to_string()))
            }
            Operation::DeleteTeam { team } => gone(self.has_team(team).await?),
            Operation::CreateWorkflow { slug, spec } => store
                .workflow_by_slug(tenant, slug)
                .await?
                .filter(|w| w.created_at >= since && w.draft == **spec)
                .map(|w| Some(w.slug.to_string())),
            Operation::WorkflowFromTemplate { template, slug: Some(slug) } => {
                let file = WorkflowService::template_file(template)?;
                store
                    .workflow_by_slug(tenant, slug)
                    .await?
                    .filter(|w| w.created_at >= since && w.draft == file.workflow)
                    .map(|w| Some(w.slug.to_string()))
            }
            Operation::DeleteWorkflow { workflow } => gone(store.workflow_by_slug(tenant, workflow).await?.is_some()),
            Operation::CreateProject { key, name, .. } => {
                let mut found = None;
                for archived in [false, true] {
                    let cards = platform.projects.stored_projects(archived).await?;
                    found = found.or_else(|| {
                        cards
                            .iter()
                            .find(|c| c.project.key == *key && c.project.created_at >= since)
                            .filter(|c| c.project.name == name.trim())
                            .map(|_| Some(key.to_string()))
                    });
                }
                found
            }
            Operation::CreateTask { project, title, description, .. } => {
                let (_, tasks) = platform.projects.stored_tasks(project).await?;
                // A task another step of the plan made is that step's.
                let taken = |key: &str| plan.steps.iter().any(|s| s.result.as_deref() == Some(key));
                tasks
                    .iter()
                    .filter(|t| t.created_at >= since && t.title == title.trim() && t.description == *description)
                    .map(|t| t.key.to_string())
                    .find(|key| !taken(key))
                    .map(Some)
            }
            Operation::MoveTask { task: TaskRef::Key(key), state } => {
                // The task may have moved on since, so it is its history that says.
                let events = platform.projects.history(&key.project, Some(key), RECENT).await?;
                events
                    .iter()
                    .any(|e| e.at >= since && matches!(&e.kind, ProjectEventKind::Moved { to, .. } if to == state))
                    .then(|| Some(key.to_string()))
            }
            Operation::CommentTask { task: TaskRef::Key(key), text } => {
                let events = platform.projects.history(&key.project, Some(key), RECENT).await?;
                events
                    .iter()
                    .any(|e| {
                        e.at >= since
                            && matches!(&e.kind, ProjectEventKind::Comment { text: said } if said == text.trim())
                    })
                    .then(|| Some(key.to_string()))
            }
            Operation::DeleteTask { task: TaskRef::Key(key) } => {
                let (_, tasks) = platform.projects.stored_tasks(&key.project).await?;
                gone(tasks.iter().any(|t| t.key == *key))
            }
            Operation::HireWorker { agent, .. } => platform
                .workforce
                .workers()
                .await?
                .iter()
                .any(|w| w.agent == *agent && w.hired_at >= since)
                .then(|| Some(agent.to_string())),
            Operation::AddServer { name: Some(name), .. } => platform
                .hub
                .servers()
                .await
                .map_err(hub)?
                .iter()
                .any(|s| s.name == *name && s.created_at >= since)
                .then(|| Some(name.clone())),
            Operation::RunAgent { .. } | Operation::RunTeam { .. } => {
                let key = run_key(plan, index);
                let filter =
                    ListFilter { since: Some(since), roots_only: true, limit: RECENT_RUNS, ..ListFilter::default() };
                let runs = platform.executions.list(tenant, &filter).await?;
                match runs.into_iter().find(|run| run.idempotency_key.as_deref() == Some(key.as_str())) {
                    Some(run) => {
                        if run.state == ExecutionState::Created && plan.status.is_running() {
                            platform.executions.start(tenant, run.id).await?;
                        }
                        Some(Some(run.id.to_string()))
                    }
                    None => None,
                }
            }
            Operation::UpdateAgent { agent: slug, .. } | Operation::UpdateTeam { team: slug, .. } => {
                platform.in_effect(operation).await?.then(|| Some(slug.to_string()))
            }
            Operation::UpdateWorkflow { workflow, .. } => {
                platform.in_effect(operation).await?.then(|| Some(workflow.to_string()))
            }
            Operation::UpdateProject { project, .. } => {
                platform.in_effect(operation).await?.then(|| Some(project.to_string()))
            }
            Operation::UpdateTask { task: TaskRef::Key(key), .. } => {
                platform.in_effect(operation).await?.then(|| Some(key.to_string()))
            }
            Operation::EditWorker { agent, .. } => {
                platform.in_effect(operation).await?.then(|| Some(agent.to_string()))
            }
            Operation::SetAllocationPolicy { .. } => {
                platform.in_effect(operation).await?.then(|| Some("the allocation policy".to_string()))
            }
            Operation::StartWork { title, .. } | Operation::DesignWork { title, .. } => {
                let filter = ranzip_core::WorkFilter {
                    conversation: Some(plan.conversation.clone()),
                    limit: Some(500),
                    ..ranzip_core::WorkFilter::default()
                };
                platform
                    .work
                    .list(&filter)
                    .await?
                    .into_iter()
                    .find(|w| w.plan == Some(plan.id) && w.title == title.trim())
                    .map(|w| Some(w.id.to_string()))
            }
            Operation::ExtendWork { work, envelope } => platform
                .work
                .get(*work)
                .await
                .ok()
                .filter(|w| w.envelope_hash == envelope.hash())
                .map(|_| Some(work.to_string())),
            // A request already on the record since the plan was approved is not asked twice.
            Operation::ReviseWork { work, request, .. } => platform
                .work
                .get(*work)
                .await
                .ok()
                .filter(|w| w.revisions.iter().any(|r| r.at >= since && r.request == request.trim()))
                .map(|_| Some(work.to_string())),
            Operation::StopWork { work } => platform
                .work
                .get(*work)
                .await
                .ok()
                .filter(|w| w.status == ranzip_core::WorkStatus::Stopped)
                .map(|_| Some(work.to_string())),
            // Nothing else can be told from what the person or a trigger did, so it is not claimed.
            _ => None,
        })
    }

    /// Whether the agent is here, and archived.
    async fn agent_card(&self, slug: &AgentSlug) -> Result<Option<bool>> {
        let cards = self.platform.hub.agent_cards(true).await.map_err(|e| Error::Storage(said(e)))?;
        Ok(cards.into_iter().find(|c| c.slug == slug.as_str()).map(|c| c.archived))
    }

    /// The files the person attached in this conversation, by the names a plan gives. A name the conversation does not have is
    /// refused: the model names files, it never supplies their text.
    async fn attachments(
        &self,
        conversation: &ConversationId,
        names: &[String],
    ) -> std::result::Result<Vec<ranzip_core::Attachment>, String> {
        if names.is_empty() {
            return Ok(Vec::new());
        }
        let filter = ListFilter {
            conversation: Some(conversation.clone()),
            roots_only: true,
            limit: 500,
            ..ListFilter::default()
        };
        let runs = self.platform.executions.list(&self.platform.tenant, &filter).await.map_err(said)?;
        let mut found = Vec::new();
        for name in names {
            // The newest file of that name: runs are listed newest first.
            let file = runs
                .iter()
                .flat_map(|run| run.request.attachments.iter())
                .find(|a| a.name == *name)
                .ok_or_else(|| format!("“{name}” was not attached in this conversation."))?;
            let mut file = file.clone();
            // A picture travels as its reference; the work puts the original file in docs/sources, so the bytes are read back from the store.
            if let (Some(image), None) = (&file.image, &file.image_data) {
                let stored = self.platform.executions.image(&self.platform.tenant, &image.hash).await.map_err(said)?;
                let image = stored
                    .and_then(|s| s.verified().ok())
                    .ok_or_else(|| format!("The picture “{name}” is no longer kept. Attach it again."))?;
                file.image_data = Some(std::sync::Arc::new(image.bytes().to_vec()));
            }
            found.push(file);
        }
        Ok(found)
    }

    async fn has_team(&self, slug: &AgentSlug) -> Result<bool> {
        let teams = self.platform.hub.teams().await.map_err(|e| Error::Storage(said(e)))?;
        Ok(teams.iter().any(|card| card.team.slug == *slug))
    }

    /// Do one step, through the service a screen would use.
    async fn perform(&self, plan: &Plan, index: usize, operation: &Operation) -> Outcome {
        let platform = &self.platform;
        let hub = &platform.hub;
        let flows = &platform.workflows;
        let projects = &platform.projects;
        let step = plan.steps.get(index).ok_or("The plan has no such step.")?;
        let by = answered_by(plan, step);
        let note = mark(plan, index);
        let made = |name: &dyn std::fmt::Display| Ok(Some(name.to_string()));
        match operation {
            Operation::CreateAgent { slug, .. } => {
                let spec = shape::new_agent(operation, "default").ok_or("The step names no agent.")?;
                hub.create_agent(spec, Some(note)).await.map_err(said)?;
                made(slug)
            }
            Operation::AgentFromTemplate { template, slug } => {
                let rename = slug.as_ref().map(AgentSlug::as_str);
                let installed = hub.add_template_new(template, rename, &note).await.map_err(said)?;
                made(&installed.imported.agent.slug)
            }
            Operation::UpdateAgent { agent, .. } => {
                let (_, version) = hub.agent(agent.as_str()).await.map_err(said)?;
                let mut spec = version.spec;
                shape::change_agent(&mut spec, operation);
                spec.validate().map_err(said)?;
                hub.save_spec(spec, Some(note)).await.map_err(said)?;
                made(agent)
            }
            Operation::ArchiveAgent { agent } => {
                hub.archive_agent(agent.as_str(), true).await.map_err(said)?;
                made(agent)
            }
            Operation::DeleteAgent { agent } => {
                hub.delete_archived_agent(agent.as_str()).await.map_err(said)?;
                made(agent)
            }
            Operation::CreateTeam { slug, .. } => {
                let team = shape::new_team(operation, &platform.tenant, self.now()).ok_or("The step names no team.")?;
                hub.create_team(team, &note).await.map_err(said)?;
                made(slug)
            }
            Operation::UpdateTeam { team, .. } => {
                let mut next = hub.team(team.as_str()).await.map_err(said)?.team;
                shape::change_team(&mut next, operation);
                hub.save_team_noting(next, Some(note)).await.map_err(said)?;
                made(team)
            }
            Operation::DeleteTeam { team } => {
                hub.remove_team(team.as_str()).await.map_err(said)?;
                made(team)
            }
            Operation::CreateWorkflow { slug, spec } => {
                flows.create(slug.clone(), (**spec).clone()).await.map_err(said)?;
                made(slug)
            }
            Operation::WorkflowFromTemplate { template, slug } => {
                let file = WorkflowService::template_file(template).map_err(said)?;
                let slug = slug.clone().unwrap_or(file.slug);
                flows.create(slug.clone(), file.workflow).await.map_err(said)?;
                made(&slug)
            }
            Operation::UpdateWorkflow { workflow, spec } => {
                let id = flows.find(workflow.as_str()).await.map_err(said)?.id;
                flows.save_draft(id, (**spec).clone()).await.map_err(said)?;
                made(workflow)
            }
            Operation::PublishWorkflow { workflow, note } => {
                let found = flows.find(workflow.as_str()).await.map_err(said)?;
                if step.against.is_some() && step.against != Some(shape::publish_mark(&found.draft, found.enabled)) {
                    return Err(CHANGED.to_string());
                }
                let confirm = if flows.to_confirm(found.id).await.map_err(said)?.is_empty() {
                    None
                } else {
                    // Such a step is sensitive, so it was answered on its own; its yes covers the draft read here only.
                    let by = step.decided_by.clone().ok_or("Steps that act without asking need your own yes.")?;
                    Some(ranzip_core::Confirm { by, only: Some(found.draft.hash()) })
                };
                flows.publish(found.id, note.clone(), confirm).await.map_err(said)?;
                made(workflow)
            }
            Operation::EnableWorkflow { workflow, enabled } => {
                let id = flows.find(workflow.as_str()).await.map_err(said)?.id;
                flows.set_enabled(id, *enabled).await.map_err(said)?;
                made(workflow)
            }
            Operation::DeleteWorkflow { workflow } => {
                let id = flows.find(workflow.as_str()).await.map_err(said)?.id;
                if flows.remove(id).await.map_err(said)?.kept.is_some() {
                    return Err(format!("{workflow} was not deleted: something it ran has not finished."));
                }
                made(workflow)
            }
            Operation::CreateProject { key, name, description, manager, due } => {
                let new = NewProject {
                    key: key.clone(),
                    name: name.clone(),
                    description: description.clone(),
                    manager: manager.clone(),
                    start: None,
                    due: due.clone(),
                    cost_limit_micros: None,
                };
                projects.create_project(new, None).await.map_err(said)?;
                made(key)
            }
            Operation::UpdateProject { project, .. } => {
                let mut fields = ProjectFields::of(&projects.project(project).await.map_err(said)?);
                shape::change_project(&mut fields, operation);
                projects.update_project(project, fields, None).await.map_err(said)?;
                made(project)
            }
            Operation::CreateTask { project, title, description, priority, assignee, start, due, depends_on } => {
                let new = NewTask {
                    title: title.clone(),
                    description: description.clone(),
                    priority: priority.unwrap_or_default(),
                    assignee: assignee.clone(),
                    start: start.clone(),
                    due: due.clone(),
                    depends_on: keys(plan, depends_on)?,
                    ..NewTask::default()
                };
                made(&projects.add_task(project, new, None).await.map_err(said)?.key)
            }
            Operation::UpdateTask { task, depends_on, .. } => {
                let key = key_of(plan, task)?;
                let mut fields = TaskFields::of(&projects.task(&key).await.map_err(said)?.task.task);
                let waits_for = depends_on.as_ref().map(|d| keys(plan, d)).transpose()?;
                shape::change_task(&mut fields, operation, waits_for);
                projects.update_task(&key, fields, None).await.map_err(said)?;
                made(&key)
            }
            Operation::MoveTask { task, state } => {
                let key = key_of(plan, task)?;
                let to = Move { to: Some(*state), approved_by: Some(by), ..Move::default() };
                projects.move_task(&key, to, None).await.map_err(said)?;
                made(&key)
            }
            Operation::CommentTask { task, text } => {
                let key = key_of(plan, task)?;
                projects.comment(&key, text, None).await.map_err(said)?;
                made(&key)
            }
            Operation::DeleteTask { task } => {
                let key = key_of(plan, task)?;
                projects.remove_task(&key).await.map_err(said)?;
                made(&key)
            }
            Operation::HireWorker {
                agent,
                kind,
                role,
                department,
                reports_to,
                manager,
                autonomy,
                weekly_budget_micros,
                still_ask,
            } => {
                let new = NewWorker {
                    agent: agent.clone(),
                    kind: *kind,
                    role: role.clone(),
                    department: department.clone(),
                    reports_to: reports_to.clone(),
                    manager: *manager,
                    autonomy: Some(*autonomy),
                    weekly_budget_micros: *weekly_budget_micros,
                    task_time_ms: None,
                    still_ask: still_ask.clone(),
                    rank: None,
                    class: None,
                    model: None,
                };
                platform.workforce.hire(new, &by).await.map_err(said)?;
                made(agent)
            }
            Operation::EditWorker { agent, .. } => {
                let mut fields = WorkerFields::of(&platform.workforce.worker(agent).await.map_err(said)?);
                shape::change_worker(&mut fields, operation);
                platform.workforce.edit(agent, fields, &by).await.map_err(said)?;
                made(agent)
            }
            Operation::SetAllocationPolicy { .. } => {
                platform
                    .workforce
                    .change_allocation(|policy| shape::change_policy(policy, operation), &by)
                    .await
                    .map_err(said)?;
                made(&"the allocation policy")
            }
            Operation::AddServer { catalogue, name } => {
                let (server, _) =
                    hub.add_from_catalog(catalogue, name.as_deref(), &HashMap::new()).await.map_err(said)?;
                made(&server.name)
            }
            Operation::Remember { content, subject, kind, agent } => {
                let scope = match agent {
                    Some(agent) => Scope::Agent(hub.agent(agent.as_str()).await.map_err(said)?.0.id),
                    None => Scope::Global,
                };
                let new = NewMemory {
                    scope,
                    kind: *kind,
                    subject: subject.clone(),
                    content: content.clone(),
                    valid_until: None,
                    origin: MemoryOrigin::User { name: by },
                    replaces: Vec::new(),
                };
                let kept = self.memory.remember(&platform.tenant, new, self.now()).await.map_err(said)?;
                made(&kept.item().id)
            }
            Operation::RunAgent { agent, prompt } => {
                let ask = self.ask(plan, index, prompt);
                let new = hub.prepare_agent_run(agent.as_str(), None, ask, &*platform.resolver).await.map_err(said)?;
                self.start(new).await
            }
            Operation::RunTeam { team, prompt } => {
                let ask = self.ask(plan, index, prompt);
                let new = hub.prepare_team_run(team.as_str(), ask, &*platform.resolver).await.map_err(said)?;
                self.start(new).await
            }
            Operation::RunWorkflow { workflow, input } => {
                let id = flows.find(workflow.as_str()).await.map_err(said)?.id;
                let run = self.flows.start(StartRequest::manual(id, payload(input))).await.map_err(said)?;
                made(&run.id)
            }
            Operation::DesignWork {
                brief,
                title,
                goal,
                criteria,
                kind,
                repository,
                new_repository,
                sources,
                envelope,
                structure,
                allowance,
            } => {
                if let Some(allowance) = allowance {
                    platform.work.save_allowance_if_none(allowance).await.map_err(said)?;
                }
                // The agents of the design (the writers and the architects its size calls for), and the ready-made agents the build
                // names, are installed now when the person does not have them, and said on the card. An archived one is refused:
                // bringing it back is the person's choice.
                let architects = ranzip_core::architects_for(&brief.cleaned());
                let design = ranzip_core::design::design_agents(&architects);
                for agent in design.into_iter().chain(envelope.agents.iter().cloned()) {
                    let slug = AgentSlug::new(&agent).map_err(said)?;
                    match self.agent_card(&slug).await.map_err(said)? {
                        Some(false) => {}
                        Some(true) => {
                            return Err(format!(
                                "the agent {agent} is archived: bring it back in Agents, then approve again."
                            ));
                        }
                        None if ranzip_agents::starters::get(&agent).is_some() => {
                            hub.add_template_new(&agent, None, &note).await.map_err(said)?;
                        }
                        None => return Err(format!("there is no agent called {agent}.")),
                    }
                }
                let sources = self.attachments(&plan.conversation, sources).await?;
                let work = platform
                    .work
                    .create(ranzip_work::CreateWork {
                        title: title.clone(),
                        goal: goal.clone(),
                        criteria: criteria.clone(),
                        kind: *kind,
                        conversation: Some(plan.conversation.clone()),
                        plan: Some(plan.id),
                        envelope: envelope.clone(),
                        approved_by: by,
                        repository: repository.as_ref().map(std::path::PathBuf::from),
                        structure: structure.clone(),
                        design: Some(ranzip_work::DesignStart {
                            brief: brief.cleaned(),
                            sources,
                            new_repository: *new_repository,
                            project: None,
                        }),
                    })
                    .await
                    .map_err(said)?;
                platform.work.start_round(work.id).await.map_err(said)?;
                made(&work.id)
            }
            Operation::StartWork {
                title, goal, criteria, kind, repository, envelope, structure, allowance, ..
            } => {
                // The approval of the plan covered the ceiling it carried: it is saved now, before the work is held to it.
                if let Some(allowance) = allowance {
                    platform.work.save_allowance_if_none(allowance).await.map_err(said)?;
                }
                let work = platform
                    .work
                    .create(ranzip_work::CreateWork {
                        title: title.clone(),
                        goal: goal.clone(),
                        criteria: criteria.clone(),
                        kind: *kind,
                        conversation: Some(plan.conversation.clone()),
                        plan: Some(plan.id),
                        envelope: envelope.clone(),
                        approved_by: by,
                        repository: repository.as_ref().map(std::path::PathBuf::from),
                        structure: structure.clone(),
                        design: None,
                    })
                    .await
                    .map_err(said)?;
                platform.work.start_round(work.id).await.map_err(said)?;
                made(&work.id)
            }
            Operation::ContinueWork { work } => {
                platform.work.resume(*work).await.map_err(said)?;
                made(work)
            }
            Operation::ExtendWork { work, envelope } => {
                platform.work.extend(*work, envelope.clone(), &by).await.map_err(said)?;
                made(work)
            }
            Operation::StopWork { work } => {
                platform.work.stop(*work).await.map_err(said)?;
                made(work)
            }
            Operation::ReviseWork { work, request, envelope } => {
                // The envelope is checked before anything changes, so a refused one does not leave a request recorded without it.
                if let Some(envelope) = envelope {
                    platform.work.check_build(envelope).map_err(said)?;
                }
                platform.work.revise(*work, request, &by).await.map_err(said)?;
                if let Some(envelope) = envelope {
                    platform.work.revise_build(*work, envelope, &by).await.map_err(said)?;
                }
                made(work)
            }
            Operation::NeedsYou { .. } => Err("Only you can do this step.".to_string()),
        }
    }

    /// What a run a step starts is asked.
    fn ask(&self, plan: &Plan, index: usize, prompt: &str) -> AgentAsk {
        AgentAsk {
            prompt: prompt.to_string(),
            idempotency_key: Some(run_key(plan, index)),
            metadata: BTreeMap::from([("plan".to_string(), plan.id.to_string())]),
            ..AgentAsk::default()
        }
    }

    async fn start(&self, new: NewExecution) -> Outcome {
        let executions = &self.platform.executions;
        let run = executions.create(new).await.map_err(said)?;
        if run.state == ExecutionState::Created {
            executions.start(&self.platform.tenant, run.id).await.map_err(said)?;
        }
        Ok(Some(run.id.to_string()))
    }
}
