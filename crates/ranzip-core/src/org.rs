//! The workforce: workers over agents, departments, who reports to whom, and the store contract (ADR-0038).
//!
//! A worker is a record over an existing agent; it never changes the agent or its versions. Every chain of `reports_to` ends at you
//! (`None`), and a worker can only be as free as, and spend as much as, the one it reports to.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::agent::AgentSlug;
use crate::allocation::{AllocationPolicy, ModelClass, Rank, check_selector};
use crate::autonomy::AutonomyLevel;
use crate::error::{Error, Result};
use crate::ids::{ExecutionId, OrgReportId, TenantId};
use crate::project::Date;
use crate::project::Who;
use crate::time::Timestamp;
use crate::workflow::{Day, When};

/// Most workers one tenant keeps.
pub const MAX_WORKERS: usize = 100;
/// Most departments.
pub const MAX_DEPARTMENTS: usize = 20;
/// The shortest time a task may be given: one minute.
pub const MIN_TASK_TIME_MS: u64 = 60_000;
/// The longest: one day.
pub const MAX_TASK_TIME_MS: u64 = 24 * 60 * 60 * 1_000;
/// Most entries in a worker's own always-ask list.
pub const MAX_STILL_ASK: usize = 20;
/// The default time for a task: two hours.
pub const DEFAULT_TASK_TIME_MS: u64 = 2 * 60 * 60 * 1_000;

fn invalid(what: impl Into<String>) -> Error {
    Error::InvalidInput(what.into())
}

/// A grouping of workers for people to read.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Department {
    /// Its short name (never changes).
    pub slug: String,
    /// What people call it.
    pub name: String,
    /// One sentence about what it is for.
    #[serde(default)]
    pub description: String,
    /// Its lead: a worker.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lead: Option<AgentSlug>,
}

/// When a manager plans and reports on its own. Off until a person turns it on.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct WorkerSchedule {
    /// Whether it runs at all.
    #[serde(default)]
    pub enabled: bool,
    /// When it plans the week.
    pub plan: When,
    /// When it writes the report.
    pub report: When,
    /// The time zone (an IANA name); none is this computer's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub timezone: Option<String>,
    /// The last time the plan slot was acted on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_plan: Option<Timestamp>,
    /// The last time the report slot was acted on.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_report: Option<Timestamp>,
}

impl Default for WorkerSchedule {
    /// Plan on Mondays at 09:00 and report on Fridays at 16:00, off.
    fn default() -> Self {
        Self {
            enabled: false,
            plan: When::Daily { times: vec!["09:00".into()], days: vec![Day::Mon] },
            report: When::Daily { times: vec!["16:00".into()], days: vec![Day::Fri] },
            timezone: None,
            last_plan: None,
            last_report: None,
        }
    }
}

/// What a worker is a record over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkerKind {
    /// An agent.
    #[default]
    Agent,
    /// A team, through its lead.
    Team,
}

impl WorkerKind {
    /// Whether it is the default, left out of records.
    pub fn is_agent(&self) -> bool {
        *self == WorkerKind::Agent
    }
}

/// An agent or a team with a place in the organisation. A short name is one worker at most, whichever it is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Worker {
    /// The owner.
    pub tenant: TenantId,
    /// The agent or team it is a record over.
    pub agent: AgentSlug,
    /// Whether that is an agent or a team.
    #[serde(default, skip_serializing_if = "WorkerKind::is_agent")]
    pub kind: WorkerKind,
    /// What it does there: "Engineering lead".
    pub role: String,
    /// Its department's slug.
    pub department: String,
    /// Who it answers to: another worker, or you (none).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<AgentSlug>,
    /// A virtual manager: it plans the week and writes the report.
    #[serde(default)]
    pub manager: bool,
    /// How much it may do without asking.
    pub autonomy: AutonomyLevel,
    /// The most it may spend in a week, in millionths of a dollar.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_budget_micros: Option<u64>,
    /// The most active time a task may take, in milliseconds.
    pub task_time_ms: u64,
    /// Access patterns whose calls always ask, whatever the level.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub still_ask: Vec<String>,
    /// Its plan and report schedule (used by managers).
    #[serde(default)]
    pub schedule: WorkerSchedule,
    /// How much responsibility it carries. When absent it is derived: a worker others report to is strategic, any other a specialist.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<Rank>,
    /// The class of model it works with, when it differs from its rank's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<ModelClass>,
    /// A model it prefers, which must be one its agent allows.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
    /// Goes up with every write, for optimistic writes. The store sets it.
    #[serde(default)]
    pub revision: u64,
    /// When it was hired.
    pub hired_at: Timestamp,
    /// When it last changed.
    pub updated_at: Timestamp,
}

impl Worker {
    /// A new worker at the Ask level with the default time for a task.
    pub fn new(
        tenant: TenantId,
        agent: AgentSlug,
        role: impl Into<String>,
        department: impl Into<String>,
        now: Timestamp,
    ) -> Self {
        Self {
            tenant,
            agent,
            kind: WorkerKind::Agent,
            role: role.into(),
            department: department.into(),
            reports_to: None,
            manager: false,
            autonomy: AutonomyLevel::Ask,
            weekly_budget_micros: None,
            task_time_ms: DEFAULT_TASK_TIME_MS,
            still_ask: Vec::new(),
            schedule: WorkerSchedule::default(),
            rank: None,
            class: None,
            model: None,
            revision: 0,
            hired_at: now,
            updated_at: now,
        }
    }

    /// Who this worker is, as a task names them.
    pub fn who(&self) -> Who {
        match self.kind {
            WorkerKind::Agent => Who::Agent { slug: self.agent.clone() },
            WorkerKind::Team => Who::Team { slug: self.agent.clone() },
        }
    }

    /// Check what a person typed, apart from how the worker fits the organisation (see [`validate_org`]).
    pub fn validate(&self) -> Result<()> {
        if self.manager && self.kind == WorkerKind::Team {
            return Err(invalid("A team cannot be a manager: its lead plans, so hire the lead for that."));
        }
        let role = self.role.trim();
        if role.is_empty() || role.chars().count() > 60 {
            return Err(invalid("The role has 1 to 60 characters."));
        }
        if !(MIN_TASK_TIME_MS..=MAX_TASK_TIME_MS).contains(&self.task_time_ms) {
            return Err(invalid("The time for a task is between 1 minute and 24 hours."));
        }
        if self.weekly_budget_micros == Some(0) {
            return Err(invalid(
                "A weekly budget of nothing means the worker cannot run; leave it empty for no limit.",
            ));
        }
        if self.still_ask.len() > MAX_STILL_ASK {
            return Err(invalid(format!("The list of what always asks has {MAX_STILL_ASK} entries at most.")));
        }
        crate::access::compile_access(&self.still_ask).map_err(invalid)?;
        if self.reports_to.as_ref() == Some(&self.agent) {
            return Err(invalid("A worker cannot report to itself."));
        }
        if let Some(model) = &self.model {
            check_selector(model)?;
        }
        Ok(())
    }

    /// Its rank: the one it was given, or strategic when others report to it and a specialist when not. `has_reports` says whether
    /// anybody reports to it.
    pub fn effective_rank(&self, has_reports: bool) -> Rank {
        self.rank.unwrap_or(if has_reports { Rank::Strategic } else { Rank::Specialist })
    }

    /// The class of model it works with: its own, or its rank's.
    pub fn effective_class(&self, has_reports: bool) -> ModelClass {
        self.class.unwrap_or_else(|| self.effective_rank(has_reports).class())
    }
}

/// What applies to the whole organisation.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrgSettings {
    /// The most all workers may spend in a week, in millionths of a dollar. None means no limit.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_budget_micros: Option<u64>,
    /// The level new workers start at.
    pub default_level: AutonomyLevel,
    /// The departments.
    #[serde(default)]
    pub departments: Vec<Department>,
    /// Notices (reports, suggestions, unattended calls, budget warnings) from before this time are read.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seen_until: Option<Timestamp>,
    /// The day a week of budgets and spend starts.
    #[serde(default, skip_serializing_if = "Day::is_monday")]
    pub week_start: Day,
    /// How models are chosen for the work of the organisation (ADR-0098).
    #[serde(default, skip_serializing_if = "AllocationPolicy::is_default")]
    pub allocation: AllocationPolicy,
}

impl Default for OrgSettings {
    /// No limit, new workers ask first, and the three departments of a small organisation.
    fn default() -> Self {
        let dept = |slug: &str, name: &str| Department {
            slug: slug.into(),
            name: name.into(),
            description: String::new(),
            lead: None,
        };
        Self {
            weekly_budget_micros: None,
            default_level: AutonomyLevel::Ask,
            departments: vec![
                dept("operations", "Operations"),
                dept("research", "Research"),
                dept("engineering", "Engineering"),
            ],
            seen_until: None,
            week_start: Day::Mon,
            allocation: AllocationPolicy::default(),
        }
    }
}

impl OrgSettings {
    /// Check what a person typed.
    pub fn validate(&self) -> Result<()> {
        if self.weekly_budget_micros == Some(0) {
            return Err(invalid("A weekly budget of nothing stops every worker; leave it empty for no limit."));
        }
        if self.departments.len() > MAX_DEPARTMENTS {
            return Err(invalid(format!("There are {MAX_DEPARTMENTS} departments at most.")));
        }
        self.allocation.validate()?;
        let mut seen = BTreeSet::new();
        for d in &self.departments {
            if AgentSlug::new(d.slug.clone()).is_err() {
                return Err(invalid(format!(
                    "“{}” is not a department's short name: lower case, digits and hyphens.",
                    d.slug
                )));
            }
            if d.name.trim().is_empty() || d.name.chars().count() > 60 {
                return Err(invalid("A department's name has 1 to 60 characters."));
            }
            if d.description.chars().count() > 300 {
                return Err(invalid("A department's description has 300 characters at most."));
            }
            if !seen.insert(d.slug.as_str()) {
                return Err(invalid(format!("There are two departments called {}.", d.slug)));
            }
        }
        Ok(())
    }
}

/// Check the whole organisation: every worker is valid, belongs to a department, reports to somebody who exists, no chain loops,
/// and nobody is freer or richer than the one it reports to (ADR-0038).
pub fn validate_org(settings: &OrgSettings, workers: &[Worker]) -> Result<()> {
    settings.validate()?;
    if workers.len() > MAX_WORKERS {
        return Err(invalid(format!("There are {MAX_WORKERS} workers at most.")));
    }
    let by_agent: BTreeMap<&AgentSlug, &Worker> = workers.iter().map(|w| (&w.agent, w)).collect();
    if by_agent.len() != workers.len() {
        return Err(invalid("An agent is one worker at most."));
    }
    for w in workers {
        w.validate()?;
        if !settings.departments.iter().any(|d| d.slug == w.department) {
            return Err(invalid(format!("{} is in the department “{}”, which does not exist.", w.agent, w.department)));
        }
        if let Some(boss) = &w.reports_to {
            let Some(manager) = by_agent.get(boss) else {
                return Err(invalid(format!("{} reports to {boss}, who is not a worker.", w.agent)));
            };
            if manager.kind == WorkerKind::Team {
                return Err(invalid(format!(
                    "{} reports to {boss}, which is a team. Choose an agent, or you.",
                    w.agent
                )));
            }
            if w.autonomy > manager.autonomy {
                return Err(invalid(format!(
                    "{} is at {}, which is freer than {boss}, who it reports to (at {}). A worker cannot be freer than its manager.",
                    w.agent, w.autonomy, manager.autonomy
                )));
            }
            if let Some(cap) = manager.weekly_budget_micros {
                match w.weekly_budget_micros {
                    Some(own) if own <= cap => {}
                    Some(_) => {
                        return Err(invalid(format!(
                            "{} has a larger weekly budget than {boss}, who it reports to. A worker's budget cannot be larger than its manager's.",
                            w.agent
                        )));
                    }
                    None => {
                        return Err(invalid(format!(
                            "{boss} has a weekly budget, so {} needs one too, no larger than it.",
                            w.agent
                        )));
                    }
                }
            }
        }
        // Follow the chain up: it must end at you without meeting itself.
        let mut at = w;
        let mut steps = 0;
        while let Some(next) = at.reports_to.as_ref().and_then(|b| by_agent.get(b)) {
            steps += 1;
            if std::ptr::eq(*next, w) || steps > workers.len() {
                return Err(invalid(format!("{} would answer to itself through its chain of managers.", w.agent)));
            }
            at = next;
        }
    }
    for d in &settings.departments {
        let Some(lead) = &d.lead else { continue };
        let Some(worker) = by_agent.get(lead) else {
            return Err(invalid(format!("The lead of {} is {lead}, who is not a worker.", d.name)));
        };
        if worker.department != d.slug {
            return Err(invalid(format!(
                "The lead of {} is {lead}, who is not in it. Choose a lead from the department, or none.",
                d.name
            )));
        }
    }
    Ok(())
}

/// What a manager's run wrote.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportKind {
    /// The week's plan.
    Plan,
    /// The report at the end of the week.
    Report,
}

/// How a plan or report is going.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReportStatus {
    /// The run is going.
    Running,
    /// It finished and the answer is kept.
    Done,
    /// The run failed or was cancelled.
    Failed,
}

/// A weekly plan or report by a virtual manager.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrgReport {
    /// Its id.
    pub id: OrgReportId,
    /// The owner.
    pub tenant: TenantId,
    /// The manager.
    pub worker: AgentSlug,
    /// Plan or report.
    pub kind: ReportKind,
    /// The first day of its week.
    pub week: Date,
    /// The run that wrote it.
    pub run: ExecutionId,
    /// How it is going.
    pub status: ReportStatus,
    /// The answer, once it is done.
    #[serde(default)]
    pub body: String,
    /// Why it failed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// How it started: `you` or `schedule`.
    pub by: String,
    /// When it started.
    pub started_at: Timestamp,
    /// When it ended.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub finished_at: Option<Timestamp>,
}

/// What happened in the organisation.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OrgEventKind {
    /// An agent was hired.
    Hired,
    /// A worker was edited.
    Edited,
    /// A worker's level changed.
    LevelChanged,
    /// A worker was let go.
    Fired,
    /// The settings or the departments changed.
    SettingsChanged,
    /// A manager started planning the week.
    PlanStarted,
    /// A manager wrote the plan.
    PlanDone,
    /// A manager started the report.
    ReportStarted,
    /// A manager wrote the report.
    ReportDone,
    /// A plan or report failed.
    ReportFailed,
    /// A worker used most of its week's budget.
    BudgetNear,
    /// A worker, or the organisation, spent its week's budget.
    BudgetSpent,
    /// A scheduled slot was missed (the app was closed).
    ScheduleMissed,
}

/// An event before the store numbers it.
#[derive(Clone, Debug, PartialEq)]
pub struct OrgEventDraft {
    /// What happened.
    pub kind: OrgEventKind,
    /// The worker it is about, when there is one.
    pub worker: Option<AgentSlug>,
    /// One sentence.
    pub text: String,
    /// Who did it: `you`, `schedule` or `system`.
    pub by: String,
    /// The run it came from.
    pub run: Option<ExecutionId>,
    /// When.
    pub at: Timestamp,
}

/// A stored event.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OrgEvent {
    /// Position in the order: strictly increasing.
    pub seq: u64,
    /// What happened.
    pub kind: OrgEventKind,
    /// The worker it is about.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub worker: Option<AgentSlug>,
    /// One sentence.
    pub text: String,
    /// Who did it.
    pub by: String,
    /// The run it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub run: Option<ExecutionId>,
    /// When.
    pub at: Timestamp,
}

/// Stores the workforce.
#[async_trait]
pub trait OrgStore: Send + Sync {
    /// The settings; the defaults when none were saved.
    async fn settings(&self, tenant: &TenantId) -> Result<OrgSettings>;
    /// Save the settings.
    async fn put_settings(&self, tenant: &TenantId, settings: &OrgSettings, events: &[OrgEventDraft]) -> Result<()>;

    /// Every worker, by hiring time.
    async fn workers(&self, tenant: &TenantId) -> Result<Vec<Worker>>;
    /// One worker.
    async fn worker(&self, tenant: &TenantId, agent: &AgentSlug) -> Result<Option<Worker>>;
    /// Write a worker and its events together. A new worker passes `expected` as none and fails when the agent is already one; an
    /// existing one is written only when `expected` is its stored revision, which then goes up by one. Returns false when
    /// somebody else changed it first.
    async fn put_worker(
        &self,
        tenant: &TenantId,
        worker: &Worker,
        expected: Option<u64>,
        events: &[OrgEventDraft],
    ) -> Result<bool>;
    /// Let a worker go. Returns false when it was not one.
    async fn remove_worker(&self, tenant: &TenantId, agent: &AgentSlug, events: &[OrgEventDraft]) -> Result<bool>;

    /// Write the settings and several workers at once: all or nothing. Each worker passes the revision it was read at (none for a
    /// new one). Returns false, writing nothing, when somebody else changed one first.
    async fn apply_org(
        &self,
        tenant: &TenantId,
        settings: &OrgSettings,
        workers: &[(Worker, Option<u64>)],
        events: &[OrgEventDraft],
    ) -> Result<bool>;

    /// Keep a plan or report that just started.
    async fn add_report(&self, tenant: &TenantId, report: &OrgReport) -> Result<()>;
    /// Replace a report (its run finished).
    async fn update_report(&self, tenant: &TenantId, report: &OrgReport, events: &[OrgEventDraft]) -> Result<()>;
    /// One report.
    async fn report(&self, tenant: &TenantId, id: OrgReportId) -> Result<Option<OrgReport>>;
    /// Reports, newest first, of one worker or of all, and optionally only those still running.
    async fn reports(
        &self,
        tenant: &TenantId,
        worker: Option<&AgentSlug>,
        running_only: bool,
        limit: usize,
    ) -> Result<Vec<OrgReport>>;

    /// Add events that belong to no write above.
    async fn add_events(&self, tenant: &TenantId, events: &[OrgEventDraft]) -> Result<()>;
    /// The organisation's history, newest first, of one worker or of all.
    async fn events(&self, tenant: &TenantId, worker: Option<&AgentSlug>, limit: usize) -> Result<Vec<OrgEvent>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(s: &str) -> AgentSlug {
        AgentSlug::new(s).unwrap()
    }

    fn worker(agent: &str, dept: &str, boss: Option<&str>, level: AutonomyLevel, budget: Option<u64>) -> Worker {
        let mut w = Worker::new(TenantId::local(), slug(agent), "Role", dept, Timestamp(1));
        w.reports_to = boss.map(slug);
        w.autonomy = level;
        w.weekly_budget_micros = budget;
        w
    }

    fn chain() -> Vec<Worker> {
        vec![
            worker("atlas", "operations", None, AutonomyLevel::Budgeted, Some(60_000_000)),
            worker("forge", "engineering", Some("atlas"), AutonomyLevel::Budgeted, Some(25_000_000)),
            worker("reviewer", "engineering", Some("forge"), AutonomyLevel::Notify, Some(10_000_000)),
        ]
    }

    fn check(workers: &[Worker]) -> Result<()> {
        validate_org(&OrgSettings::default(), workers)
    }

    fn message(result: Result<()>) -> String {
        result.unwrap_err().to_string()
    }

    #[test]
    fn a_worker_written_before_ranks_opens_with_none_and_its_rank_is_derived() {
        let old = r#"{"tenant":"local","agent":"forge","role":"Dev","department":"engineering","autonomy":"ask","task_time_ms":7200000,"hired_at":1,"updated_at":1}"#;
        let w: Worker = serde_json::from_str(old).unwrap();
        assert_eq!((w.rank, w.class, w.model.clone()), (None, None, None));
        assert_eq!(w.effective_rank(false), crate::allocation::Rank::Specialist);
        assert_eq!(w.effective_rank(true), crate::allocation::Rank::Strategic);
        assert_eq!(w.effective_class(true), crate::allocation::ModelClass::Advanced);
        assert_eq!(w.effective_class(false), crate::allocation::ModelClass::Standard);
        let text = serde_json::to_string(&w).unwrap();
        assert!(!text.contains("rank") && !text.contains("class") && !text.contains("model"), "{text}");
    }

    #[test]
    fn a_rank_and_a_class_given_win_over_the_derived_ones_and_a_model_must_be_well_formed() {
        let mut w = worker("forge", "engineering", None, AutonomyLevel::Ask, None);
        w.rank = Some(crate::allocation::Rank::Operational);
        assert_eq!(w.effective_class(true), crate::allocation::ModelClass::Economy);
        w.class = Some(crate::allocation::ModelClass::Advanced);
        assert_eq!(w.effective_class(false), crate::allocation::ModelClass::Advanced);
        w.model = Some("anthropic/claude-haiku-5-5".into());
        w.validate().unwrap();
        w.model = Some("two words".into());
        assert!(w.validate().is_err());
        w.model = Some(String::new());
        assert!(w.validate().is_err());
    }

    #[test]
    fn the_settings_keep_a_default_policy_out_of_the_record_and_refuse_a_bad_one() {
        let json = serde_json::to_string(&OrgSettings::default()).unwrap();
        assert!(!json.contains("allocation"), "{json}");
        let again: OrgSettings = serde_json::from_str(&json).unwrap();
        assert!(again.allocation.is_default());
        let mut bad = OrgSettings::default();
        bad.allocation.advanced_weekly_cap_micros = Some(0);
        assert!(validate_org(&bad, &[]).is_err());
    }

    #[test]
    fn a_chain_that_shrinks_and_ends_at_you_is_valid() {
        check(&chain()).unwrap();
    }

    #[test]
    fn a_worker_cannot_be_freer_than_the_one_it_reports_to() {
        let mut w = chain();
        w[2].autonomy = AutonomyLevel::Full;
        assert!(message(check(&w)).contains("freer than forge"));
    }

    #[test]
    fn a_budget_cannot_be_larger_than_the_managers_or_missing_under_one_that_has_it() {
        let mut w = chain();
        w[2].weekly_budget_micros = Some(30_000_000);
        assert!(message(check(&w)).contains("larger weekly budget than forge"));
        let mut w = chain();
        w[2].weekly_budget_micros = None;
        assert!(message(check(&w)).contains("needs one too"));
        // Under a manager with no limit, a worker may have any.
        let mut w = chain();
        w[0].weekly_budget_micros = None;
        check(&w).unwrap();
    }

    #[test]
    fn a_chain_that_loops_is_refused() {
        let w = vec![
            worker("atlas", "operations", Some("forge"), AutonomyLevel::Ask, None),
            worker("forge", "engineering", Some("atlas"), AutonomyLevel::Ask, None),
        ];
        assert!(message(check(&w)).contains("answer to itself"));
        let alone = vec![worker("atlas", "operations", Some("atlas"), AutonomyLevel::Ask, None)];
        assert!(message(check(&alone)).contains("cannot report to itself"));
    }

    #[test]
    fn a_worker_reports_to_a_worker_and_belongs_to_a_department_that_exist() {
        let w = vec![worker("atlas", "operations", Some("ghost"), AutonomyLevel::Ask, None)];
        assert!(message(check(&w)).contains("ghost, who is not a worker"));
        let w = vec![worker("atlas", "sales", None, AutonomyLevel::Ask, None)];
        assert!(message(check(&w)).contains("department “sales”, which does not exist"));
    }

    #[test]
    fn an_agent_is_one_worker_at_most() {
        let w = vec![
            worker("atlas", "operations", None, AutonomyLevel::Ask, None),
            worker("atlas", "research", None, AutonomyLevel::Ask, None),
        ];
        assert!(message(check(&w)).contains("one worker at most"));
    }

    #[test]
    fn what_a_person_typed_is_checked() {
        let mut w = worker("atlas", "operations", None, AutonomyLevel::Ask, None);
        w.role = "  ".into();
        assert!(w.validate().is_err());
        let mut w = worker("atlas", "operations", None, AutonomyLevel::Ask, Some(0));
        assert!(w.validate().unwrap_err().to_string().contains("empty for no limit"));
        w.weekly_budget_micros = None;
        w.task_time_ms = 1_000;
        assert!(w.validate().is_err());
        w.task_time_ms = DEFAULT_TASK_TIME_MS;
        w.still_ask = vec!["not an access entry".into()];
        assert!(w.validate().is_err());
        w.still_ask = vec!["repo:acme/web:write".into()];
        w.validate().unwrap();
    }

    #[test]
    fn departments_are_unique_and_a_lead_is_a_worker() {
        let mut settings = OrgSettings::default();
        settings.departments.push(settings.departments[0].clone());
        assert!(message(validate_org(&settings, &[])).contains("two departments"));
        let mut settings = OrgSettings::default();
        settings.departments[0].lead = Some(slug("nobody"));
        assert!(message(validate_org(&settings, &[])).contains("not a worker"));
        settings.departments[0].lead = Some(slug("atlas"));
        validate_org(&settings, &chain()).unwrap();
    }

    #[test]
    fn a_lead_belongs_to_the_department_it_leads() {
        let mut settings = OrgSettings::default();
        let engineering = settings.departments.iter().position(|d| d.slug == "engineering").unwrap();
        // `atlas` is a worker, but in operations.
        settings.departments[engineering].lead = Some(slug("atlas"));
        let error = message(validate_org(&settings, &chain()));
        assert!(error.contains("atlas") && error.contains("not in it"), "{error}");
        settings.departments[engineering].lead = Some(slug("forge"));
        validate_org(&settings, &chain()).unwrap();
    }

    #[test]
    fn the_schedule_is_off_by_default_with_mondays_and_fridays() {
        let schedule = WorkerSchedule::default();
        assert!(!schedule.enabled);
        assert_eq!(schedule.plan.describe(), "Mondays 09:00");
        assert_eq!(schedule.report.describe(), "Fridays 16:00");
    }
}
