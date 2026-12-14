//! Plans of the assistant (ADR-0090): a list of typed operations a person approves, and the rules of that approval.
//!
//! The assistant never writes. It proposes a [`PlanDraft`]; the platform turns it into a [`Plan`] with a fingerprint, a person
//! answers it, and a deterministic executor applies exactly what was approved. Which steps still ask on their own is decided
//! here, from the operation and from what exists now, never by the model.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::agent::AgentSlug;
use crate::agent_permissions::PermissionLevel;
use crate::allocation::{ModelClass, Rank, Structure};
use crate::allowance::Allowance;
use crate::approval::canonical_hash;
use crate::autonomy::AutonomyLevel;
use crate::design::DesignBrief;
use crate::envelope::Envelope;
use crate::error::{Error, Result};
use crate::ids::{ConversationId, ExecutionId, PlanId, TenantId, WorkId};
use crate::memory::{MemoryItem, MemoryKind};
use crate::org::WorkerKind;
use crate::project::{Date, MAX_DEPENDENCIES, ProjectKey, TaskKey, TaskPriority, TaskState, Who};
use crate::reason::Reason;
use crate::time::Timestamp;
use crate::work::WorkKind;
use crate::workflow::{StepKind, WorkflowSlug, WorkflowSpec};

/// The most steps one plan holds.
pub const MAX_PLAN_STEPS: usize = 60;
/// The longest title.
pub const MAX_PLAN_TITLE: usize = 120;
/// The longest summary.
pub const MAX_PLAN_SUMMARY: usize = 2_000;
/// The longest line that says why a step is there.
pub const MAX_STEP_WHY: usize = 300;
/// The most reused resources listed.
pub const MAX_REUSED: usize = 40;
/// The most things listed as not possible yet.
pub const MAX_NOT_POSSIBLE: usize = 20;
/// The largest one operation may be, as JSON.
pub const MAX_OPERATION_BYTES: usize = 64 * 1024;
/// The largest a whole draft may be, as JSON.
pub const MAX_PLAN_BYTES: usize = 512 * 1024;
/// The most plans one tenant keeps.
pub const MAX_PLANS: usize = 2_000;

/// What a sensitive step says when it asks again after an interruption.
const INTERRUPTED: &str =
    "Ranzip closed while applying this step. It may already have happened: check before you approve it again.";
const MAX_NAME: usize = 120;
const MAX_TITLE: usize = 200;
const MAX_PROMPT: usize = 20_000;
const MAX_COMMENT: usize = 4_000;
/// A description of a task or a project, as long as the projects keep.
const MAX_DESCRIPTION: usize = crate::project::MAX_TEXT;

/// Tool patterns that only read what Ranzip already holds or compute locally. Adding any other pattern widens an agent.
const QUIET_TOOLS: &[&str] = &["memory.search", "history.search", "knowledge.search", "skill.load", "skill.read"];
const QUIET_TOOL_PREFIXES: &[&str] = &["clock.", "math."];

fn refused(code: &'static str) -> Error {
    Error::Refused(Box::new(Reason::new(code, [])))
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidInput(message.into())
}

// ---------------------------------------------------------------------------------------------------------------------
// Operations

/// A task named by its key, or by the step of this plan that creates it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum TaskRef {
    /// The task made by an earlier step, counted from 0.
    Step {
        /// The step.
        step: usize,
    },
    /// A task that exists.
    Key(TaskKey),
}

/// Where a person is sent when a step needs them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum NeedsPlace {
    /// Integrations: sign in, add a key, review a server.
    Integrations,
    /// Providers: connect a model.
    Providers,
    /// Settings.
    Settings,
}

/// One thing the platform does when a plan is applied. The list is closed: what is not here cannot be proposed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub enum Operation {
    /// Make a new agent.
    CreateAgent {
        /// Its short name.
        slug: AgentSlug,
        /// What people call it.
        name: String,
        /// One sentence about it.
        #[serde(default)]
        description: String,
        /// What it is told.
        #[serde(default)]
        instructions: String,
        /// The model it uses; the app's default when absent.
        #[serde(default)]
        model: Option<String>,
        /// Tool patterns.
        #[serde(default)]
        tools: Vec<String>,
        /// What it may reach.
        #[serde(default)]
        access: Vec<String>,
        /// What it may do without asking.
        #[serde(default)]
        level: Option<PermissionLevel>,
    },
    /// Make an agent from a ready-made one.
    AgentFromTemplate {
        /// The template.
        template: String,
        /// Its short name; the template's when absent.
        #[serde(default)]
        slug: Option<AgentSlug>,
    },
    /// Change an agent; what is absent stays.
    UpdateAgent {
        /// Which one.
        agent: AgentSlug,
        /// A new name.
        #[serde(default)]
        name: Option<String>,
        /// A new description.
        #[serde(default)]
        description: Option<String>,
        /// New instructions.
        #[serde(default)]
        instructions: Option<String>,
        /// A new model.
        #[serde(default)]
        model: Option<String>,
        /// The whole new list of tool patterns.
        #[serde(default)]
        tools: Option<Vec<String>>,
        /// The whole new list of access entries.
        #[serde(default)]
        access: Option<Vec<String>>,
        /// A new level.
        #[serde(default)]
        level: Option<PermissionLevel>,
    },
    /// Hide an agent, keeping its history.
    ArchiveAgent {
        /// Which one.
        agent: AgentSlug,
    },
    /// Delete an archived agent for good.
    DeleteAgent {
        /// Which one.
        agent: AgentSlug,
    },
    /// Make a team.
    CreateTeam {
        /// Its short name.
        slug: AgentSlug,
        /// What people call it.
        name: String,
        /// One sentence about it.
        #[serde(default)]
        description: String,
        /// The agent that receives the work.
        lead: AgentSlug,
        /// The agents the lead may ask.
        #[serde(default)]
        members: Vec<AgentSlug>,
    },
    /// Change a team; what is absent stays.
    UpdateTeam {
        /// Which one.
        team: AgentSlug,
        /// A new name.
        #[serde(default)]
        name: Option<String>,
        /// A new description.
        #[serde(default)]
        description: Option<String>,
        /// A new lead.
        #[serde(default)]
        lead: Option<AgentSlug>,
        /// The whole new list of members.
        #[serde(default)]
        members: Option<Vec<AgentSlug>>,
    },
    /// Delete a team.
    DeleteTeam {
        /// Which one.
        team: AgentSlug,
    },
    /// Make a workflow as a draft. It does not run until it is published and turned on.
    CreateWorkflow {
        /// Its short name.
        slug: WorkflowSlug,
        /// Its definition.
        spec: Box<WorkflowSpec>,
    },
    /// Make a workflow from a ready-made one.
    WorkflowFromTemplate {
        /// The template.
        template: String,
        /// Its short name; the template's when absent.
        #[serde(default)]
        slug: Option<WorkflowSlug>,
    },
    /// Replace a workflow's draft.
    UpdateWorkflow {
        /// Which one.
        workflow: WorkflowSlug,
        /// The new definition.
        spec: Box<WorkflowSpec>,
    },
    /// Publish a workflow's draft as the next version.
    PublishWorkflow {
        /// Which one.
        workflow: WorkflowSlug,
        /// Why.
        #[serde(default)]
        note: Option<String>,
    },
    /// Turn a workflow's triggers on or off.
    EnableWorkflow {
        /// Which one.
        workflow: WorkflowSlug,
        /// On or off.
        enabled: bool,
    },
    /// Delete a workflow.
    DeleteWorkflow {
        /// Which one.
        workflow: WorkflowSlug,
    },
    /// Make a project.
    CreateProject {
        /// Its key.
        key: ProjectKey,
        /// Its name.
        name: String,
        /// What it is for.
        #[serde(default)]
        description: String,
        /// The agent that plans it.
        #[serde(default)]
        manager: Option<AgentSlug>,
        /// The last day.
        #[serde(default)]
        due: Option<Date>,
    },
    /// Change a project; what is absent stays.
    UpdateProject {
        /// Which one.
        project: ProjectKey,
        /// A new name.
        #[serde(default)]
        name: Option<String>,
        /// A new description.
        #[serde(default)]
        description: Option<String>,
        /// A new manager.
        #[serde(default)]
        manager: Option<AgentSlug>,
        /// A new last day.
        #[serde(default)]
        due: Option<Date>,
    },
    /// Make a task in the Backlog.
    CreateTask {
        /// In which project.
        project: ProjectKey,
        /// Its title.
        title: String,
        /// What to do.
        #[serde(default)]
        description: String,
        /// How urgent.
        #[serde(default)]
        priority: Option<TaskPriority>,
        /// Who has it.
        #[serde(default)]
        assignee: Option<Who>,
        /// The first day.
        #[serde(default)]
        start: Option<Date>,
        /// The last day.
        #[serde(default)]
        due: Option<Date>,
        /// Tasks that must be done first.
        #[serde(default)]
        depends_on: Vec<TaskRef>,
    },
    /// Change a task; what is absent stays.
    UpdateTask {
        /// Which one.
        task: TaskRef,
        /// A new title.
        #[serde(default)]
        title: Option<String>,
        /// A new description.
        #[serde(default)]
        description: Option<String>,
        /// A new priority.
        #[serde(default)]
        priority: Option<TaskPriority>,
        /// A new assignee.
        #[serde(default)]
        assignee: Option<Who>,
        /// A new last day.
        #[serde(default)]
        due: Option<Date>,
        /// The whole new list of tasks it waits for.
        #[serde(default)]
        depends_on: Option<Vec<TaskRef>>,
    },
    /// Move a task to another state. Moving it to In progress starts its run when an agent or a team has it.
    MoveTask {
        /// Which one.
        task: TaskRef,
        /// Where to.
        state: TaskState,
    },
    /// Leave a note on a task.
    CommentTask {
        /// Which one.
        task: TaskRef,
        /// The note.
        text: String,
    },
    /// Delete a task.
    DeleteTask {
        /// Which one.
        task: TaskRef,
    },
    /// Make an agent or a team a worker of the organisation.
    HireWorker {
        /// The agent or team.
        agent: AgentSlug,
        /// Which of the two.
        #[serde(default)]
        kind: WorkerKind,
        /// What it does there.
        role: String,
        /// Its department.
        department: String,
        /// Who it answers to; you when absent.
        #[serde(default)]
        reports_to: Option<AgentSlug>,
        /// A virtual manager.
        #[serde(default)]
        manager: bool,
        /// How much it may do without asking.
        autonomy: AutonomyLevel,
        /// The most it may spend in a week, in millionths of a dollar.
        #[serde(default)]
        weekly_budget_micros: Option<u64>,
        /// Access patterns whose calls always ask.
        #[serde(default)]
        still_ask: Vec<String>,
    },
    /// Change a worker; what is absent stays.
    EditWorker {
        /// Which one.
        agent: AgentSlug,
        /// A new role.
        #[serde(default)]
        role: Option<String>,
        /// A new department.
        #[serde(default)]
        department: Option<String>,
        /// A new manager.
        #[serde(default)]
        reports_to: Option<AgentSlug>,
        /// A new autonomy.
        #[serde(default)]
        autonomy: Option<AutonomyLevel>,
        /// A new weekly budget.
        #[serde(default)]
        weekly_budget_micros: Option<u64>,
        /// The whole new list of calls that always ask.
        #[serde(default)]
        still_ask: Option<Vec<String>>,
        /// How much responsibility it carries.
        #[serde(default)]
        rank: Option<Rank>,
        /// The class of model it works with.
        #[serde(default)]
        class: Option<ModelClass>,
        /// A model it prefers, which its agent must allow.
        #[serde(default)]
        model: Option<String>,
    },
    /// Change how models are chosen for delegated work: which models each class has, the most capable class, the money for the
    /// advanced ones and whether a task that fails is tried again on a stronger class. What is absent stays.
    SetAllocationPolicy {
        /// Whether Ranzip chooses the model of delegated work.
        #[serde(default)]
        enabled: Option<bool>,
        /// The models of the classes named, best first; an empty list takes the models that are connected. Classes not named stay.
        #[serde(default)]
        class_models: Option<BTreeMap<ModelClass, Vec<String>>>,
        /// The most capable class a choice may reach.
        #[serde(default)]
        max_class: Option<ModelClass>,
        /// The most the advanced models may cost in a week, in millionths of a dollar.
        #[serde(default)]
        advanced_weekly_cap_micros: Option<u64>,
        /// Take the cap away.
        #[serde(default)]
        no_advanced_cap: bool,
        /// Whether a task that fails for want of capability is tried again on the next class.
        #[serde(default)]
        escalation: Option<bool>,
        /// The most times one task is tried again.
        #[serde(default)]
        max_escalations: Option<u8>,
    },
    /// Add an MCP server of the catalogue. Its tools still wait for review.
    AddServer {
        /// The catalogue entry.
        catalogue: String,
        /// A name of its own.
        #[serde(default)]
        name: Option<String>,
    },
    /// Remember a fact or a preference; the person approving the plan is the one who said it.
    Remember {
        /// The text.
        content: String,
        /// What it is about.
        #[serde(default)]
        subject: Option<String>,
        /// Fact or preference.
        #[serde(default = "fact")]
        kind: MemoryKind,
        /// Only for this agent; everyone when absent.
        #[serde(default)]
        agent: Option<AgentSlug>,
    },
    /// Give an agent a task to do now.
    RunAgent {
        /// Which one.
        agent: AgentSlug,
        /// What to do.
        prompt: String,
    },
    /// Give a team a task to do now.
    RunTeam {
        /// Which one.
        team: AgentSlug,
        /// What to do.
        prompt: String,
    },
    /// Run a published workflow now.
    RunWorkflow {
        /// Which one.
        workflow: WorkflowSlug,
        /// Its input.
        #[serde(default)]
        input: Option<Value>,
    },
    /// Start a piece of work: a goal done in rounds by the agents the envelope names, inside the limits it sets. Approving the plan is
    /// approving the envelope. A work that runs `contained` (ADR-0103) asks nothing more when the plan is applied; any other mode asks
    /// the person again, as a step of its own.
    StartWork {
        /// A short name.
        title: String,
        /// What is asked for.
        goal: String,
        /// How to tell it was met.
        #[serde(default)]
        criteria: Vec<String>,
        /// What kind of job.
        kind: WorkKind,
        /// The folder of the repository to work on a copy of, when the work is on code.
        #[serde(default)]
        repository: Option<String>,
        /// The limits, the agents, what they may reach and the commands they may run without asking.
        envelope: Envelope,
        /// How the agents are arranged: ranks, classes and who reports to whom. Derived from the organisation when absent. It names
        /// only agents of the envelope and widens nothing.
        #[serde(default)]
        structure: Option<Structure>,
        /// The ceiling proposed with this plan when the person has none saved yet. It is filled in by Ranzip, never by the model, shown
        /// on the plan card, and saved when the plan is approved: the one approval covers it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        allowance: Option<Box<Allowance>>,
        /// The person said this is a change to something that exists, not a new system, so it goes straight to the build (ADR-0105).
        /// Shown on the plan card. Without it, software work on a folder with no commit yet is refused: a new system starts with
        /// `design_work`.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        skip_design: bool,
    },
    /// Start a new system the way ADR-0105 sets: the team writes the requirements and draws the screens first, with no command and no
    /// file outside `docs/`, under the design limit, and the person reviews them before anything is built. Approving this plan is
    /// confirming the summary of the interview; the build's envelope waits for the person's Start on the review screen.
    DesignWork {
        /// What the interview found: users, roles, data, rules, what is out of scope, and whether people use it through screens.
        brief: DesignBrief,
        /// A short name.
        title: String,
        /// What is asked for.
        goal: String,
        /// How to tell it was met.
        #[serde(default)]
        criteria: Vec<String>,
        /// What kind of job.
        kind: WorkKind,
        /// The folder of the repository: an existing one, or the folder of a new project when `new_repository` is set.
        #[serde(default)]
        repository: Option<String>,
        /// Make `repository` a new, empty git repository first. The folder must not exist yet, or be empty; its parent must exist.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        new_repository: bool,
        /// The names of files the person attached in this conversation, put in `docs/sources/` of the copy.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        sources: Vec<String>,
        /// The project whose board shows the tasks of the plan; without one, Start makes a project for the work.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        project: Option<ProjectKey>,
        /// The envelope proposed for the build, shown again on the review screen and approved there by Start.
        envelope: Envelope,
        /// How the agents of the build are arranged.
        #[serde(default)]
        structure: Option<Structure>,
        /// The ceiling proposed with this plan when the person has none saved yet. Filled in by Ranzip, never by the model.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        allowance: Option<Box<Allowance>>,
    },
    /// Ask for a change to the requirements, screens or plan of a work the person is reviewing (ADR-0105). The team changes the
    /// documents under the design limit and the person reviews them again; nothing is built. An envelope given here replaces the one
    /// proposed for the build, which is still approved only by the person's Start.
    ReviseWork {
        /// Which one.
        work: WorkId,
        /// What the person asked to change, in their words.
        request: String,
        /// Another envelope for the build, when the person asked for one.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        envelope: Option<Envelope>,
        /// The change is only to how it will be built (the tasks, the API, the data), so only the architects plan it again.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        plan: bool,
    },
    /// Ask for a change to a work that is already being built (ADR-0112). The architects plan it without running anything, only the
    /// tasks it touches wait, and the person approves what changes before it is built.
    ReplanWork {
        /// Which one.
        work: WorkId,
        /// What the person asked to change, in their words.
        request: String,
    },
    /// Go on with a piece of work from where it stopped, inside the envelope it has.
    ContinueWork {
        /// Which one.
        work: WorkId,
    },
    /// Give a piece of work a wider envelope.
    ExtendWork {
        /// Which one.
        work: WorkId,
        /// The envelope it will have.
        envelope: Envelope,
    },
    /// Stop a piece of work. What it did stays in its copy.
    StopWork {
        /// Which one.
        work: WorkId,
    },
    /// Something only the person can do. Nothing is applied.
    NeedsYou {
        /// What.
        what: String,
        /// Where.
        place: NeedsPlace,
    },
}

fn fact() -> MemoryKind {
    MemoryKind::Fact
}

fn sized(what: &str, text: &str, max: usize) -> Result<()> {
    if text.trim().is_empty() || text.chars().count() > max {
        return Err(invalid(format!("The {what} has 1 to {max} characters.")));
    }
    Ok(())
}

impl Operation {
    /// The tasks it points at.
    pub fn task_refs(&self) -> Vec<&TaskRef> {
        match self {
            Operation::CreateTask { depends_on, .. } => depends_on.iter().collect(),
            Operation::UpdateTask { task, depends_on, .. } => {
                std::iter::once(task).chain(depends_on.iter().flatten()).collect()
            }
            Operation::MoveTask { task, .. } | Operation::CommentTask { task, .. } | Operation::DeleteTask { task } => {
                vec![task]
            }
            _ => Vec::new(),
        }
    }

    /// What this operation makes, that a later step may name.
    fn makes(&self) -> Option<Thing<'_>> {
        Some(match self {
            Operation::CreateAgent { slug, .. } => Thing::Agent(slug.as_str()),
            Operation::AgentFromTemplate { template, slug } => {
                Thing::Agent(slug.as_ref().map_or(template.as_str(), |s| s.as_str()))
            }
            Operation::CreateTeam { slug, .. } => Thing::Team(slug.as_str()),
            Operation::CreateWorkflow { slug, .. } => Thing::Workflow(slug.as_str()),
            Operation::WorkflowFromTemplate { template, slug } => {
                Thing::Workflow(slug.as_ref().map_or(template.as_str(), |s| s.as_str()))
            }
            Operation::CreateProject { key, .. } => Thing::Project(key.as_str()),
            Operation::HireWorker { agent, .. } => Thing::Worker(agent.as_str()),
            _ => return None,
        })
    }

    /// What this operation names and cannot do without.
    fn needs(&self) -> Vec<Thing<'_>> {
        fn agent(slug: &AgentSlug) -> Thing<'_> {
            Thing::Agent(slug.as_str())
        }
        fn doer(who: &Option<Who>) -> Option<Thing<'_>> {
            match who {
                Some(Who::Agent { slug }) => Some(Thing::Agent(slug.as_str())),
                Some(Who::Team { slug }) => Some(Thing::Team(slug.as_str())),
                _ => None,
            }
        }
        let mut found = Vec::new();
        match self {
            Operation::UpdateAgent { agent: slug, .. }
            | Operation::ArchiveAgent { agent: slug }
            | Operation::DeleteAgent { agent: slug }
            | Operation::RunAgent { agent: slug, .. } => found.push(agent(slug)),
            Operation::CreateTeam { lead, members, .. } => {
                found.push(agent(lead));
                found.extend(members.iter().map(agent));
            }
            Operation::UpdateTeam { team, lead, members, .. } => {
                found.push(Thing::Team(team.as_str()));
                found.extend(lead.iter().chain(members.iter().flatten()).map(agent));
            }
            Operation::DeleteTeam { team } | Operation::RunTeam { team, .. } => found.push(Thing::Team(team.as_str())),
            Operation::CreateWorkflow { spec, .. } => found.extend(spec_needs(spec)),
            Operation::UpdateWorkflow { workflow, spec } => {
                found.push(Thing::Workflow(workflow.as_str()));
                found.extend(spec_needs(spec));
            }
            Operation::PublishWorkflow { workflow, .. }
            | Operation::EnableWorkflow { workflow, .. }
            | Operation::DeleteWorkflow { workflow }
            | Operation::RunWorkflow { workflow, .. } => found.push(Thing::Workflow(workflow.as_str())),
            Operation::CreateProject { manager, .. } => found.extend(manager.iter().map(agent)),
            Operation::UpdateProject { project, manager, .. } => {
                found.push(Thing::Project(project.as_str()));
                found.extend(manager.iter().map(agent));
            }
            Operation::CreateTask { project, assignee, .. } => {
                found.push(Thing::Project(project.as_str()));
                found.extend(doer(assignee));
            }
            Operation::UpdateTask { assignee, .. } => found.extend(doer(assignee)),
            Operation::HireWorker { agent: slug, kind, reports_to, .. } => {
                found.push(match kind {
                    WorkerKind::Agent => Thing::Agent(slug.as_str()),
                    WorkerKind::Team => Thing::Team(slug.as_str()),
                });
                found.extend(reports_to.iter().map(|s| Thing::Worker(s.as_str())));
            }
            Operation::EditWorker { agent: slug, reports_to, .. } => {
                found.push(Thing::Worker(slug.as_str()));
                found.extend(reports_to.iter().map(|s| Thing::Worker(s.as_str())));
            }
            Operation::Remember { agent: slug, .. } => found.extend(slug.iter().map(agent)),
            Operation::StartWork { envelope, .. }
            | Operation::DesignWork { envelope, .. }
            | Operation::ExtendWork { envelope, .. } => {
                found.extend(envelope.agents.iter().map(|a| Thing::Agent(a.as_str())));
                if let Operation::ExtendWork { work, .. } = self {
                    found.push(Thing::Work(*work));
                }
            }
            Operation::ContinueWork { work } | Operation::StopWork { work } | Operation::ReplanWork { work, .. } => {
                found.push(Thing::Work(*work))
            }
            Operation::ReviseWork { work, envelope, .. } => {
                found.push(Thing::Work(*work));
                found.extend(envelope.iter().flat_map(|e| e.agents.iter().map(|a| Thing::Agent(a.as_str()))));
            }
            _ => {}
        }
        found
    }

    fn description_length(&self) -> usize {
        match self {
            Operation::CreateProject { description, .. } | Operation::CreateTask { description, .. } => {
                description.chars().count()
            }
            Operation::UpdateProject { description, .. } | Operation::UpdateTask { description, .. } => {
                description.as_ref().map_or(0, |d| d.chars().count())
            }
            _ => 0,
        }
    }

    /// The one thing it acts on, when it acts on one.
    fn subject(&self) -> Option<Thing<'_>> {
        Some(match self {
            Operation::CreateAgent { slug, .. } => Thing::Agent(slug.as_str()),
            Operation::AgentFromTemplate { template, slug } => {
                Thing::Agent(slug.as_ref().map_or(template.as_str(), |s| s.as_str()))
            }
            Operation::UpdateAgent { agent, .. }
            | Operation::ArchiveAgent { agent }
            | Operation::DeleteAgent { agent }
            | Operation::RunAgent { agent, .. } => Thing::Agent(agent.as_str()),
            Operation::CreateTeam { slug, .. } => Thing::Team(slug.as_str()),
            Operation::UpdateTeam { team, .. } | Operation::DeleteTeam { team } | Operation::RunTeam { team, .. } => {
                Thing::Team(team.as_str())
            }
            Operation::CreateWorkflow { slug, .. } => Thing::Workflow(slug.as_str()),
            Operation::WorkflowFromTemplate { template, slug } => {
                Thing::Workflow(slug.as_ref().map_or(template.as_str(), |s| s.as_str()))
            }
            Operation::UpdateWorkflow { workflow, .. }
            | Operation::PublishWorkflow { workflow, .. }
            | Operation::EnableWorkflow { workflow, .. }
            | Operation::DeleteWorkflow { workflow }
            | Operation::RunWorkflow { workflow, .. } => Thing::Workflow(workflow.as_str()),
            Operation::CreateProject { key, .. } => Thing::Project(key.as_str()),
            Operation::UpdateProject { project, .. } => Thing::Project(project.as_str()),
            Operation::UpdateTask { task, .. }
            | Operation::MoveTask { task, .. }
            | Operation::CommentTask { task, .. }
            | Operation::DeleteTask { task } => Thing::Task(task),
            Operation::HireWorker { agent, .. } | Operation::EditWorker { agent, .. } => Thing::Worker(agent.as_str()),
            Operation::ContinueWork { work }
            | Operation::ExtendWork { work, .. }
            | Operation::StopWork { work }
            | Operation::ReviseWork { work, .. }
            | Operation::ReplanWork { work, .. } => Thing::Work(*work),
            Operation::StartWork { .. }
            | Operation::DesignWork { .. }
            | Operation::CreateTask { .. }
            | Operation::AddServer { .. }
            | Operation::SetAllocationPolicy { .. }
            | Operation::Remember { .. }
            | Operation::NeedsYou { .. } => return None,
        })
    }

    /// Whether `later` builds on what this operation does to the same thing: left undone, `later` would act on something
    /// other than the plan showed. Running and commenting change nothing others build on, and turning a workflow off is
    /// never held back.
    pub fn bears_on(&self, later: &Operation) -> bool {
        let changes = !matches!(
            self,
            Operation::RunAgent { .. }
                | Operation::RunTeam { .. }
                | Operation::RunWorkflow { .. }
                | Operation::CommentTask { .. }
        );
        let off = matches!(later, Operation::EnableWorkflow { enabled: false, .. });
        changes && !off && self.subject().is_some_and(|subject| later.subject() == Some(subject))
    }

    /// Check the shape of one operation: sizes and the texts that may not be empty.
    pub fn validate(&self) -> Result<()> {
        match self {
            Operation::CreateAgent { name, .. }
            | Operation::CreateTeam { name, .. }
            | Operation::CreateProject { name, .. } => sized("name", name, MAX_NAME)?,
            Operation::UpdateAgent { name: Some(name), .. }
            | Operation::UpdateTeam { name: Some(name), .. }
            | Operation::UpdateProject { name: Some(name), .. } => sized("name", name, MAX_NAME)?,
            Operation::AgentFromTemplate { template, .. } | Operation::WorkflowFromTemplate { template, .. } => {
                sized("template", template, MAX_NAME)?
            }
            Operation::CreateTask { title, depends_on, .. } => {
                sized("title", title, MAX_TITLE)?;
                few_dependencies(depends_on)?;
            }
            Operation::UpdateTask { title, depends_on, .. } => {
                if let Some(title) = title {
                    sized("title", title, MAX_TITLE)?;
                }
                few_dependencies(depends_on.as_deref().unwrap_or_default())?;
            }
            Operation::CommentTask { text, .. } => sized("comment", text, MAX_COMMENT)?,
            Operation::HireWorker { role, department, .. } => {
                sized("role", role, MAX_NAME)?;
                sized("department", department, MAX_NAME)?;
            }
            Operation::AddServer { catalogue, .. } => sized("catalogue entry", catalogue, MAX_NAME)?,
            Operation::Remember { content, subject, kind, .. } => {
                sized("memory", content, MemoryItem::MAX_CONTENT)?;
                if let Some(subject) = subject {
                    sized("subject", subject, MemoryItem::MAX_SUBJECT)?;
                }
                if !matches!(kind, MemoryKind::Fact | MemoryKind::Preference) {
                    return Err(invalid("A plan remembers a fact or a preference."));
                }
            }
            Operation::RunAgent { prompt, .. } | Operation::RunTeam { prompt, .. } => {
                sized("task", prompt, MAX_PROMPT)?
            }
            Operation::SetAllocationPolicy {
                class_models,
                max_escalations,
                advanced_weekly_cap_micros,
                no_advanced_cap,
                ..
            } => {
                if *no_advanced_cap && advanced_weekly_cap_micros.is_some() {
                    return Err(invalid("A plan either sets the cap of the advanced models or takes it away."));
                }
                let mut policy = crate::allocation::AllocationPolicy::default();
                if let Some(models) = class_models {
                    policy.class_models.clone_from(models);
                }
                if let Some(n) = max_escalations {
                    policy.max_escalations = *n;
                }
                policy.advanced_weekly_cap_micros = *advanced_weekly_cap_micros;
                policy.validate()?;
            }
            Operation::StartWork { title, goal, criteria, repository, envelope, structure, allowance, .. } => {
                check_work(
                    title,
                    goal,
                    criteria,
                    repository.as_deref(),
                    envelope,
                    structure.as_ref(),
                    allowance.as_deref(),
                )?;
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
                ..
            } => {
                check_work(
                    title,
                    goal,
                    criteria,
                    repository.as_deref(),
                    envelope,
                    structure.as_ref(),
                    allowance.as_deref(),
                )?;
                // Software built from approved requirements is reviewed by an agent that wrote none of it (ADR-0110): the work is
                // proposed with the right to review and with an agent besides the one that builds.
                if *kind == crate::work::WorkKind::Software
                    && (!envelope.access.iter().any(|a| a == crate::envelope::REVIEW_ACCESS)
                        || envelope.agents.len() < 2)
                {
                    return Err(invalid(
                        "A system is reviewed by an agent that wrote none of it: name at least two agents (one builds, another reviews, for example coder and code-reviewer) and add `review:code` to the access.",
                    ));
                }
                let problems = brief.problems();
                if !problems.is_empty() {
                    return Err(invalid(format!(
                        "The interview is not finished: {} Ask the person, then propose it again.",
                        problems.join(" ")
                    )));
                }
                if *new_repository && repository.is_none() {
                    return Err(invalid("A new project needs the folder it will be made in."));
                }
                if sources.len() > crate::execution::MAX_ATTACHMENTS
                    || sources.iter().any(|n| n.is_empty() || n.len() > 255)
                {
                    return Err(invalid(format!(
                        "At most {} attached files, each named as the conversation shows it.",
                        crate::execution::MAX_ATTACHMENTS
                    )));
                }
            }
            Operation::ExtendWork { envelope, .. } => envelope.validate().map_err(invalid)?,
            Operation::ReviseWork { request, envelope, .. } => {
                sized("request", request, crate::design::MAX_REVISION)?;
                if let Some(envelope) = envelope {
                    envelope.validate().map_err(invalid)?;
                }
            }
            Operation::ReplanWork { request, .. } => sized("request", request, crate::design::MAX_REVISION)?,
            Operation::NeedsYou { what, .. } => sized("step", what, MAX_STEP_WHY)?,
            _ => {}
        }
        if self.description_length() > MAX_DESCRIPTION {
            return Err(invalid(format!("A description is at most {} characters.", MAX_DESCRIPTION)));
        }
        let size = serde_json::to_vec(self).map(|bytes| bytes.len()).unwrap_or(usize::MAX);
        if size > MAX_OPERATION_BYTES {
            return Err(invalid(format!("One step is larger than {} KB.", MAX_OPERATION_BYTES / 1024)));
        }
        Ok(())
    }
}

/// What a start of work and a design of one both check: the texts, the folder, the envelope, the arrangement and the ceiling.
fn check_work(
    title: &str,
    goal: &str,
    criteria: &[String],
    repository: Option<&str>,
    envelope: &Envelope,
    structure: Option<&Structure>,
    allowance: Option<&Allowance>,
) -> Result<()> {
    if let Some(allowance) = allowance {
        allowance.validate().map_err(invalid)?;
        if let Some(excess) = allowance.admits(envelope).first() {
            return Err(invalid(format!("The ceiling proposed with the plan does not hold it: {}", excess.message)));
        }
    }
    if let Some(structure) = structure {
        let agents: BTreeSet<AgentSlug> = envelope.agents.iter().filter_map(|a| AgentSlug::new(a).ok()).collect();
        structure.validate(Some(&agents))?;
    }
    sized("title", title, crate::work::MAX_TITLE)?;
    sized("goal", goal, crate::work::MAX_GOAL)?;
    if criteria.len() > crate::work::MAX_CRITERIA {
        return Err(invalid(format!("A piece of work has at most {} criteria.", crate::work::MAX_CRITERIA)));
    }
    for criterion in criteria {
        sized("criterion", criterion, crate::work::MAX_TEXT)?;
    }
    if let Some(folder) = repository
        && (folder.len() > 1000 || folder.contains('\0') || !std::path::Path::new(folder).is_absolute())
    {
        return Err(invalid("The repository is the full path of a folder."));
    }
    envelope.validate().map_err(invalid)
}

/// A task waits for a few tasks, each named once.
fn few_dependencies(depends_on: &[TaskRef]) -> Result<()> {
    if depends_on.len() > MAX_DEPENDENCIES {
        return Err(invalid(format!("A task depends on at most {MAX_DEPENDENCIES} others.")));
    }
    if depends_on.iter().enumerate().any(|(at, one)| depends_on[..at].contains(one)) {
        return Err(invalid("A task names each task it waits for once."));
    }
    Ok(())
}

/// A resource one step makes and another may name.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Thing<'a> {
    Agent(&'a str),
    Team(&'a str),
    Workflow(&'a str),
    Project(&'a str),
    Worker(&'a str),
    Task(&'a TaskRef),
    Work(WorkId),
}

fn spec_needs(spec: &WorkflowSpec) -> impl Iterator<Item = Thing<'_>> {
    spec.steps.iter().filter_map(|step| match &step.kind {
        StepKind::Agent { agent, .. } | StepKind::Loop { agent, .. } => Some(Thing::Agent(agent.as_str())),
        StepKind::Team { team, .. } => Some(Thing::Team(team.as_str())),
        StepKind::Workflow { workflow, .. } => Some(Thing::Workflow(workflow.as_str())),
        StepKind::Task { project, .. } => Some(Thing::Project(project.as_str())),
        _ => None,
    })
}

// ---------------------------------------------------------------------------------------------------------------------
// Sensitivity

/// Why a step still asks on its own after the plan was approved.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sensitivity {
    /// It archives or deletes something.
    Removes,
    /// An agent gets more it may reach, or tools that can change or reach things.
    WidensAccess,
    /// An agent may do more without asking.
    ElevatesLevel,
    /// It rewrites what an agent that acts without asking is told.
    ChangesTrusted,
    /// It connects something outside.
    Connects,
    /// It starts a run, which spends.
    Spends,
    /// Something will run with nobody watching.
    Unattended,
    /// A worker may act more on its own.
    GrantsAutonomy,
    /// A worker may spend, or spend more.
    SetsBudget,
}

/// What is true now about what a step changes. For a template, what the template brings.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Known {
    /// The access entries.
    pub access: Vec<String>,
    /// The tool patterns.
    pub tools: Vec<String>,
    /// The level.
    pub level: Option<PermissionLevel>,
    /// The worker's autonomy: for an agent, the most it has as a worker or through a team that is one; for a team being
    /// hired, that of its lead, whose limits the team's take the place of.
    pub autonomy: Option<AutonomyLevel>,
    /// The worker's weekly budget; for a team being hired, its lead's.
    pub budget_micros: Option<u64>,
    /// The calls of the worker that always ask.
    pub still_ask: Vec<String>,
    /// Whether the workflow is on.
    pub workflow_enabled: bool,
    /// Whether the version to publish has steps that act without asking.
    pub acts_without_asking: bool,
    /// Whether the agent has tools it uses without asking, whatever its level.
    pub always_allows: bool,
    /// Whether the task is In progress, so that giving it to an agent or a team starts a run.
    pub in_progress: bool,
    /// The fingerprint of what the step acts on, for a step bound to it.
    pub against: Option<String>,
    /// The steps of the workflow to publish that act without asking, by title.
    pub acts: Vec<String>,
    /// Whether a run waits on this task: its own, or that of a task it holds back.
    pub releases_run: bool,
    /// The team's lead.
    pub lead: Option<String>,
    /// The team's lead and members.
    pub members: Vec<String>,
    /// The project's manager.
    pub manager: Option<String>,
    /// Whether what the step does to a task starts a workflow that is on.
    pub starts_workflow: bool,
    /// Whether something that already runs on its own names what the step makes or changes: a workflow that is on, or
    /// a manager's scheduled week.
    pub runs_unattended: bool,
}

/// Whether an access entry only names who may be asked or what may be read inside Ranzip. Anything that writes is not quiet: a
/// trusted agent writes to a project without asking.
pub fn quiet_access(entry: &str) -> bool {
    ["agent:", "org:", "project:"].iter().any(|kind| entry.starts_with(kind)) && !entry.ends_with(":write")
}

/// Whether a tool pattern only reads what Ranzip holds or computes locally.
pub fn quiet_tool(pattern: &str) -> bool {
    QUIET_TOOLS.contains(&pattern) || QUIET_TOOL_PREFIXES.iter().any(|prefix| pattern.starts_with(prefix))
}

fn widens(access: &[String], tools: &[String], now: &Known) -> bool {
    let known_access: BTreeSet<&str> = now.access.iter().map(String::as_str).collect();
    let known_tools: BTreeSet<&str> = now.tools.iter().map(String::as_str).collect();
    access.iter().any(|e| !quiet_access(e) && !known_access.contains(e.as_str()))
        || tools.iter().any(|t| !quiet_tool(t) && !known_tools.contains(t.as_str()))
}

fn elevates(level: Option<PermissionLevel>, now: Option<PermissionLevel>) -> bool {
    level.is_some_and(|level| level > now.unwrap_or_default())
}

/// Why this step must still ask, from the operation and what is true now. Empty: the plan's approval covers it.
pub fn sensitivity(operation: &Operation, now: &Known) -> Vec<Sensitivity> {
    use Sensitivity as S;
    let mut found = Vec::new();
    let nothing = Known::default();
    match operation {
        Operation::CreateAgent { access, tools, level, .. } => {
            if widens(access, tools, &nothing) {
                found.push(S::WidensAccess);
            }
            if elevates(*level, None) {
                found.push(S::ElevatesLevel);
            }
        }
        Operation::AgentFromTemplate { .. } => {
            if widens(&now.access, &now.tools, &nothing) {
                found.push(S::WidensAccess);
            }
            if elevates(now.level, None) {
                found.push(S::ElevatesLevel);
            }
        }
        Operation::UpdateAgent { access, tools, level, instructions, model, .. } => {
            let access = access.as_deref().unwrap_or_default();
            let tools = tools.as_deref().unwrap_or_default();
            if widens(access, tools, now) {
                found.push(S::WidensAccess);
            }
            if elevates(*level, now.level) {
                found.push(S::ElevatesLevel);
            }
            let unattended = now.level.is_some_and(|l| l > PermissionLevel::Careful)
                || now.autonomy.is_some_and(|a| a > AutonomyLevel::Ask)
                || now.always_allows;
            let rewritten = instructions.is_some() && unattended;
            if rewritten || (now.runs_unattended && (instructions.is_some() || model.is_some())) {
                found.push(S::ChangesTrusted);
            }
        }
        Operation::ArchiveAgent { .. }
        | Operation::DeleteAgent { .. }
        | Operation::DeleteTeam { .. }
        | Operation::DeleteWorkflow { .. }
        | Operation::DeleteTask { .. } => found.push(S::Removes),
        Operation::AddServer { .. } => found.push(S::Connects),
        Operation::RunAgent { .. }
        | Operation::RunTeam { .. }
        | Operation::RunWorkflow { .. }
        | Operation::MoveTask { state: TaskState::InProgress, .. } => found.push(S::Spends),
        // Approving the step is approving the envelope: money, time, and commands that run without asking. It asks as a step of its own.
        // One that runs contained (ADR-0103) is covered by the approval of the plan, which shows the envelope: nothing more is asked.
        Operation::StartWork { envelope, .. } if envelope.permissions == crate::envelope::PermissionMode::Contained => {
        }
        Operation::StartWork { .. } => found.extend([S::Spends, S::GrantsAutonomy]),
        // The design runs contained, writes only under docs/ and is held to the design limit; the build's envelope is approved by the
        // person's Start on the review screen, a step of its own. The approval of the plan is the confirmation of the summary.
        Operation::DesignWork { .. } => {}
        // A change to documents under the design limit; a new build envelope still waits for Start.
        Operation::ReviseWork { .. } => {}
        // Planned inside the envelope already approved; what changes waits for the person's approval of the change itself.
        Operation::ReplanWork { .. } => {}
        // An envelope also carries the permission mode, so widening it may widen who is asked.
        Operation::ExtendWork { .. } => found.extend([S::SetsBudget, S::GrantsAutonomy]),
        Operation::EnableWorkflow { enabled: true, .. } => found.push(S::Unattended),
        Operation::PublishWorkflow { .. } if now.workflow_enabled || now.acts_without_asking => {
            found.push(S::Unattended)
        }
        Operation::HireWorker { autonomy, weekly_budget_micros, .. } => {
            // `now` holds something only for a team whose lead is a worker.
            if *autonomy > AutonomyLevel::Ask || now.autonomy.is_some_and(|lead| *autonomy > lead) {
                found.push(S::GrantsAutonomy);
            }
            let cap_lost = now.budget_micros.is_some_and(|cap| weekly_budget_micros.is_none_or(|next| next > cap));
            if weekly_budget_micros.is_some() || cap_lost {
                found.push(S::SetsBudget);
            }
        }
        Operation::UpdateTeam { lead, members, .. } => {
            let new_lead = lead.as_ref().is_some_and(|l| now.lead.as_deref() != Some(l.as_str()));
            let new_member = members.iter().flatten().any(|m| !now.members.iter().any(|had| had == m.as_str()));
            if new_lead || new_member {
                found.push(S::WidensAccess);
            }
        }
        Operation::UpdateProject { manager, .. }
            if manager.as_ref().is_some_and(|m| now.manager.as_deref() != Some(m.as_str())) =>
        {
            found.push(S::WidensAccess)
        }
        // It sets what the models of delegated work cost and may reach, so a person approves it as a step of its own.
        Operation::SetAllocationPolicy { .. } => found.extend([S::ChangesTrusted, S::SetsBudget]),
        Operation::EditWorker { autonomy, weekly_budget_micros, still_ask, rank, class, model, .. } => {
            // A rank, a class or a model of its own can cost more (a rank is read as a class for the hard and the planning tasks), so
            // each asks like a budget does.
            if rank.is_some() || class.is_some() || model.is_some() {
                found.push(S::SetsBudget);
            }
            let freer =
                autonomy.is_some_and(|a| a > AutonomyLevel::Ask && a > now.autonomy.unwrap_or(AutonomyLevel::Suggest));
            let asks_less =
                still_ask.as_ref().is_some_and(|next| now.still_ask.iter().any(|entry| !next.contains(entry)));
            if freer || asks_less {
                found.push(S::GrantsAutonomy);
            }
            if weekly_budget_micros.is_some_and(|next| now.budget_micros.is_none_or(|before| next > before)) {
                found.push(S::SetsBudget);
            }
        }
        Operation::UpdateTask { assignee, .. } if now.in_progress && assignee.as_ref().is_some_and(Who::runs) => {
            found.push(S::Spends)
        }
        _ => {}
    }
    // Finishing, unblocking or removing a task can let a run that was waiting for it start.
    let unblocks = matches!(
        operation,
        Operation::MoveTask { .. } | Operation::DeleteTask { .. } | Operation::UpdateTask { depends_on: Some(_), .. }
    );
    let sets_off = matches!(operation, Operation::CreateTask { .. } | Operation::MoveTask { .. });
    if ((now.releases_run && unblocks) || (now.starts_workflow && sets_off)) && !found.contains(&S::Spends) {
        found.push(S::Spends);
    }
    let fills_in = matches!(
        operation,
        Operation::CreateAgent { .. }
            | Operation::AgentFromTemplate { .. }
            | Operation::CreateTeam { .. }
            | Operation::PublishWorkflow { .. }
            | Operation::CreateProject { .. }
    );
    if now.runs_unattended && fills_in && !found.contains(&S::Unattended) {
        found.push(S::Unattended);
    }
    found
}

// ---------------------------------------------------------------------------------------------------------------------
// Drafts

/// What kind of thing exists already.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResourceKind {
    /// An agent.
    Agent,
    /// A team.
    Team,
    /// A workflow.
    Workflow,
    /// A project.
    Project,
    /// A task.
    Task,
    /// A worker.
    Worker,
    /// An MCP server.
    Server,
    /// A connection to a service.
    Connection,
}

/// Something that exists and the plan builds on.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Reused {
    /// What kind.
    pub kind: ResourceKind,
    /// Its name (slug, key or name).
    pub name: String,
    /// Why it fits.
    #[serde(default)]
    pub note: String,
}

/// One step as proposed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct StepDraft {
    /// What to do.
    pub operation: Operation,
    /// Why, in a line.
    #[serde(default)]
    pub why: String,
}

/// A plan as proposed.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanDraft {
    /// A short name for it.
    pub title: String,
    /// What it achieves, for the person.
    #[serde(default)]
    pub summary: String,
    /// What exists and is used.
    #[serde(default)]
    pub reused: Vec<Reused>,
    /// What it does, in order.
    pub steps: Vec<StepDraft>,
    /// What was asked that Ranzip cannot do yet.
    #[serde(default)]
    pub not_possible: Vec<String>,
}

impl PlanDraft {
    /// Check the shape: sizes, counts and that references point backwards at steps that make what they name.
    pub fn validate(&self) -> Result<()> {
        sized("title", &self.title, MAX_PLAN_TITLE)?;
        if self.summary.chars().count() > MAX_PLAN_SUMMARY {
            return Err(invalid(format!("The summary has {MAX_PLAN_SUMMARY} characters at most.")));
        }
        if self.steps.is_empty() || self.steps.len() > MAX_PLAN_STEPS {
            return Err(invalid(format!("A plan has 1 to {MAX_PLAN_STEPS} steps.")));
        }
        if self.reused.len() > MAX_REUSED
            || self.reused.iter().any(|r| r.name.chars().count() > MAX_TITLE || r.note.chars().count() > MAX_STEP_WHY)
        {
            return Err(invalid(format!("A plan lists {MAX_REUSED} reused resources at most, with short notes.")));
        }
        if self.not_possible.len() > MAX_NOT_POSSIBLE || self.not_possible.iter().any(|t| t.chars().count() > 500) {
            return Err(invalid(format!("A plan lists {MAX_NOT_POSSIBLE} things it cannot do at most, each short.")));
        }
        for (index, step) in self.steps.iter().enumerate() {
            if step.why.chars().count() > MAX_STEP_WHY {
                return Err(invalid(format!("Step {index}: the reason has {MAX_STEP_WHY} characters at most.")));
            }
            step.operation.validate().map_err(|e| invalid(format!("Step {index}: {e}")))?;
            for reference in step.operation.task_refs() {
                if let TaskRef::Step { step: other } = reference {
                    let makes_task = *other < index
                        && matches!(self.steps.get(*other).map(|s| &s.operation), Some(Operation::CreateTask { .. }));
                    if !makes_task {
                        return Err(invalid(format!(
                            "Step {index}: step {other} is not an earlier step that creates a task."
                        )));
                    }
                }
            }
        }
        if serde_json::to_vec(self).map(|b| b.len()).unwrap_or(usize::MAX) > MAX_PLAN_BYTES {
            return Err(invalid(format!("The plan is larger than {} KB.", MAX_PLAN_BYTES / 1024)));
        }
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Plans

/// Where a plan stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanStatus {
    /// Waiting for the person's answer.
    Proposed,
    /// Approved, not started.
    Approved,
    /// Being applied.
    Applying,
    /// A step waits for the person.
    Waiting,
    /// Every step is over.
    Done,
    /// A step failed; the rest was skipped.
    Failed,
    /// The person stopped it.
    Stopped,
    /// The person refused it.
    Rejected,
    /// A newer plan took its place.
    Replaced,
}

impl PlanStatus {
    /// The name stored.
    pub fn as_str(self) -> &'static str {
        match self {
            PlanStatus::Proposed => "proposed",
            PlanStatus::Approved => "approved",
            PlanStatus::Applying => "applying",
            PlanStatus::Waiting => "waiting",
            PlanStatus::Done => "done",
            PlanStatus::Failed => "failed",
            PlanStatus::Stopped => "stopped",
            PlanStatus::Rejected => "rejected",
            PlanStatus::Replaced => "replaced",
        }
    }

    /// Whether steps may still be applied.
    pub fn is_running(self) -> bool {
        matches!(self, PlanStatus::Approved | PlanStatus::Applying | PlanStatus::Waiting)
    }

    /// Whether it still wants something from someone.
    pub fn is_open(self) -> bool {
        self == PlanStatus::Proposed || self.is_running()
    }
}

/// Where one step stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepStatus {
    /// Not started.
    Pending,
    /// Waiting for the person's own answer.
    Waiting,
    /// The person said yes to this step.
    Cleared,
    /// Being applied.
    Applying,
    /// Applied.
    Done,
    /// It failed.
    Failed,
    /// Not applied: the plan stopped or failed, or it needed a refused step.
    Skipped,
    /// The person said no to this step.
    Refused,
    /// Only the person can do it.
    NeedsYou,
}

impl StepStatus {
    /// Whether nothing more happens to it.
    pub fn is_over(self) -> bool {
        matches!(
            self,
            StepStatus::Done | StepStatus::Failed | StepStatus::Skipped | StepStatus::Refused | StepStatus::NeedsYou
        )
    }
}

/// One step of a stored plan.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PlanStep {
    /// What it does.
    pub operation: Operation,
    /// Why.
    #[serde(default)]
    pub why: String,
    /// Why it still asks on its own; empty when the plan's answer covers it.
    #[serde(default)]
    pub sensitivity: Vec<Sensitivity>,
    /// The fingerprint of this step in this plan.
    pub hash: String,
    /// The fingerprint of what the step acts on, for a step whose answer is only about that: as it was when the plan was
    /// read, or when the step was asked about. Applying it to anything else is refused.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub against: Option<String>,
    /// The steps of the workflow a step publishes that will act without asking, as they were read.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acts: Vec<String>,
    /// Where it stands.
    pub status: StepStatus,
    /// What it made (a slug, a key, a run id).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub result: Option<String>,
    /// Why it failed or was skipped.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub error: Option<String>,
    /// Who answered it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub decided_by: Option<String>,
    /// When it last changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub changed_at: Option<Timestamp>,
}

/// An answer a person gives, to a plan or to one of its steps.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Decision {
    /// Yes or no.
    pub approve: bool,
    /// The fingerprint that was read.
    pub hash: String,
    /// Who.
    pub by: String,
    /// Whether a program answered on its own. Plans refuse that.
    pub automatic: bool,
}

/// A plan the assistant proposed, as stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Plan {
    /// Its id.
    pub id: PlanId,
    /// The owner.
    pub tenant: TenantId,
    /// The conversation it belongs to.
    pub conversation: ConversationId,
    /// The run that proposed it.
    pub proposed_by: ExecutionId,
    /// A short name.
    pub title: String,
    /// What it achieves.
    #[serde(default)]
    pub summary: String,
    /// What exists and is used.
    #[serde(default)]
    pub reused: Vec<Reused>,
    /// What cannot be done yet.
    #[serde(default)]
    pub not_possible: Vec<String>,
    /// What it does.
    pub steps: Vec<PlanStep>,
    /// Where it stands.
    pub status: PlanStatus,
    /// The fingerprint of what was proposed.
    pub hash: String,
    /// When it was proposed.
    pub created_at: Timestamp,
    /// When it was answered.
    #[serde(default)]
    pub decided_at: Option<Timestamp>,
    /// Who answered.
    #[serde(default)]
    pub decided_by: Option<String>,
    /// When it last changed.
    pub updated_at: Timestamp,
    /// The plan that took its place.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replaced_by: Option<PlanId>,
    /// Goes up with every write. The store keeps it.
    #[serde(default)]
    pub revision: u64,
}

fn step_hash(plan: PlanId, index: usize, step: &PlanStep) -> String {
    canonical_hash(&json!({"plan": plan, "step": index, "operation": step.operation, "sensitivity": step.sensitivity,
        "against": step.against, "acts": step.acts}))
}

impl Plan {
    /// Turn a checked draft into a proposed plan. `sensitivity` has one entry for each step.
    pub fn propose(
        tenant: TenantId,
        conversation: ConversationId,
        proposed_by: ExecutionId,
        draft: PlanDraft,
        sensitivity: Vec<Vec<Sensitivity>>,
        now: Timestamp,
    ) -> Plan {
        let id = PlanId::new();
        let mut reasons = sensitivity.into_iter();
        let steps = draft
            .steps
            .into_iter()
            .enumerate()
            .map(|(index, step)| {
                // A missing entry means the caller broke the contract: such a step asks rather than runs.
                let sensitivity = reasons.next().unwrap_or_else(|| vec![Sensitivity::WidensAccess]);
                let mut step = PlanStep {
                    hash: String::new(),
                    against: None,
                    acts: Vec::new(),
                    operation: step.operation,
                    why: step.why,
                    sensitivity,
                    status: StepStatus::Pending,
                    result: None,
                    error: None,
                    decided_by: None,
                    changed_at: None,
                };
                step.hash = step_hash(id, index, &step);
                step
            })
            .collect();
        let mut plan = Plan {
            id,
            tenant,
            conversation,
            proposed_by,
            title: draft.title,
            summary: draft.summary,
            reused: draft.reused,
            not_possible: draft.not_possible,
            steps,
            status: PlanStatus::Proposed,
            hash: String::new(),
            created_at: now,
            decided_at: None,
            decided_by: None,
            updated_at: now,
            replaced_by: None,
            revision: 0,
        };
        plan.hash = plan.content_hash();
        plan
    }

    fn content_hash(&self) -> String {
        let steps: Vec<Value> = self
            .steps
            .iter()
            .map(
                |s| json!({"operation": s.operation, "why": s.why, "sensitivity": s.sensitivity, "against": s.against}),
            )
            .collect();
        canonical_hash(&json!({
            "plan": self.id,
            "title": self.title,
            "summary": self.summary,
            "reused": self.reused,
            "not_possible": self.not_possible,
            "steps": steps,
        }))
    }

    /// Whether what is stored is still what was fingerprinted, step by step.
    pub fn hash_is_current(&self) -> bool {
        self.hash == self.content_hash()
            && self.steps.iter().enumerate().all(|(i, s)| s.hash == step_hash(self.id, i, s))
    }

    /// Fingerprint again a step that changed, and the plan with it.
    fn sign(&mut self, index: usize) {
        let id = self.id;
        if let Some(step) = self.steps.get_mut(index) {
            step.hash = step_hash(id, index, step);
        }
        self.hash = self.content_hash();
    }

    /// Say what a step was read against, and which steps of a workflow it publishes will act without asking, before
    /// anybody answers the plan.
    pub fn bind(&mut self, index: usize, against: String, acts: Vec<String>) -> Result<()> {
        if self.status != PlanStatus::Proposed {
            return Err(refused("plan.answered"));
        }
        self.intact()?;
        self.step(index)?;
        if let Some(step) = self.steps.get_mut(index) {
            step.against = Some(against);
            step.acts = acts;
        }
        self.sign(index);
        Ok(())
    }

    fn check_answer(&self, decision: &Decision, expected: &str) -> Result<()> {
        if decision.automatic || decision.by.trim().is_empty() {
            return Err(refused("plan.person_only"));
        }
        if decision.hash != expected || !self.hash_is_current() {
            return Err(refused("plan.stale"));
        }
        Ok(())
    }

    /// The person's answer to the whole plan.
    pub fn decide(&mut self, decision: &Decision, now: Timestamp) -> Result<()> {
        match self.status {
            PlanStatus::Proposed => {}
            PlanStatus::Replaced => return Err(refused("plan.replaced")),
            _ => return Err(refused("plan.answered")),
        }
        self.check_answer(decision, &self.hash)?;
        self.status = if decision.approve { PlanStatus::Approved } else { PlanStatus::Rejected };
        self.decided_at = Some(now);
        self.decided_by = Some(decision.by.clone());
        self.updated_at = now;
        Ok(())
    }

    fn step(&self, index: usize) -> Result<&PlanStep> {
        self.steps.get(index).ok_or_else(|| Error::Missing(format!("The plan has no step {index}.")))
    }

    fn running(&self) -> Result<()> {
        if self.status.is_running() { Ok(()) } else { Err(refused("plan.not_running")) }
    }

    /// What is stored must still be what was fingerprinted before anything more is done with it.
    fn intact(&self) -> Result<()> {
        if self.hash_is_current() { Ok(()) } else { Err(refused("plan.altered")) }
    }

    /// Steps go in order: every earlier one is over, and those this one needs were done.
    fn in_turn(&self, index: usize) -> Result<()> {
        if self.steps.iter().take(index).any(|s| !s.status.is_over()) {
            return Err(refused("plan.order"));
        }
        if self.blocked_by(index).is_some() {
            return Err(refused("plan.dependency"));
        }
        Ok(())
    }

    /// The earlier step this one needs and that ended without being done, if there is one.
    pub fn blocked_by(&self, index: usize) -> Option<usize> {
        let operation = &self.steps.get(index)?.operation;
        let needs = operation.needs();
        let refs = operation.task_refs();
        self.steps.iter().take(index).enumerate().position(|(at, earlier)| {
            earlier.status.is_over()
                && earlier.status != StepStatus::Done
                && (refs.iter().any(|r| matches!(r, TaskRef::Step { step } if *step == at))
                    || earlier.operation.makes().is_some_and(|made| needs.contains(&made))
                    || earlier.operation.bears_on(operation))
        })
    }

    /// What is true when a step is about to be applied may ask for more than what was true when the plan was read. New
    /// reasons are added to the step, which then needs an answer that covers them. Returns whether any was new.
    pub fn reassess(&mut self, index: usize, found: &[Sensitivity], now: Timestamp) -> Result<bool> {
        self.running()?;
        self.intact()?;
        let step = self.step(index)?;
        if step.status.is_over() || step.status == StepStatus::Applying {
            return Err(refused("plan.busy"));
        }
        let new: Vec<Sensitivity> = found.iter().filter(|r| !step.sensitivity.contains(r)).copied().collect();
        if new.is_empty() {
            return Ok(false);
        }
        if let Some(step) = self.steps.get_mut(index) {
            step.sensitivity.extend(new);
            step.sensitivity.sort();
            step.sensitivity.dedup();
            if step.status == StepStatus::Cleared {
                step.status = StepStatus::Pending;
                step.decided_by = None;
            }
            step.changed_at = Some(now);
        }
        self.sign(index);
        self.updated_at = now;
        Ok(true)
    }

    fn set_step(&mut self, index: usize, status: StepStatus, now: Timestamp) {
        if let Some(step) = self.steps.get_mut(index) {
            step.status = status;
            step.changed_at = Some(now);
        }
        self.updated_at = now;
    }

    fn settle(&mut self) {
        if self.status.is_running() {
            self.status =
                if self.steps.iter().all(|s| s.status.is_over()) { PlanStatus::Done } else { PlanStatus::Applying };
        }
    }

    /// Ask the person about a sensitive step. `seen` is the fingerprint of what it acts on as it is now; a step not read
    /// against anything before is bound to it, so the answer is about that.
    pub fn wait_on(&mut self, index: usize, seen: Option<String>, now: Timestamp) -> Result<()> {
        self.running()?;
        self.intact()?;
        self.in_turn(index)?;
        let step = self.step(index)?;
        if step.status != StepStatus::Pending || step.sensitivity.is_empty() {
            return Err(refused("plan.step_not_waiting"));
        }
        if step.against.is_none() && seen.is_some() {
            if let Some(step) = self.steps.get_mut(index) {
                step.against = seen;
            }
            self.sign(index);
        }
        self.set_step(index, StepStatus::Waiting, now);
        self.status = PlanStatus::Waiting;
        Ok(())
    }

    /// The person's answer to one waiting step.
    pub fn decide_step(&mut self, index: usize, decision: &Decision, now: Timestamp) -> Result<()> {
        self.running()?;
        let step = self.step(index)?;
        if step.status != StepStatus::Waiting {
            return Err(refused("plan.step_not_waiting"));
        }
        self.check_answer(decision, &step.hash)?;
        let status = if decision.approve { StepStatus::Cleared } else { StepStatus::Refused };
        self.set_step(index, status, now);
        if let Some(step) = self.steps.get_mut(index) {
            step.decided_by = Some(decision.by.clone());
        }
        self.status = PlanStatus::Applying;
        self.settle();
        Ok(())
    }

    /// Mark a step as being applied. `found` is why it would ask now: every reason must be one the step already carries,
    /// and a step with reasons needs its own yes first.
    pub fn begin_step(&mut self, index: usize, found: &[Sensitivity], now: Timestamp) -> Result<()> {
        self.running()?;
        self.intact()?;
        self.in_turn(index)?;
        let step = self.step(index)?;
        if matches!(step.operation, Operation::NeedsYou { .. }) {
            return Err(refused("plan.person_step"));
        }
        if found.iter().any(|reason| !step.sensitivity.contains(reason)) {
            return Err(refused("plan.step_needs_answer"));
        }
        match step.status {
            StepStatus::Cleared => {}
            StepStatus::Pending if step.sensitivity.is_empty() => {}
            StepStatus::Pending => return Err(refused("plan.step_needs_answer")),
            _ => return Err(refused("plan.busy")),
        }
        self.set_step(index, StepStatus::Applying, now);
        if let Some(step) = self.steps.get_mut(index) {
            step.error = None;
        }
        self.status = PlanStatus::Applying;
        Ok(())
    }

    /// Record how a step ended. A failure skips what was left. A plan stopped meanwhile stays stopped.
    pub fn finish_step(
        &mut self,
        index: usize,
        outcome: std::result::Result<Option<String>, String>,
        now: Timestamp,
    ) -> Result<()> {
        if self.step(index)?.status != StepStatus::Applying {
            return Err(refused("plan.busy"));
        }
        let failed = outcome.is_err();
        self.set_step(index, if failed { StepStatus::Failed } else { StepStatus::Done }, now);
        if let Some(step) = self.steps.get_mut(index) {
            match outcome {
                Ok(result) => step.result = result,
                Err(error) => step.error = Some(error),
            }
        }
        if failed && self.status.is_running() {
            self.skip_pending("An earlier step failed.", now);
            self.status = PlanStatus::Failed;
        }
        self.settle();
        Ok(())
    }

    /// A step that cannot be applied as things are now: it fails without being started, and the rest is left out.
    pub fn fail_before(&mut self, index: usize, why: &str, now: Timestamp) -> Result<()> {
        self.running()?;
        self.intact()?;
        self.in_turn(index)?;
        if !matches!(self.step(index)?.status, StepStatus::Pending | StepStatus::Waiting | StepStatus::Cleared) {
            return Err(refused("plan.busy"));
        }
        self.set_step(index, StepStatus::Failed, now);
        if let Some(step) = self.steps.get_mut(index) {
            step.error = Some(why.to_string());
        }
        self.skip_pending("An earlier step failed.", now);
        self.status = PlanStatus::Failed;
        Ok(())
    }

    /// A step the program was applying when it ended, and that cannot be shown to have happened: it is to be done again.
    /// A yes of its own was for one try, so a sensitive step asks again and says why.
    pub fn reset_interrupted(&mut self, index: usize, now: Timestamp) -> Result<()> {
        self.running()?;
        self.intact()?;
        let step = self.step(index)?;
        if step.status != StepStatus::Applying {
            return Err(refused("plan.busy"));
        }
        let asked = !step.sensitivity.is_empty();
        self.set_step(index, StepStatus::Pending, now);
        if let Some(step) = self.steps.get_mut(index) {
            step.decided_by = None;
            step.error = asked.then(|| INTERRUPTED.to_string());
        }
        Ok(())
    }

    /// Leave a pending step out, saying why.
    pub fn skip_step(&mut self, index: usize, why: &str, now: Timestamp) -> Result<()> {
        self.running()?;
        if !matches!(self.step(index)?.status, StepStatus::Pending | StepStatus::Cleared) {
            return Err(refused("plan.busy"));
        }
        self.set_step(index, StepStatus::Skipped, now);
        if let Some(step) = self.steps.get_mut(index) {
            step.error = Some(why.to_string());
        }
        self.settle();
        Ok(())
    }

    /// A step only the person can do: it is listed for them and nothing is applied.
    pub fn ask_person(&mut self, index: usize, now: Timestamp) -> Result<()> {
        self.running()?;
        self.intact()?;
        self.in_turn(index)?;
        let step = self.step(index)?;
        if step.status != StepStatus::Pending || !matches!(step.operation, Operation::NeedsYou { .. }) {
            return Err(refused("plan.busy"));
        }
        self.set_step(index, StepStatus::NeedsYou, now);
        self.settle();
        Ok(())
    }

    fn skip_pending(&mut self, why: &str, now: Timestamp) {
        for step in &mut self.steps {
            if matches!(step.status, StepStatus::Pending | StepStatus::Waiting | StepStatus::Cleared) {
                step.status = StepStatus::Skipped;
                step.error = Some(why.to_string());
                step.changed_at = Some(now);
            }
        }
        self.updated_at = now;
    }

    /// The person stops it: nothing else starts.
    pub fn stop(&mut self, by: &str, now: Timestamp) -> Result<()> {
        self.running()?;
        if by.trim().is_empty() {
            return Err(refused("plan.person_only"));
        }
        self.skip_pending("The plan was stopped.", now);
        self.status = PlanStatus::Stopped;
        Ok(())
    }

    /// A newer plan takes its place. What was not done is not done.
    pub fn replace(&mut self, newer: PlanId, now: Timestamp) -> Result<()> {
        if !self.status.is_open() {
            return Err(refused("plan.answered"));
        }
        self.skip_pending("A newer plan replaced this one.", now);
        self.status = PlanStatus::Replaced;
        self.replaced_by = Some(newer);
        Ok(())
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// Storage

/// Which plans to list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlanFilter {
    /// Only those of this conversation.
    pub conversation: Option<ConversationId>,
    /// Only those that still want something.
    pub open: bool,
    /// The most to return; 0 means a sensible default.
    pub limit: usize,
}

/// Where plans are kept.
#[async_trait]
pub trait PlanStore: Send + Sync {
    /// Keep a new plan.
    async fn insert_plan(&self, plan: &Plan) -> Result<()>;
    /// One plan.
    async fn plan(&self, tenant: &TenantId, id: PlanId) -> Result<Option<Plan>>;
    /// Plans, newest first.
    async fn plans(&self, tenant: &TenantId, filter: &PlanFilter) -> Result<Vec<Plan>>;
    /// Every plan that is running or has a step left being applied, newest first, however many.
    async fn unfinished(&self, tenant: &TenantId) -> Result<Vec<Plan>>;
    /// Write a change if nobody else wrote since it was read; the revision goes up.
    async fn save_plan(&self, plan: &mut Plan) -> Result<()>;
    /// Delete the plans of a conversation. Returns how many.
    async fn delete_plans(&self, tenant: &TenantId, conversation: &ConversationId) -> Result<u32>;
}
