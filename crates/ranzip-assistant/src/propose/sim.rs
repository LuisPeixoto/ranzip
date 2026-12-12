//! What exists, as the steps of a draft checked so far would leave it.

use std::collections::{BTreeMap, BTreeSet};

use ranzip_core::plan::{Known, Operation};
use ranzip_core::{AgentSpec, Date, OrgSettings, ProjectKey, TaskState, Team, ToolRegistry, Who, Worker, WorkflowSpec};

use super::{Checked, ProposeError, SENTENCE, no, unreadable};
use crate::tools::{Platform, clean};

pub(super) struct SimAgent {
    pub(super) name: String,
    pub(super) archived: bool,
    /// Read when a step needs it.
    pub(super) spec: Option<AgentSpec>,
}

pub(super) struct SimFlow {
    pub(super) name: String,
    pub(super) draft: WorkflowSpec,
    /// The published definition, which is what runs.
    pub(super) live: Option<WorkflowSpec>,
    pub(super) enabled: bool,
}

pub(super) struct SimProject {
    pub(super) name: String,
    pub(super) archived: bool,
    pub(super) manager: Option<String>,
    pub(super) start: Option<Date>,
    /// Whether its tasks were read.
    pub(super) read: bool,
}

#[derive(Clone)]
pub(super) struct SimTask {
    pub(super) project: ProjectKey,
    pub(super) state: TaskState,
    pub(super) assignee: Option<Who>,
    pub(super) start: Option<Date>,
    /// It was asked to run and has not started.
    pub(super) waiting: bool,
    /// Its run is going.
    pub(super) going: bool,
    pub(super) depends_on: Vec<String>,
}

/// What exists, as the steps checked so far would leave it.
pub(super) struct Sim {
    pub(super) agents: BTreeMap<String, SimAgent>,
    pub(super) teams: BTreeMap<String, Team>,
    pub(super) flows: BTreeMap<String, SimFlow>,
    pub(super) projects: BTreeMap<String, SimProject>,
    /// By key, or `step N` for a task a step makes.
    pub(super) tasks: BTreeMap<String, SimTask>,
    pub(super) settings: OrgSettings,
    pub(super) workers: BTreeMap<String, Worker>,
    pub(super) servers: BTreeSet<String>,
    pub(super) tools: Vec<String>,
    pub(super) warnings: Vec<String>,
}

/// A name without what makes two names look different when they are not.
pub(super) fn plain_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    name.trim_end_matches('s').to_string()
}

/// Up to three of `existing`, as (slug, name), that read like the new one.
pub(super) fn close_to<'a>(
    slug: &str,
    name: &str,
    existing: impl Iterator<Item = (&'a str, &'a str)>,
) -> Option<String> {
    let (slug, name) = (plain_name(slug), plain_name(name));
    let close: Vec<&str> = existing
        .filter(|(s, n)| plain_name(s) == slug || (!name.is_empty() && plain_name(n) == name))
        .map(|(s, _)| s)
        .take(3)
        .collect();
    (!close.is_empty()).then(|| close.join(", "))
}

pub(super) fn close_warning(what: &str, close: &str) -> String {
    format!("the name is close to the {what} {close}. Reuse it if it does the same job.")
}

pub(super) fn step_id(step: usize) -> String {
    format!("step {step}")
}

impl SimTask {
    /// An agent or a team has it.
    pub(super) fn runs(&self) -> bool {
        self.assignee.as_ref().is_some_and(Who::runs)
    }
}

impl Sim {
    pub(super) async fn read(platform: &Platform) -> std::result::Result<Sim, ProposeError> {
        let agents = platform
            .hub
            .agent_cards(true)
            .await
            .map_err(unreadable)?
            .into_iter()
            .map(|card| (card.slug, SimAgent { name: card.name, archived: card.archived, spec: None }))
            .collect();
        let teams = platform
            .hub
            .teams()
            .await
            .map_err(unreadable)?
            .into_iter()
            .map(|card| (card.team.slug.to_string(), card.team))
            .collect();
        let store = platform.workflows.store();
        let mut flows = BTreeMap::new();
        for flow in store.workflows(&platform.tenant).await.map_err(unreadable)? {
            let live = match flow.live_version {
                Some(version) => store.version(&platform.tenant, flow.id, version).await.map_err(unreadable)?,
                None => None,
            };
            let sim = SimFlow {
                name: flow.draft.name.clone(),
                live: live.map(|version| version.spec),
                enabled: flow.enabled,
                draft: flow.draft,
            };
            flows.insert(flow.slug.to_string(), sim);
        }
        let mut projects = BTreeMap::new();
        // The listing is one or the other; a key is taken by an archived project too.
        for archived in [false, true] {
            for card in platform.projects.stored_projects(archived).await.map_err(unreadable)? {
                let manager = card.project.manager.map(|m| m.to_string());
                let start = card.project.start;
                let sim = SimProject { name: card.project.name, archived, manager, start, read: false };
                projects.insert(card.project.key.to_string(), sim);
            }
        }
        let settings = platform.workforce.settings().await.map_err(unreadable)?;
        let workers = platform
            .workforce
            .workers()
            .await
            .map_err(unreadable)?
            .into_iter()
            .map(|worker| (worker.agent.to_string(), worker))
            .collect();
        let servers = platform.hub.servers().await.map_err(unreadable)?.into_iter().map(|s| s.name).collect();
        let tools = platform.hub.registry.list().into_iter().map(|spec| spec.id).collect();
        Ok(Sim {
            agents,
            teams,
            flows,
            projects,
            tasks: BTreeMap::new(),
            settings,
            workers,
            servers,
            tools,
            warnings: Vec::new(),
        })
    }

    /// A step on a piece of work that exists: it must be there, and not already in a state the step cannot change.
    pub(super) async fn known_work(&mut self, platform: &Platform, operation: &Operation) -> Checked<Known> {
        let (id, wants) = match operation {
            Operation::ContinueWork { work } => (*work, "continue"),
            Operation::ExtendWork { work, .. } => (*work, "extend"),
            Operation::StopWork { work } => (*work, "stop"),
            _ => return Ok(Known::default()),
        };
        let work = platform
            .work
            .get(id)
            .await
            .map_err(|_| no(format!("there is no piece of work {id}. works.list shows them.")))?;
        use ranzip_core::WorkStatus::*;
        match (wants, work.status) {
            ("continue", Running) => Err(no("that piece of work is running already.")),
            ("continue", WaitingYou) if !work.open_decisions().is_empty() => {
                Err(no("that piece of work waits for your answer to a question, which only you can give."))
            }
            ("stop", Stopped | Done) => Err(no(format!("that piece of work is {} already.", work.status.as_str()))),
            _ => Ok(Known::default()),
        }
    }

    pub(super) fn warn(&mut self, step: usize, sentence: impl AsRef<str>) {
        self.warnings.push(clean(&format!("Step {step}: {}", sentence.as_ref()), SENTENCE));
    }

    /// Check one step, fill in what it leaves to Ranzip, apply it to the simulation, and say what is true before it.
    pub(super) async fn check(
        &mut self,
        platform: &Platform,
        model: &str,
        index: usize,
        operation: &mut Operation,
    ) -> Checked<Known> {
        match operation {
            Operation::CreateAgent { .. }
            | Operation::AgentFromTemplate { .. }
            | Operation::UpdateAgent { .. }
            | Operation::ArchiveAgent { .. }
            | Operation::DeleteAgent { .. } => self.agent_step(platform, model, index, operation).await,
            Operation::CreateTeam { .. } | Operation::UpdateTeam { .. } | Operation::DeleteTeam { .. } => {
                self.team_step(platform, index, operation)
            }
            Operation::CreateWorkflow { .. }
            | Operation::WorkflowFromTemplate { .. }
            | Operation::UpdateWorkflow { .. }
            | Operation::PublishWorkflow { .. }
            | Operation::EnableWorkflow { .. }
            | Operation::DeleteWorkflow { .. }
            | Operation::RunWorkflow { .. } => self.workflow_step(platform, index, operation).await,
            Operation::CreateProject { .. } | Operation::UpdateProject { .. } => self.project_step(index, operation),
            Operation::CreateTask { .. }
            | Operation::UpdateTask { .. }
            | Operation::MoveTask { .. }
            | Operation::CommentTask { .. }
            | Operation::DeleteTask { .. } => self.task_step(platform, index, operation).await,
            Operation::HireWorker { .. } | Operation::EditWorker { .. } | Operation::SetAllocationPolicy { .. } => {
                self.worker_step(platform, operation)
            }
            Operation::AddServer { catalogue, name } => {
                self.add_server(index, catalogue, name)?;
                Ok(Known::default())
            }
            Operation::RunAgent { agent, .. } => {
                self.live_agent(agent.as_str())?;
                Ok(Known::default())
            }
            Operation::RunTeam { team, .. } => {
                let team = self.team(team.as_str())?;
                self.check_team(team)?;
                Ok(Known::default())
            }
            Operation::StartWork { envelope, repository, allowance, .. } => {
                for agent in &envelope.agents {
                    self.live_agent(agent.as_str())?;
                }
                if let Some(folder) = repository
                    && !std::path::Path::new(folder).is_dir()
                {
                    return Err(no(format!("{folder} is not a folder on this computer")));
                }
                // The ceiling, the keys, the programs, the remotes and the tools it will need are checked here, all at once, before anyone
                // is asked to approve it, so nothing that is missing comes up in the middle of the task (ADR-0103).
                let folder = repository.as_deref().map(std::path::Path::new);
                if let Some(refusal) = platform.work.preflight(envelope, folder).await.refusal() {
                    return Err(no(refusal));
                }
                // With no ceiling saved, the plan carries the one it proposes: the approval of the plan saves it. Never the model's words.
                *allowance = platform
                    .work
                    .allowance()
                    .is_none()
                    .then(|| Box::new(ranzip_core::Allowance::proposed_for(envelope)));
                Ok(Known::default())
            }
            Operation::ExtendWork { envelope, work, .. } => {
                for agent in &envelope.agents {
                    self.live_agent(agent.as_str())?;
                }
                let (wider, id) = (envelope.clone(), *work);
                let known = self.known_work(platform, operation).await?;
                if let Ok(current) = platform.work.get(id).await {
                    platform.work.hold_to_allowance(&wider, Some(&current.envelope)).map_err(|e| no(e.to_string()))?;
                }
                Ok(known)
            }
            Operation::ContinueWork { .. } | Operation::StopWork { .. } => self.known_work(platform, operation).await,
            Operation::Remember { agent, .. } => {
                if let Some(agent) = agent {
                    self.live_agent(agent.as_str())?;
                }
                Ok(Known::default())
            }
            Operation::NeedsYou { .. } => Ok(Known::default()),
        }
    }
}
