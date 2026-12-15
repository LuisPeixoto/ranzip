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
            Operation::ReviseWork { work, .. } => (*work, "revise"),
            Operation::ReplanWork { work, .. } => (*work, "replan"),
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
            ("revise", _) if !work.stage.is_design() => Err(no(
                "that piece of work is past its requirements and screens: the build has started. Use replan_work for the change.",
            )),
            ("replan", _) if work.stage.is_design() => {
                Err(no("that piece of work has not started: ask for the change with revise_work."))
            }
            ("replan", _) if work.task_plan.is_none() => {
                Err(no("that piece of work has no plan of tasks. Propose a new piece of work for the change."))
            }
            ("replan", _) if work.replan.is_some() => {
                Err(no("a change to its plan already waits: the person approves or drops it first."))
            }
            ("revise", Stopped | Done) => Err(no(format!("that piece of work is {}.", work.status.as_str()))),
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
            Operation::DesignWork { brief, envelope, repository, new_repository, allowance, .. } => {
                // The person sets nothing up (ADR-0105): a ready-made agent of the build or of the design that they do not have is
                // installed when the plan is applied. One they have and archived is theirs to bring back, not Ranzip's.
                let architects = ranzip_core::architects_for(&brief.cleaned());
                let design = ranzip_core::design::design_agents(&architects);
                for agent in envelope.agents.iter().cloned().chain(design) {
                    let ready_made = ranzip_agents::starters::get(&agent).is_some();
                    if !(ready_made && !self.agents.contains_key(agent.as_str())) {
                        self.live_agent(agent.as_str())?;
                    }
                }
                ranzip_core::WorkKind::Software.fits(envelope).map_err(no)?;
                let folder = repository.as_deref().map(std::path::Path::new);
                if *new_repository {
                    if let Some(folder) = folder {
                        new_project_folder(folder).map_err(no)?;
                    }
                } else if let Some(folder) = folder
                    && !folder.is_dir()
                {
                    return Err(no(format!(
                        "{} is not a folder on this computer: for a new project, set new_repository",
                        folder.display()
                    )));
                }
                // The build's envelope is checked now, so what it lacks is said before the interview is confirmed, not at Start. A new
                // project has no folder yet to check.
                let checked = if *new_repository { None } else { folder };
                if let Some(refusal) = platform.work.preflight(envelope, checked).await.refusal() {
                    return Err(no(refusal));
                }
                *allowance = platform
                    .work
                    .allowance()
                    .is_none()
                    .then(|| Box::new(ranzip_core::Allowance::proposed_for(envelope)));
                Ok(Known::default())
            }
            Operation::StartWork { envelope, repository, allowance, kind, skip_design, .. } => {
                for agent in &envelope.agents {
                    self.live_agent(agent.as_str())?;
                }
                kind.fits(envelope).map_err(no)?;
                if let Some(folder) = repository
                    && !std::path::Path::new(folder).is_dir()
                {
                    return Err(no(format!("{folder} is not a folder on this computer")));
                }
                // A new system starts with its requirements and screens (ADR-0105): software work on a folder that has nothing
                // committed yet goes through design_work, unless the person said it is a change to something that exists.
                if *kind == ranzip_core::WorkKind::Software
                    && !*skip_design
                    && let Some(folder) = repository
                    && !has_commits(std::path::Path::new(folder))
                {
                    return Err(no(format!(
                        "{folder} has nothing committed yet, so this is a new system: interview the person and propose design_work, \
or set skip_design if they said it is a small change"
                    )));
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
            Operation::ContinueWork { .. } | Operation::StopWork { .. } | Operation::ReplanWork { .. } => {
                self.known_work(platform, operation).await
            }
            Operation::ReviseWork { envelope, .. } => {
                if let Some(envelope) = envelope {
                    for agent in &envelope.agents {
                        self.live_agent(agent.as_str())?;
                    }
                    platform.work.hold_to_allowance(envelope, None).map_err(|e| no(e.to_string()))?;
                }
                self.known_work(platform, operation).await
            }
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

/// The folder of a new project: a full path whose parent exists, and that does not exist yet or is an empty folder.
fn new_project_folder(folder: &std::path::Path) -> std::result::Result<(), String> {
    if !folder.is_absolute() || ranzip_core::design::climbs(folder) {
        return Err("the folder of a new project is a full path, without “..”".into());
    }
    if !folder.parent().is_some_and(std::path::Path::is_dir) {
        return Err(format!("{} cannot be made: the folder it goes in does not exist", folder.display()));
    }
    match std::fs::symlink_metadata(folder) {
        Err(_) => Ok(()),
        Ok(meta) if meta.is_dir() && std::fs::read_dir(folder).is_ok_and(|mut d| d.next().is_none()) => Ok(()),
        Ok(_) => Err(format!(
            "{} already has files: a new project goes in a folder that is empty or does not exist yet",
            folder.display()
        )),
    }
}

/// Whether the folder is a git repository with at least one commit. Read from the files, without running git: `HEAD` names a branch
/// whose ref exists, loose or packed, or a commit.
fn has_commits(folder: &std::path::Path) -> bool {
    // Only a folder known to have nothing is sent to the stages: one that cannot be read here (a worktree, a reftable) is not refused.
    commits_known(folder).unwrap_or(true)
}

/// Whether the folder's current branch points at a commit, read from its files without running git: `Some(false)` when it is not a
/// repository or its branch was never committed to, `None` when the layout is one this does not read.
fn commits_known(folder: &std::path::Path) -> Option<bool> {
    let dot = folder.join(".git");
    let meta = std::fs::symlink_metadata(&dot).ok();
    let git = match meta {
        None => return Some(false),
        Some(m) if m.is_dir() => dot,
        // A worktree or a submodule: `.git` is a file that names the real folder.
        Some(m) if m.is_file() => {
            let text = std::fs::read_to_string(&dot).ok()?;
            let target = text.trim().strip_prefix("gitdir:")?.trim();
            folder.join(target)
        }
        Some(_) => return None,
    };
    let head = std::fs::read_to_string(git.join("HEAD")).ok()?;
    let head = head.trim();
    let Some(branch) = head.strip_prefix("ref: ") else {
        return Some(head.len() >= 40 && head.chars().all(|c| c.is_ascii_hexdigit()));
    };
    // A reftable keeps its refs in a binary table; HEAD then names `refs/heads/.invalid`.
    if git.join("reftable").is_dir() || branch.contains("..") {
        return None;
    }
    if git.join(branch).is_file() {
        return Some(true);
    }
    let packed = std::fs::read_to_string(git.join("packed-refs")).unwrap_or_default();
    if packed.lines().any(|line| line.split_whitespace().nth(1) == Some(branch)) {
        return Some(true);
    }
    // A worktree keeps its branches in the common folder.
    let common = std::fs::read_to_string(git.join("commondir")).ok().map(|c| git.join(c.trim()));
    match common {
        Some(common) => Some(
            common.join(branch).is_file()
                || std::fs::read_to_string(common.join("packed-refs"))
                    .is_ok_and(|p| p.lines().any(|line| line.split_whitespace().nth(1) == Some(branch))),
        ),
        None => Some(false),
    }
}

#[cfg(test)]
mod design_tests {
    use super::*;

    fn git(dir: &std::path::Path, args: &[&str]) {
        let out = std::process::Command::new("git").args(args).current_dir(dir).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    }

    #[test]
    fn a_folder_counts_as_having_commits_only_when_its_branch_points_somewhere() {
        let dir = tempfile::tempdir().unwrap();
        let repo = dir.path().join("r");
        std::fs::create_dir(&repo).unwrap();
        assert!(!has_commits(&repo), "not a repository");
        git(&repo, &["init", "--quiet", "--initial-branch=main"]);
        assert!(!has_commits(&repo), "nothing committed");
        std::fs::write(repo.join("a.txt"), "a").unwrap();
        git(&repo, &["add", "."]);
        git(
            &repo,
            &[
                "-c",
                "user.name=A",
                "-c",
                "user.email=a@example.com",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "-qm",
                "a",
            ],
        );
        assert!(has_commits(&repo));
        git(&repo, &["pack-refs", "--all"]);
        assert!(has_commits(&repo), "a packed ref counts too");
        // A worktree of a repository with commits has them too.
        let tree = dir.path().join("tree");
        git(&repo, &["worktree", "add", "-q", tree.to_str().unwrap(), "-b", "side"]);
        assert!(has_commits(&tree), "a worktree");
        // A layout this cannot read is not taken for an empty repository.
        let odd = dir.path().join("odd");
        std::fs::create_dir_all(odd.join(".git/reftable")).unwrap();
        std::fs::write(odd.join(".git/HEAD"), "ref: refs/heads/.invalid\n").unwrap();
        assert!(has_commits(&odd), "a reftable is not refused");
    }

    #[test]
    fn a_new_project_folder_is_refused_where_it_would_touch_files() {
        let dir = tempfile::tempdir().unwrap();
        let base = dir.path();
        assert!(new_project_folder(&base.join("fresh")).is_ok());
        std::fs::create_dir(base.join("empty")).unwrap();
        assert!(new_project_folder(&base.join("empty")).is_ok());
        std::fs::create_dir(base.join("full")).unwrap();
        std::fs::write(base.join("full/x"), "x").unwrap();
        assert!(new_project_folder(&base.join("full")).is_err());
        assert!(new_project_folder(&base.join("no/such/parent")).is_err());
        assert!(new_project_folder(std::path::Path::new("relative")).is_err());
        assert!(new_project_folder(&base.join("a/../fresh")).is_err());
    }
}
