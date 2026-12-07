//! What a screen or a command asks of workflows: the list with its health, the figures, files, an outline to compare versions
//! with, the starters, and a check that names what a workflow needs and the computer does not have yet.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::launcher::TaskDesk;
use ranzip_core::{
    AgentSlug, AgentStore, Clock, Confirm, ConnectionKind, Error, IntegrationStore, PeriodBudget, Result, RunState,
    Service, StepKind, TaskOn, TemplateWords, TenantId, Timestamp, WaitKind, Workflow, WorkflowErase, WorkflowId,
    WorkflowRun, WorkflowRunId, WorkflowSlug, WorkflowSpec, WorkflowStore, WorkflowVersion,
};
use ranzip_hub::Hub;
use serde::{Deserialize, Serialize};
use similar::{ChangeTag, TextDiff};

/// The format name written in every file.
pub const FORMAT: &str = "workflow/1";
/// Runs shown as bars in the list.
pub const BARS: usize = 14;

/// A workflow as a file: `<slug>.workflow.json`. Strict about unknown keys, and written the same way every time.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WorkflowFile {
    /// The format and its version.
    pub ranzip: String,
    /// The workflow's short name.
    pub slug: WorkflowSlug,
    /// The version the file was exported from, for information.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<u32>,
    /// The definition.
    pub workflow: WorkflowSpec,
}

impl WorkflowFile {
    /// Read a file.
    pub fn parse(text: &str) -> Result<Self> {
        let file: WorkflowFile =
            serde_json::from_str(text).map_err(|e| Error::InvalidInput(format!("This is not a workflow file: {e}")))?;
        if file.ranzip != FORMAT {
            return Err(Error::InvalidInput(format!(
                "This file is “{}”; this version of Ranzip reads “{FORMAT}”.",
                file.ranzip
            )));
        }
        Ok(file)
    }

    /// Write a file.
    pub fn render(&self) -> String {
        let mut text = serde_json::to_string_pretty(self).unwrap_or_default();
        text.push('\n');
        text
    }
}

/// A trigger as the list shows it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct TriggerInfo {
    /// The step.
    pub step: String,
    /// `schedule`, `webhook`, `event`, `after_workflow` or `manual`.
    pub kind: &'static str,
    /// The chip's text.
    pub label: String,
}

/// One bar of the last runs.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Bar {
    /// The run.
    pub run: WorkflowRunIdText,
    /// Where it ended, or is.
    pub state: RunState,
    /// Whether it waited for a person at some point.
    pub waited: bool,
    /// How long it took, or has taken so far, in milliseconds. The bar's height.
    pub ms: u64,
}

/// A run id as text, so the interface does not need the id type.
pub type WorkflowRunIdText = String;

/// How a workflow is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum Health {
    /// Switched off.
    Paused,
    /// Runs are waiting for a person.
    Waiting {
        /// How many.
        count: u32,
    },
    /// Some of the last runs failed.
    Failed {
        /// How many of them.
        count: u32,
    },
    /// Nothing wrong.
    Healthy,
}

/// The health of a workflow from whether it is on and how its last runs ended.
pub fn health(enabled: bool, waiting: u32, recent: &[RunState]) -> Health {
    if !enabled {
        return Health::Paused;
    }
    if waiting > 0 {
        return Health::Waiting { count: waiting };
    }
    let failed = recent.iter().filter(|s| **s == RunState::Failed).count() as u32;
    if failed > 0 { Health::Failed { count: failed } } else { Health::Healthy }
}

/// One row of the workflows list.
#[derive(Clone, Debug, Serialize)]
pub struct Card {
    /// The workflow.
    pub workflow: Workflow,
    /// What starts it, from the live version (or the draft before the first publish).
    pub triggers: Vec<TriggerInfo>,
    /// The last runs, oldest first.
    pub bars: Vec<Bar>,
    /// How it is doing.
    pub health: Health,
    /// Whether the draft differs from the live version.
    pub unpublished_changes: bool,
    /// Fires missed while nothing was running, over all its schedules.
    pub missed: u32,
}

/// The four figures above the list.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Figures {
    /// Workflows that are on.
    pub active: u32,
    /// Workflows that are off.
    pub paused: u32,
    /// Runs started in the last seven days.
    pub runs_week: u32,
    /// Of the runs that ended in the last seven days, the share that finished well (0 to 100), when any ended.
    pub finished_percent: Option<f64>,
    /// Runs stopped for a person.
    pub waiting: u32,
    /// How long the oldest of them has waited, in milliseconds.
    pub oldest_wait_ms: Option<u64>,
    /// Minutes of work saved by the runs that finished in the last seven days, when at least one workflow says how much a run
    /// saves. None means "nobody said", never zero.
    pub saved_minutes: Option<u64>,
}

/// What a workflow needs that this computer does not have.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Missing {
    /// The step.
    pub step: String,
    /// `agent`, `team` or `connection`.
    pub kind: &'static str,
    /// Its name, or what kind of connection.
    pub name: String,
}

/// A starter.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Template {
    /// Its id, and the name of the workflow it makes.
    pub id: String,
    /// What people read.
    pub name: String,
    /// What it does.
    pub description: String,
    /// Its group.
    pub group: String,
    /// The trigger chips.
    pub triggers: Vec<String>,
    /// How many steps.
    pub steps: usize,
}

const TEMPLATES: [(&str, &str); 3] = [
    ("daily-digest", include_str!("../starters/daily-digest.workflow.json")),
    ("incident-triage", include_str!("../starters/incident-triage.workflow.json")),
    ("weekly-report", include_str!("../starters/weekly-report.workflow.json")),
];

/// One line of a comparison.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct DiffLine {
    /// `same`, `added` or `removed`.
    pub kind: &'static str,
    /// The line.
    pub text: String,
}

/// What an import did.
#[derive(Clone, Debug, Serialize)]
pub struct Imported {
    /// The workflow.
    pub workflow: Workflow,
    /// Whether it did not exist before.
    pub created: bool,
    /// Whether the draft changed.
    pub changed: bool,
}

/// Everything the interfaces ask of workflows that does not need a running engine, over the store and the hub.
#[derive(Clone)]
pub struct WorkflowService {
    store: Arc<dyn WorkflowStore>,
    hub: Arc<Hub>,
    tenant: TenantId,
    clock: Arc<dyn Clock>,
    tasks: Option<Arc<dyn TaskDesk>>,
}

impl WorkflowService {
    /// A service for one tenant.
    pub fn new(store: Arc<dyn WorkflowStore>, tenant: TenantId, hub: Arc<Hub>, clock: Arc<dyn Clock>) -> Self {
        Self { store, tenant, hub, clock, tasks: None }
    }

    /// Where the projects that steps name are looked up.
    pub fn with_tasks(mut self, tasks: Arc<dyn TaskDesk>) -> Self {
        self.tasks = Some(tasks);
        self
    }

    /// What the period of `budget` that holds now has spent or holds for working runs.
    pub async fn period_spent(&self, id: WorkflowId, budget: PeriodBudget) -> Result<u64> {
        let since = crate::schedule::period_start(budget.period, self.clock.now()).map_err(Error::InvalidInput)?;
        Ok(crate::engine::committed(&self.store.runs_since(&self.tenant, id, since).await?))
    }

    /// The store.
    pub fn store(&self) -> &Arc<dyn WorkflowStore> {
        &self.store
    }

    /// The tenant.
    pub fn tenant(&self) -> &TenantId {
        &self.tenant
    }

    /// A workflow by id or name.
    pub async fn find(&self, key: &str) -> Result<Workflow> {
        if let Ok(id) = key.parse::<WorkflowId>()
            && let Some(found) = self.store.workflow(&self.tenant, id).await?
        {
            return Ok(found);
        }
        let slug = WorkflowSlug::new(key).map_err(Error::InvalidInput)?;
        self.store.workflow_by_slug(&self.tenant, &slug).await?.ok_or_else(|| {
            Error::Missing(format!("There is no workflow called {key}. `ranzip workflow list` shows them."))
        })
    }

    // -----------------------------------------------------------------------------------------------------------------
    // The list

    /// Every workflow as a row of the list.
    pub async fn cards(&self) -> Result<Vec<Card>> {
        let workflows = self.store.workflows(&self.tenant).await?;
        let now = self.clock.now();
        let triggers = self.store.trigger_states(&self.tenant).await?;
        let all_runs = self.store.runs(&self.tenant, None, 1000).await?;
        let waiting = self.waiting_by_workflow(&all_runs);
        let mut cards = Vec::new();
        for workflow in workflows {
            let live = match workflow.live_version {
                Some(v) => self.store.version(&self.tenant, workflow.id, v).await?,
                None => None,
            };
            let spec = live.as_ref().map(|v| &v.spec).unwrap_or(&workflow.draft);
            let mut recent: Vec<&WorkflowRun> =
                all_runs.iter().filter(|r| r.workflow == workflow.id && !r.test).take(BARS).collect();
            recent.reverse();
            let states: Vec<RunState> = recent.iter().map(|r| r.state).collect();
            let missed = triggers.iter().filter(|t| t.workflow == workflow.id).map(|t| t.missed).sum();
            cards.push(Card {
                triggers: trigger_infos(spec),
                bars: recent
                    .iter()
                    .map(|r| Bar {
                        run: r.id.to_string(),
                        state: r.state,
                        waited: r.steps.values().any(|s| s.wait.is_some()),
                        ms: r.finished_at.unwrap_or(now).since(r.started_at),
                    })
                    .collect(),
                health: health(workflow.enabled, waiting.get(&workflow.id).copied().unwrap_or(0), &states),
                unpublished_changes: live.as_ref().is_none_or(|v| v.hash != workflow.draft.hash()),
                missed,
                workflow,
            });
        }
        Ok(cards)
    }

    fn waiting_by_workflow(&self, runs: &[WorkflowRun]) -> BTreeMap<WorkflowId, u32> {
        let mut out = BTreeMap::new();
        for run in runs.iter().filter(|r| r.state == RunState::Waiting) {
            *out.entry(run.workflow).or_default() += 1;
        }
        out
    }

    /// The figures above the list.
    pub async fn figures(&self) -> Result<Figures> {
        let now = self.clock.now();
        let week_ago = Timestamp(now.millis() - 7 * 24 * 3600 * 1000);
        let workflows = self.store.workflows(&self.tenant).await?;
        let runs = self.store.runs(&self.tenant, None, 1000).await?;
        let this_week: Vec<&WorkflowRun> = runs.iter().filter(|r| r.started_at >= week_ago && !r.test).collect();
        let ended: Vec<&&WorkflowRun> =
            this_week.iter().filter(|r| matches!(r.state, RunState::Completed | RunState::Failed)).collect();
        let finished = ended.iter().filter(|r| r.state == RunState::Completed).count();
        let waiting: Vec<&WorkflowRun> = runs.iter().filter(|r| r.state == RunState::Waiting).collect();
        let saves = |r: &&&WorkflowRun| r.spec.saves_minutes.map(u64::from);
        let saved_minutes = {
            let sums: Vec<u64> = ended.iter().filter(|r| r.state == RunState::Completed).filter_map(saves).collect();
            (!sums.is_empty()).then(|| sums.iter().sum())
        };
        let mut oldest = None;
        for run in &waiting {
            for wait in self.store.waits_of(&self.tenant, run.id).await? {
                if wait.status == ranzip_core::WaitStatus::Pending {
                    let age = now.since(wait.created_at);
                    oldest = Some(oldest.map_or(age, |o: u64| o.max(age)));
                }
            }
        }
        Ok(Figures {
            active: workflows.iter().filter(|w| w.enabled).count() as u32,
            paused: workflows.iter().filter(|w| !w.enabled).count() as u32,
            runs_week: this_week.len() as u32,
            finished_percent: (!ended.is_empty())
                .then(|| (finished as f64 / ended.len() as f64 * 1000.0).round() / 10.0),
            waiting: waiting.len() as u32,
            oldest_wait_ms: oldest,
            saved_minutes,
        })
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Editing

    /// Make a workflow. The draft is checked completely first.
    pub async fn create(&self, slug: WorkflowSlug, draft: WorkflowSpec) -> Result<Workflow> {
        crate::check::validate(&draft).map_err(Error::InvalidInput)?;
        self.store.create_workflow(&self.tenant, slug, draft, self.clock.now()).await
    }

    /// Replace the draft. Triggers that changed lose their schedule state, so the next fire is computed from the new settings.
    pub async fn save_draft(&self, id: WorkflowId, draft: WorkflowSpec) -> Result<Workflow> {
        crate::check::validate(&draft).map_err(Error::InvalidInput)?;
        self.store.save_draft(&self.tenant, id, draft, self.clock.now()).await
    }

    /// Publish the draft as the next version.
    pub async fn publish(
        &self,
        id: WorkflowId,
        note: Option<String>,
        confirm: Option<Confirm>,
    ) -> Result<(WorkflowVersion, bool)> {
        let workflow =
            self.store.workflow(&self.tenant, id).await?.ok_or_else(|| Error::Missing(format!("workflow {id}")))?;
        crate::check::validate(&workflow.draft).map_err(Error::InvalidInput)?;
        self.refuse_cycles(&workflow.slug, &workflow.draft).await?;
        let published = self.store.publish(&self.tenant, id, note, confirm, self.clock.now()).await?;
        if published.1 {
            // Schedules are computed again from the new settings.
            self.store.clear_trigger_states(&self.tenant, id).await?;
        }
        Ok(published)
    }

    /// Refuse a definition whose workflow steps lead back to itself through the published versions of the others. The run-time
    /// chain limit is the backstop for what changes later.
    async fn refuse_cycles(&self, own: &WorkflowSlug, spec: &WorkflowSpec) -> Result<()> {
        let targets = |spec: &WorkflowSpec| -> Vec<WorkflowSlug> {
            spec.steps
                .iter()
                .filter_map(|s| match &s.kind {
                    StepKind::Workflow { workflow, .. } => Some(workflow.clone()),
                    _ => None,
                })
                .collect()
        };
        let mut pending = targets(spec);
        let mut seen = std::collections::BTreeSet::new();
        while let Some(next) = pending.pop() {
            if next == *own {
                return Err(Error::InvalidInput(format!(
                    "{own} would run itself, directly or through another workflow."
                )));
            }
            if !seen.insert(next.to_string()) {
                continue;
            }
            let Some(found) = self.store.workflow_by_slug(&self.tenant, &next).await? else { continue };
            if let Some(live) = found.live_version
                && let Some(version) = self.store.version(&self.tenant, found.id, live).await?
            {
                pending.extend(targets(&version.spec));
            }
        }
        Ok(())
    }

    /// Publish an old version again as a new one.
    pub async fn rollback(&self, id: WorkflowId, to: u32, confirm: Option<Confirm>) -> Result<WorkflowVersion> {
        let version = self.store.rollback(&self.tenant, id, to, confirm, self.clock.now()).await?;
        self.store.clear_trigger_states(&self.tenant, id).await?;
        Ok(version)
    }

    /// Turn triggers on or off.
    pub async fn set_enabled(&self, id: WorkflowId, enabled: bool) -> Result<()> {
        self.store.set_enabled(&self.tenant, id, enabled, self.clock.now()).await?;
        if enabled {
            self.forget_task_cursors(id).await?;
        }
        self.store.clear_trigger_states(&self.tenant, id).await
    }

    /// Task triggers of a workflow turned on again start from now: what happened while it was off is history.
    async fn forget_task_cursors(&self, id: WorkflowId) -> Result<()> {
        let Some(workflow) = self.store.workflow(&self.tenant, id).await? else { return Ok(()) };
        let Some(live) = workflow.live_version else { return Ok(()) };
        let Some(version) = self.store.version(&self.tenant, id, live).await? else { return Ok(()) };
        for trigger in version.spec.triggers().filter(|t| matches!(t.kind, StepKind::TaskChanged { .. })) {
            self.store.set_meta(&self.tenant, &crate::host::task_cursor_key(id, &trigger.id), "").await?;
        }
        Ok(())
    }

    /// What deleting a workflow would take and who names it.
    pub async fn uses(&self, id: WorkflowId) -> Result<WorkflowUses> {
        let found =
            self.store.workflow(&self.tenant, id).await?.ok_or_else(|| Error::Missing(format!("workflow {id}")))?;
        let runs = self.store.runs(&self.tenant, Some(id), 1000).await?;
        let names = |spec: &WorkflowSpec| {
            spec.steps.iter().any(|s| match &s.kind {
                StepKind::Workflow { workflow, .. } | StepKind::AfterWorkflow { workflow, .. } => {
                    *workflow == found.slug
                }
                _ => false,
            })
        };
        let mut used_by = Vec::new();
        for other in self.store.workflows(&self.tenant).await?.into_iter().filter(|w| w.id != id) {
            let live = match other.live_version {
                Some(v) => self.store.version(&self.tenant, other.id, v).await?,
                None => None,
            };
            if names(&other.draft) || live.is_some_and(|v| names(&v.spec)) {
                used_by.push(other.slug.to_string());
            }
        }
        Ok(WorkflowUses {
            runs: runs.len() as u32,
            active: runs.iter().filter(|r| !r.state.is_final()).count() as u32,
            used_by,
        })
    }

    /// Delete a workflow with its runs. Nothing goes while one of them is still going.
    pub async fn remove(&self, id: WorkflowId) -> Result<WorkflowErase> {
        self.store.remove_workflow(&self.tenant, id).await
    }

    /// Delete one finished run, keeping what its budget is made of.
    pub async fn delete_run(&self, id: WorkflowRunId) -> Result<WorkflowErase> {
        self.store.erase_run(&self.tenant, id).await
    }

    /// The unattended steps a person is asked to confirm before the draft is published, minus the ones already confirmed.
    pub async fn to_confirm(&self, id: WorkflowId) -> Result<Vec<String>> {
        let workflow =
            self.store.workflow(&self.tenant, id).await?.ok_or_else(|| Error::Missing(format!("workflow {id}")))?;
        let kept: Vec<(String, String)> = match workflow.live_version {
            Some(v) => self
                .store
                .version(&self.tenant, id, v)
                .await?
                .map(|v| v.confirmations.into_iter().map(|c| (c.step, c.hash)).collect())
                .unwrap_or_default(),
            None => Vec::new(),
        };
        Ok(workflow
            .draft
            .unattended()
            .into_iter()
            .filter(|s| !kept.iter().any(|(step, hash)| *step == s.id && *hash == s.hash()))
            .map(|s| s.id.clone())
            .collect())
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Files, comparison, starters

    /// A workflow as a file: the draft, or a published version.
    pub async fn export(&self, id: WorkflowId, version: Option<u32>) -> Result<String> {
        let workflow =
            self.store.workflow(&self.tenant, id).await?.ok_or_else(|| Error::Missing(format!("workflow {id}")))?;
        let (spec, number) = match version {
            Some(v) => {
                let found = self
                    .store
                    .version(&self.tenant, id, v)
                    .await?
                    .ok_or_else(|| Error::Missing(format!("version {v} of {}", workflow.slug)))?;
                (found.spec, Some(v))
            }
            None => (workflow.draft.clone(), None),
        };
        Ok(WorkflowFile { ranzip: FORMAT.into(), slug: workflow.slug, version: number, workflow: spec }.render())
    }

    /// Read a file into the draft of the workflow it names, making the workflow when it is new. Nothing is published.
    pub async fn import(&self, text: &str) -> Result<Imported> {
        let file = WorkflowFile::parse(text)?;
        crate::check::validate(&file.workflow).map_err(Error::InvalidInput)?;
        match self.store.workflow_by_slug(&self.tenant, &file.slug).await? {
            None => {
                let workflow = self.create(file.slug, file.workflow).await?;
                Ok(Imported { workflow, created: true, changed: true })
            }
            Some(existing) => {
                let changed = existing.draft.hash() != file.workflow.hash();
                let workflow = if changed { self.save_draft(existing.id, file.workflow).await? } else { existing };
                Ok(Imported { workflow, created: false, changed })
            }
        }
    }

    /// A readable account of a definition, one fact per line, so a comparison of two versions shows what changed. Where steps
    /// sit on the canvas is left out.
    pub fn outline(spec: &WorkflowSpec) -> String {
        outline(spec)
    }

    /// The lines that differ between two definitions.
    pub fn diff(old: &WorkflowSpec, new: &WorkflowSpec) -> Vec<DiffLine> {
        let (a, b) = (outline(old), outline(new));
        TextDiff::from_lines(&a, &b)
            .iter_all_changes()
            .map(|change| DiffLine {
                kind: match change.tag() {
                    ChangeTag::Equal => "same",
                    ChangeTag::Insert => "added",
                    ChangeTag::Delete => "removed",
                },
                text: change.value().trim_end_matches('\n').to_string(),
            })
            .collect()
    }

    /// The starters.
    pub fn templates() -> Vec<Template> {
        TEMPLATES
            .iter()
            .filter_map(|(id, text)| {
                let file = WorkflowFile::parse(text).ok()?;
                Some(Template {
                    id: (*id).to_string(),
                    name: file.workflow.name.clone(),
                    description: file.workflow.description.clone(),
                    group: file.workflow.group.clone(),
                    triggers: file.workflow.triggers().filter_map(|s| s.kind.trigger_label()).collect(),
                    steps: file.workflow.steps.len(),
                })
            })
            .collect()
    }

    /// Make a workflow from a starter: a draft that is off, for the person to read and publish.
    pub async fn add_template(&self, id: &str) -> Result<Workflow> {
        self.add_template_as(id, &TemplateWords::default()).await
    }

    /// The file of a starter.
    pub fn template_file(id: &str) -> Result<WorkflowFile> {
        let (_, text) = TEMPLATES.iter().find(|(name, _)| *name == id).ok_or_else(|| {
            Error::Missing(format!("There is no starter called {id}. `ranzip workflow templates` lists them."))
        })?;
        WorkflowFile::parse(text)
    }

    /// [`add_template`](Self::add_template), calling the workflow what the person's language calls it.
    pub async fn add_template_as(&self, id: &str, words: &TemplateWords) -> Result<Workflow> {
        let mut file = Self::template_file(id)?;
        words.apply(&mut file.workflow.name, &mut file.workflow.description);
        self.create(file.slug, file.workflow).await
    }

    // -----------------------------------------------------------------------------------------------------------------
    // What is missing

    /// What the workflow names that does not exist here: agents, teams, and a chat connection for each message.
    pub async fn missing(&self, spec: &WorkflowSpec) -> Result<Vec<Missing>> {
        let connections = self.hub.store.connections(&self.tenant).await?;
        let mut out = Vec::new();
        let gone_agent = |slug: &AgentSlug| {
            let agents = self.hub.agents.clone();
            let tenant = self.tenant.clone();
            let slug = slug.clone();
            async move { Ok::<bool, Error>(agents.agent_by_slug(&tenant, &slug).await?.is_none()) }
        };
        for step in &spec.steps {
            match &step.kind {
                StepKind::Agent { agent, .. } | StepKind::Loop { agent, .. } if gone_agent(agent).await? => {
                    out.push(Missing { step: step.id.clone(), kind: "agent", name: agent.to_string() });
                }
                StepKind::Team { team, .. } => {
                    if self.hub.agents.team(&self.tenant, team).await?.is_none() {
                        out.push(Missing { step: step.id.clone(), kind: "team", name: team.to_string() });
                    }
                }
                StepKind::Task { project, .. } | StepKind::TaskChanged { project, .. } => {
                    if let Some(tasks) = &self.tasks
                        && !tasks.exists(project).await
                    {
                        out.push(Missing { step: step.id.clone(), kind: "project", name: project.to_string() });
                    }
                }
                StepKind::Workflow { workflow, .. } => {
                    let found = self.store.workflow_by_slug(&self.tenant, workflow).await?;
                    if found.is_none_or(|w| w.live_version.is_none()) {
                        out.push(Missing { step: step.id.clone(), kind: "workflow", name: workflow.to_string() });
                    }
                }
                StepKind::NewTicket { source, connection, .. } => {
                    let wanted = match source {
                        ranzip_core::TicketSource::Github => ConnectionKind::Github,
                        ranzip_core::TicketSource::Gitlab => ConnectionKind::Gitlab,
                        ranzip_core::TicketSource::Jira => ConnectionKind::Jira,
                    };
                    // GitHub's public issues can be read without a connection.
                    let found = (wanted == ConnectionKind::Github && connection.is_none())
                        || connections
                            .iter()
                            .any(|c| c.kind == wanted && connection.as_deref().is_none_or(|n| c.name == n));
                    if !found {
                        let name = connection.clone().unwrap_or_else(|| {
                            match source {
                                ranzip_core::TicketSource::Github => "GitHub",
                                ranzip_core::TicketSource::Gitlab => "GitLab",
                                ranzip_core::TicketSource::Jira => "Jira",
                            }
                            .to_string()
                        });
                        out.push(Missing { step: step.id.clone(), kind: "connection", name });
                    }
                }
                StepKind::PullRequest { host, connection, .. } => {
                    let wanted = match host {
                        ranzip_core::CodeHost::Github => ConnectionKind::Github,
                        ranzip_core::CodeHost::Gitlab => ConnectionKind::Gitlab,
                    };
                    let found = connections
                        .iter()
                        .any(|c| c.kind == wanted && connection.as_deref().is_none_or(|name| c.name == name));
                    if !found {
                        let name = connection.clone().unwrap_or_else(|| {
                            match host {
                                ranzip_core::CodeHost::Github => "GitHub",
                                ranzip_core::CodeHost::Gitlab => "GitLab",
                            }
                            .to_string()
                        });
                        out.push(Missing { step: step.id.clone(), kind: "connection", name });
                    }
                }
                StepKind::Send { service, connection, .. } => {
                    let wanted = match service {
                        Service::Slack => ConnectionKind::Slack,
                        Service::Discord => ConnectionKind::Discord,
                    };
                    let found = connections
                        .iter()
                        .any(|c| c.kind == wanted && connection.as_deref().is_none_or(|name| c.name == name));
                    if !found {
                        let name = connection.clone().unwrap_or_else(|| format!("{service:?}"));
                        out.push(Missing { step: step.id.clone(), kind: "connection", name });
                    }
                }
                _ => {}
            }
        }
        Ok(out)
    }

    /// The pending waits of one run, newest first, for the run view.
    pub async fn waits_of(&self, run: ranzip_core::WorkflowRunId) -> Result<Vec<ranzip_core::WorkflowWait>> {
        let mut waits = self.store.waits_of(&self.tenant, run).await?;
        waits.sort_by_key(|w| std::cmp::Reverse(w.created_at));
        Ok(waits)
    }

    /// What step ran how long, and how long people took, over the last runs of a workflow: the inspector's "last 5 runs of this
    /// step" and "median wait".
    pub async fn step_history(&self, workflow: WorkflowId, step: &str, limit: usize) -> Result<StepHistory> {
        let runs = self.store.runs(&self.tenant, Some(workflow), 100).await?;
        let mut outcomes = Vec::new();
        let mut waits = Vec::new();
        for run in runs.iter().filter(|r| !r.test) {
            let Some(record) = run.steps.get(step) else { continue };
            if !record.state.is_settled() {
                continue;
            }
            if outcomes.len() < limit {
                outcomes.push(record.state);
            }
            if let Some(wait) = record.wait
                && let Some(w) = self.store.wait(&self.tenant, wait).await?
                && let (WaitKind::Approval | WaitKind::Question | WaitKind::Action, Some(done)) = (w.kind, w.decided_at)
            {
                waits.push(done.since(w.created_at));
            }
        }
        outcomes.reverse();
        waits.sort_unstable();
        let median_wait_ms = (!waits.is_empty()).then(|| waits[waits.len() / 2]);
        Ok(StepHistory { outcomes, median_wait_ms })
    }
}

/// What a workflow holds and who names it, for the question that confirms deleting it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct WorkflowUses {
    /// Its runs.
    pub runs: u32,
    /// Those still going.
    pub active: u32,
    /// Other workflows that run it or start after it, by name.
    pub used_by: Vec<String>,
}

/// The last runs of one step.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct StepHistory {
    /// How the step ended, oldest first.
    pub outcomes: Vec<ranzip_core::StepState>,
    /// The median time people took to answer it, when people did.
    pub median_wait_ms: Option<u64>,
}

fn trigger_infos(spec: &WorkflowSpec) -> Vec<TriggerInfo> {
    spec.triggers()
        .map(|s| TriggerInfo {
            step: s.id.clone(),
            kind: s.kind.name(),
            label: s.kind.trigger_label().unwrap_or_default(),
        })
        .collect()
}

/// Rendered as the text a comparison reads.
fn outline(spec: &WorkflowSpec) -> String {
    let mut out = String::new();
    let line = |out: &mut String, text: String| {
        out.push_str(&text);
        out.push('\n');
    };
    line(&mut out, format!("name: {}", spec.name));
    if !spec.description.is_empty() {
        line(&mut out, format!("description: {}", spec.description));
    }
    if !spec.group.is_empty() {
        line(&mut out, format!("group: {}", spec.group));
    }
    if let Some(budget) = spec.budget_micros {
        line(&mut out, format!("budget: ${:.2} per run", budget as f64 / 1_000_000.0));
    }
    if let Some(budget) = spec.period_budget {
        line(&mut out, format!("budget: ${:.2} per {}", budget.micros as f64 / 1_000_000.0, budget.period.as_str()));
    }
    if let Some(minutes) = spec.saves_minutes {
        line(&mut out, format!("saves: {minutes} min per run"));
    }
    for step in &spec.steps {
        line(&mut out, String::new());
        line(&mut out, format!("{} · {} ({})", step.id, step.title, step.kind.name()));
        for (key, value) in settings(&step.kind) {
            let mut lines = value.lines();
            line(&mut out, format!("  {key}: {}", lines.next().unwrap_or_default()));
            for more in lines {
                line(&mut out, format!("    {more}"));
            }
        }
    }
    if !spec.edges.is_empty() {
        line(&mut out, String::new());
    }
    for edge in &spec.edges {
        match &edge.label {
            Some(label) => line(&mut out, format!("{} → {} ({label})", edge.from, edge.to)),
            None => line(&mut out, format!("{} → {}", edge.from, edge.to)),
        }
    }
    out
}

fn ms(ms: u64) -> String {
    let minutes = ms / 60_000;
    if minutes >= 60 * 24 && minutes.is_multiple_of(60 * 24) {
        format!("{} d", minutes / (60 * 24))
    } else if minutes >= 60 && minutes.is_multiple_of(60) {
        format!("{} h", minutes / 60)
    } else {
        format!("{minutes} min")
    }
}

fn ask(ask: ranzip_core::Ask) -> &'static str {
    match ask {
        ranzip_core::Ask::Always => "asks first",
        ranzip_core::Ask::Never => "runs without asking",
    }
}

fn settings(kind: &StepKind) -> Vec<(&'static str, String)> {
    let mut out: Vec<(&'static str, String)> = Vec::new();
    match kind {
        StepKind::Manual => {}
        StepKind::Schedule { when, timezone } => {
            out.push(("when", when.describe()));
            if let Some(zone) = timezone {
                out.push(("time zone", zone.clone()));
            }
        }
        StepKind::Webhook { source, label, filter, signed } => {
            out.push(("source", source.clone()));
            if let Some(label) = label {
                out.push(("label", label.clone()));
            }
            if let Some(filter) = filter {
                out.push(("filter", filter.clone()));
            }
            out.push(("signed", signed.to_string()));
        }
        StepKind::Event { on, agent } => {
            out.push(("on", format!("{on:?}").to_lowercase()));
            if let Some(agent) = agent {
                out.push(("agent", agent.to_string()));
            }
        }
        StepKind::NewTicket { source, connection, project, every_minutes, filter } => {
            out.push(("source", format!("{source:?}").to_lowercase()));
            if let Some(connection) = connection {
                out.push(("connection", connection.clone()));
            }
            out.push(("project", project.clone()));
            out.push(("every", format!("{} min", every_minutes.unwrap_or(5))));
            if let Some(filter) = filter {
                out.push(("filter", filter.clone()));
            }
        }
        StepKind::AfterWorkflow { workflow, on } => {
            out.push(("workflow", workflow.to_string()));
            out.push(("on", format!("{on:?}").to_lowercase()));
        }
        StepKind::Agent { agent, prompt, version, model, max_cost_micros } => {
            out.push(("agent", agent.to_string()));
            if let Some(version) = version {
                out.push(("version", version.to_string()));
            }
            if let Some(model) = model {
                out.push(("model", model.clone()));
            }
            if let Some(cap) = max_cost_micros {
                out.push(("cost limit", format!("${:.2}", *cap as f64 / 1_000_000.0)));
            }
            out.push(("prompt", prompt.clone()));
        }
        StepKind::TaskChanged { project, on, to } => {
            out.push(("project", project.to_string()));
            let when = match on {
                TaskOn::Created => "made",
                TaskOn::Moved => "moved",
            };
            out.push(("when a task is", when.to_string()));
            if let Some(to) = to {
                out.push(("to", to.as_str().to_string()));
            }
        }
        StepKind::Task { project, title, description, assign, lane } => {
            out.push(("project", project.to_string()));
            out.push(("title", title.clone()));
            if !description.is_empty() {
                out.push(("description", description.clone()));
            }
            if let Some(who) = assign {
                out.push(("assigned to", who.label()));
            }
            if let Some(lane) = lane {
                out.push(("lane", lane.as_str().to_string()));
            }
        }
        StepKind::Workflow { workflow, input, max_cost_micros } => {
            out.push(("workflow", workflow.to_string()));
            if !input.is_empty() {
                out.push(("input", input.clone()));
            }
            if let Some(cap) = max_cost_micros {
                out.push(("cost limit", format!("${:.2}", *cap as f64 / 1_000_000.0)));
            }
        }
        StepKind::Team { team, prompt, model, max_cost_micros } => {
            out.push(("team", team.to_string()));
            if let Some(model) = model {
                out.push(("model", model.clone()));
            }
            if let Some(cap) = max_cost_micros {
                out.push(("cost limit", format!("${:.2}", *cap as f64 / 1_000_000.0)));
            }
            out.push(("prompt", prompt.clone()));
        }
        StepKind::Condition { expr } => out.push(("if", expr.clone())),
        StepKind::Loop { over, agent, prompt } => {
            out.push(("for each", over.clone()));
            out.push(("agent", agent.to_string()));
            out.push(("prompt", prompt.clone()));
        }
        StepKind::Wait { for_ms, until, timezone } => {
            if let Some(for_ms) = for_ms {
                out.push(("for", ms(*for_ms)));
            }
            if let Some(until) = until {
                let zone = timezone.as_deref().map(|z| format!(" ({z})")).unwrap_or_default();
                out.push(("until", format!("{until}{zone}")));
            }
        }
        StepKind::Approval { message, show, timeout_ms, then, remind } => {
            out.push(("asks", message.clone()));
            if !show.is_empty() {
                out.push(("shows", show.join(", ")));
            }
            if let Some(timeout) = timeout_ms {
                out.push(("time-out", format!("{}, then {}", ms(*timeout), format!("{then:?}").to_lowercase())));
            }
            if let Some(remind) = remind {
                out.push((
                    "reminds",
                    format!("after {} in {} on {}", ms(remind.after_ms), remind.channel, remind.connection),
                ));
            }
        }
        StepKind::Question { question, default, timeout_ms, then } => {
            out.push(("asks", question.clone()));
            if let Some(default) = default {
                out.push(("default", default.clone()));
            }
            if let Some(timeout) = timeout_ms {
                out.push(("time-out", format!("{}, then {}", ms(*timeout), format!("{then:?}").to_lowercase())));
            }
        }
        StepKind::Send { service, connection, channel, text, ask: a } => {
            out.push(("service", format!("{service:?}").to_lowercase()));
            if let Some(connection) = connection {
                out.push(("connection", connection.clone()));
            }
            out.push(("channel", channel.clone()));
            out.push(("message", text.clone()));
            out.push(("ask", ask(*a).into()));
        }
        StepKind::PullRequest { host, connection, repo, head, base, title, body, draft, ask: a } => {
            out.push(("service", format!("{host:?}").to_lowercase()));
            if let Some(connection) = connection {
                out.push(("connection", connection.clone()));
            }
            out.push(("repository", repo.clone()));
            out.push(("branches", format!("{head} → {base}")));
            out.push(("title", title.clone()));
            if let Some(body) = body {
                out.push(("body", body.clone()));
            }
            out.push(("draft", draft.to_string()));
            out.push(("ask", ask(*a).into()));
        }
        StepKind::Http { method, url, body, ask: a } => {
            out.push(("request", format!("{method} {url}")));
            if let Some(body) = body {
                out.push(("body", body.clone()));
            }
            out.push(("ask", ask(*a).into()));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use ranzip_core::{Edge, Step};

    use super::*;

    #[test]
    fn health_puts_waiting_before_failed_and_a_paused_workflow_is_paused() {
        use RunState::*;
        assert_eq!(health(false, 3, &[Failed]), Health::Paused);
        assert_eq!(health(true, 1, &[Failed, Completed]), Health::Waiting { count: 1 });
        assert_eq!(health(true, 0, &[Failed, Completed, Failed]), Health::Failed { count: 2 });
        assert_eq!(health(true, 0, &[Completed, Cancelled]), Health::Healthy);
        assert_eq!(health(true, 0, &[]), Health::Healthy);
    }

    #[test]
    fn every_starter_is_a_valid_workflow_in_the_current_format() {
        let templates = WorkflowService::templates();
        assert_eq!(templates.len(), 3);
        for (id, text) in TEMPLATES {
            let file = WorkflowFile::parse(text).unwrap_or_else(|e| panic!("{id}: {e}"));
            assert_eq!(file.slug.as_str(), id);
            crate::check::validate(&file.workflow).unwrap_or_else(|e| panic!("{id}: {e}"));
            // A file is written the way it is read, so an export of an import is the same text.
            assert_eq!(WorkflowFile::parse(&file.render()).unwrap(), file);
        }
        assert!(templates.iter().any(|t| t.triggers == vec!["Weekdays 08:00".to_string()]));
        assert!(templates.iter().any(|t| t.triggers == vec!["GitHub · issue labelled".to_string()]));
        assert!(templates.iter().any(|t| t.triggers == vec!["Fridays 16:00".to_string()]));
    }

    #[test]
    fn a_file_must_name_its_format_and_know_every_key() {
        let ok = TEMPLATES[0].1;
        assert!(
            WorkflowFile::parse(&ok.replace("workflow/1", "workflow/2"))
                .unwrap_err()
                .to_string()
                .contains("workflow/2")
        );
        assert!(WorkflowFile::parse(&ok.replace("\"slug\"", "\"extra\": 1, \"slug\"")).is_err());
        assert!(WorkflowFile::parse("not json").unwrap_err().to_string().contains("not a workflow file"));
    }

    fn two_step(prompt: &str) -> WorkflowSpec {
        let mut spec = WorkflowSpec::blank("Daily");
        spec.steps.push(Step {
            id: "a".into(),
            title: "Ask".into(),
            x: 0,
            y: 0,
            kind: StepKind::Agent {
                agent: AgentSlug::new("researcher").unwrap(),
                prompt: prompt.into(),
                version: None,
                model: None,
                max_cost_micros: None,
            },
        });
        spec.edges.push(Edge { from: "start".into(), to: "a".into(), label: None });
        spec
    }

    #[test]
    fn the_outline_shows_settings_not_positions_and_a_diff_shows_only_what_changed() {
        let before = two_step("Look at the news.\nBe brief.");
        let mut moved = before.clone();
        moved.steps[1].x = 300;
        assert_eq!(outline(&before), outline(&moved));
        let text = outline(&before);
        assert!(text.contains("a · Ask (agent)"));
        assert!(text.contains("  prompt: Look at the news.\n    Be brief."));
        assert!(text.contains("start → a"));

        let after = two_step("Look at the news.\nBe thorough.");
        let diff = WorkflowService::diff(&before, &after);
        let changed: Vec<(&str, &str)> =
            diff.iter().filter(|l| l.kind != "same").map(|l| (l.kind, l.text.trim())).collect();
        assert_eq!(changed, vec![("removed", "Be brief."), ("added", "Be thorough.")]);
    }

    #[test]
    fn durations_read_in_the_largest_whole_unit() {
        assert_eq!(ms(2 * 3600 * 1000), "2 h");
        assert_eq!(ms(90 * 60 * 1000), "90 min");
        assert_eq!(ms(2 * 24 * 3600 * 1000), "2 d");
    }
}
