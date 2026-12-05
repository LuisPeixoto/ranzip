//! What a person does with agents: find one, import and export its Markdown file, compare versions, and build the execution for
//! a request. The rules live in `zorix-agents` and the store; this module only puts them together.

use std::collections::HashMap;

use std::path::Path;
use zorix_agents::diff::{DiffLine, diff};
use zorix_agents::{AgentAsk, ModelResolver, format, prepare, starters};

use serde::Serialize;
use zorix_core::Learning;
use zorix_core::{
    Agent, AgentId, AgentPermissions, AgentSlug, AgentSpec, AgentStore, AgentVersion, ApprovalDecision, ApprovalId,
    Avatar, Clock, EraseReport, EvalCase, EvalRunId, Execution, ExecutionEngine, ExecutionId, MemoryStore,
    NewExecution, OrgStore, PermissionLevel, Picture, Scope, SkillApproval, SkillPackage, SkillRecord, StepKind,
    SystemClock, TemplateWords, WorkflowSpec, WorkflowStore, is_picture_hash,
};
use zorix_sandbox::container::{PYTHON_IMAGE, container_runtime, ensure_image};
use zorix_store::SqliteRetention;

use crate::{Hub, HubError};

/// A skill's packages and where they stand.
#[derive(Clone, Debug, PartialEq)]
pub struct SkillPackagesState {
    /// The newest version of the skill, with its packages.
    pub record: SkillRecord,
    /// A person's agreement to this version, when given.
    pub approval: Option<SkillApproval>,
    /// Whether every package file is here and unchanged.
    pub present: bool,
}

/// What answering an approval did.
#[derive(Debug)]
pub struct Answered {
    /// The run, as the answer left it.
    pub execution: Execution,
    /// The agent's version that now holds the choice, when the person asked not to be asked again.
    pub saved: Option<Imported>,
    /// Why the choice could not be saved to the agent. The run was freed all the same.
    pub not_saved: Option<HubError>,
}

/// What deleting an agent would take with it, and where it is used.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AgentUses {
    /// Teams it leads or is a member of, by name.
    pub teams: Vec<String>,
    /// Workflows whose draft or published steps name it.
    pub workflows: Vec<String>,
    /// Other agents that may ask it.
    pub delegators: Vec<String>,
    /// It works in the organisation.
    pub worker: bool,
    /// Workers that answer to it: they move to somebody else before it can go.
    pub reports: Vec<String>,
    /// The department it leads: another lead is chosen before it can go.
    pub leads: Option<String>,
    /// Its conversations.
    pub conversations: u32,
    /// Runs of those conversations that are still going.
    pub running: u32,
    /// What it remembers for itself.
    pub memories: u32,
}

/// Where an agent can be used, besides the agents themselves.
#[derive(Clone, Copy)]
pub struct AgentPlaces<'a> {
    /// The workflows.
    pub workflows: &'a dyn WorkflowStore,
    /// The organisation.
    pub org: &'a dyn OrgStore,
    /// What is remembered.
    pub memory: &'a dyn MemoryStore,
    /// The runs.
    pub retention: &'a SqliteRetention,
}

/// What goes with an agent besides its versions and evaluations.
#[derive(Clone, Copy, Debug, Default)]
pub struct DeleteAgent {
    /// Its conversations, runs still going included.
    pub conversations: bool,
    /// What it remembers for itself.
    pub memory: bool,
}

/// What deleting an agent removed besides the agent.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AgentDeleted {
    /// What happened to its conversations, when they were asked for.
    pub runs: EraseReport,
    /// Memories removed.
    pub forgotten: u64,
}

fn names_agent(spec: &WorkflowSpec, slug: &AgentSlug) -> bool {
    spec.steps.iter().any(|s| match &s.kind {
        StepKind::Agent { agent, .. } | StepKind::Loop { agent, .. } => agent == slug,
        StepKind::Event { agent, .. } => agent.as_ref().is_some_and(|a| a.as_str() == slug.as_str()),
        _ => false,
    })
}

/// What importing a file did.
#[derive(Clone, Debug)]
pub struct Imported {
    /// The agent.
    pub agent: Agent,
    /// Its newest version after the import.
    pub version: AgentVersion,
    /// The agent did not exist before.
    pub created: bool,
    /// A new version was written (false when the file matched the newest version exactly).
    pub changed: bool,
}

/// A starter agent that ships with ZORIX, as the lists show it.
#[derive(Clone, Debug)]
pub struct TemplateInfo {
    /// What to type after `--template`.
    pub id: String,
    /// The kind of work it does.
    pub category: starters::Category,
    /// The agent's name.
    pub name: String,
    /// What it does.
    pub description: String,
    /// Its avatar's emoji.
    pub emoji: String,
    /// Its avatar's colour name.
    pub color: String,
    /// The skills it comes with.
    pub skills: Vec<String>,
    /// How many evaluation cases it comes with.
    pub cases: usize,
    /// An agent with this id already exists here.
    pub installed: bool,
}

/// What installing a starter did.
#[derive(Clone, Debug)]
pub struct TemplateInstalled {
    /// The agent that was created (or got a new version).
    pub imported: Imported,
    /// The skills that were put in the library.
    pub skills: Vec<SkillRecord>,
    /// The evaluation cases that were added or refreshed.
    pub cases: usize,
}

/// A ready-made agent, by its id.
fn starter(id: &str) -> Result<&'static starters::Starter, HubError> {
    starters::get(id).ok_or_else(|| {
        let known: Vec<&str> = starters::all().iter().map(|s| s.id).collect();
        HubError::new(format!("There is no template called {id}. The templates are: {}.", known.join(", ")))
    })
}

impl Hub {
    /// The starter agents, with whether each is already here.
    pub async fn templates(&self) -> Result<Vec<TemplateInfo>, HubError> {
        let mut out = Vec::new();
        for starter in starters::all() {
            let parsed = format::parse(starter.agent).map_err(HubError::new)?;
            let slug = parsed.spec.slug.clone();
            let installed = self.agents.agent_by_slug(&self.tenant, &slug).await?.is_some();
            out.push(TemplateInfo {
                id: starter.id.to_string(),
                category: starter.category,
                name: parsed.spec.name.clone(),
                description: parsed.spec.description.clone(),
                emoji: parsed.spec.avatar.emoji.clone(),
                color: parsed.spec.avatar.color.clone(),
                skills: starter.skills.iter().map(|s| s.name.to_string()).collect(),
                cases: starter.cases.len(),
                installed,
            });
        }
        Ok(out)
    }

    /// Install a starter: its skills go in the library, the agent is created (or gets a new version when one with its slug
    /// exists and differs), and its evaluation cases are added. `rename` installs it under another slug.
    pub async fn add_template(&self, id: &str, rename: Option<&str>) -> Result<TemplateInstalled, HubError> {
        self.add_template_as(id, rename, &TemplateWords::default()).await
    }

    /// [`add_template`](Self::add_template), calling the agent what the person's language calls it.
    pub async fn add_template_as(
        &self,
        id: &str,
        rename: Option<&str>,
        words: &TemplateWords,
    ) -> Result<TemplateInstalled, HubError> {
        self.install_template(id, rename, words, None).await
    }

    /// [`add_template`](Self::add_template) for a new agent only: a name that is taken is refused, and nothing that is
    /// here gets a new version. `note` says why the agent was made.
    pub async fn add_template_new(
        &self,
        id: &str,
        rename: Option<&str>,
        note: &str,
    ) -> Result<TemplateInstalled, HubError> {
        self.install_template(id, rename, &TemplateWords::default(), Some(note)).await
    }

    /// Put a template's evaluation cases on an agent made from it, adding or refreshing each. Returns how many.
    pub async fn add_template_cases(&self, id: &str, slug: &str) -> Result<usize, HubError> {
        let (agent, _) = self.agent(slug).await?;
        self.put_template_cases(starter(id)?, agent.id).await
    }

    async fn put_template_cases(&self, starter: &starters::Starter, agent: AgentId) -> Result<usize, HubError> {
        let mut cases = 0;
        for text in starter.cases {
            let case: EvalCase = serde_json::from_str(text).map_err(|e| HubError::new(e.to_string()))?;
            case.validate().map_err(|e| HubError::new(e.to_string()))?;
            self.agents.put_eval_case(&self.tenant, agent, case, SystemClock.now()).await?;
            cases += 1;
        }
        Ok(cases)
    }

    /// Install a starter. With `new`, only as an agent that is not here, noted as given.
    async fn install_template(
        &self,
        id: &str,
        rename: Option<&str>,
        words: &TemplateWords,
        new: Option<&str>,
    ) -> Result<TemplateInstalled, HubError> {
        let starter = starter(id)?;
        let now = SystemClock.now();
        // A taken name is refused before anything of the template is kept.
        if new.is_some() {
            let slug = match rename {
                Some(name) => AgentSlug::new(name).map_err(HubError::new)?,
                None => format::parse(starter.agent).map_err(HubError::new)?.spec.slug,
            };
            if self.agents.agent_by_slug(&self.tenant, &slug).await?.is_some() {
                return Err(HubError::coded("agent.name_taken", [("slug", slug.to_string())]));
            }
        }
        let mut skills = Vec::new();
        for skill in starter.skills {
            let library = self.skills.clone();
            let (name, files) = (skill.name, skill.owned_files());
            let record = tokio::task::spawn_blocking(move || {
                library.import_files(files, Some(name), Some("built-in template".to_string()), now)
            })
            .await
            .map_err(|e| HubError::new(e.to_string()))?
            .map_err(|e| HubError::new(e.to_string()))?;
            self.agents.record_skill(&self.tenant, record.clone()).await?;
            skills.push(record);
        }
        // A template says nothing about learning: a new agent learns on its own, and one that is here keeps what it was told.
        let parsed = format::parse(starter.agent).map_err(HubError::new)?;
        let slug = match rename {
            Some(name) => AgentSlug::new(name).map_err(HubError::new)?,
            None => parsed.spec.slug.clone(),
        };
        let learning = match self.agents.agent_by_slug(&self.tenant, &slug).await? {
            Some(_) if new.is_some() => {
                return Err(HubError::coded("agent.name_taken", [("slug", slug.to_string())]));
            }
            Some(here) => self.agent(here.slug.as_str()).await?.1.spec.learning,
            None => parsed.spec.agent_memory.then(Learning::automatic),
        };
        let note = Some(new.map_or_else(|| format!("From the {id} template."), str::to_string));
        let imported = self
            .import_agent_with(starter.agent, rename, note, false, new.is_some(), |spec| {
                spec.learning = learning;
                words.apply(&mut spec.name, &mut spec.description);
            })
            .await?;
        let cases = self.put_template_cases(starter, imported.agent.id).await?;
        Ok(TemplateInstalled { imported, skills, cases })
    }

    /// A short description of each agent, by slug.
    pub async fn agent_cards(&self, include_archived: bool) -> Result<Vec<zorix_agents::AgentCard>, HubError> {
        Ok(zorix_agents::cards(&*self.agents, &self.tenant, include_archived).await?)
    }

    /// One agent by name, with its newest version.
    pub async fn agent(&self, slug: &str) -> Result<(Agent, AgentVersion), HubError> {
        let slug = AgentSlug::new(slug).map_err(HubError::new)?;
        let agent =
            self.agents.agent_by_slug(&self.tenant, &slug).await?.ok_or_else(|| {
                HubError::new(format!("There is no agent called {slug}. `zorix agent list` shows them."))
            })?;
        let version = self
            .agents
            .version(&self.tenant, agent.id, agent.current_version)
            .await?
            .ok_or_else(|| HubError::new(format!("The newest version of {slug} is missing.")))?;
        Ok((agent, version))
    }

    /// One version of an agent (`None` means the newest).
    pub async fn agent_version(&self, slug: &str, version: Option<u32>) -> Result<(Agent, AgentVersion), HubError> {
        let (agent, newest) = self.agent(slug).await?;
        match version {
            None => Ok((agent, newest)),
            Some(n) => {
                let found = self
                    .agents
                    .version(&self.tenant, agent.id, n)
                    .await?
                    .ok_or_else(|| HubError::new(format!("{} has no version {n}.", agent.slug)))?;
                Ok((agent, found))
            }
        }
    }

    /// Read an agent file. Skills it names without a hash take the library's current version. A new slug makes a new agent;
    /// an existing one gets a new version (or nothing, when the file matches its newest version). `rename` imports it under
    /// another slug instead.
    pub async fn import_agent(
        &self,
        file: &str,
        rename: Option<&str>,
        note: Option<String>,
        accept_wider: bool,
    ) -> Result<Imported, HubError> {
        self.import_agent_with(file, rename, note, accept_wider, false, |_| {}).await
    }

    /// [`Hub::import_agent`], with a last say about the definition before it is compared and saved.
    async fn import_agent_with(
        &self,
        file: &str,
        rename: Option<&str>,
        note: Option<String>,
        accept_wider: bool,
        only_new: bool,
        adjust: impl FnOnce(&mut AgentSpec) + Send,
    ) -> Result<Imported, HubError> {
        let mut parsed = format::parse(file).map_err(HubError::new)?;
        let picture = parsed.picture.take();
        let mut current: HashMap<String, String> = HashMap::new();
        for skill in parsed.skills.iter().filter(|s| s.hash.is_none()) {
            if let Some(record) = self.agents.skill(&self.tenant, &skill.name).await? {
                current.insert(skill.name.clone(), record.hash);
            }
        }
        let mut spec = parsed.into_spec(|name| current.get(name).cloned()).map_err(HubError::new)?;
        // A pinned skill whose files are not here would fail at the first run: say so now.
        for pin in &spec.skills {
            if !self.skills.has(&pin.hash) {
                return Err(HubError::new(format!(
                    "The skill {} ({}) is not in the library. Import its folder first (`zorix skill import`), or give the folder with `zorix agent import FILE --skills DIR`.",
                    pin.name,
                    &pin.hash[..pin.hash.len().min(8)]
                )));
            }
        }
        if let Some(rename) = rename {
            spec.slug = AgentSlug::new(rename).map_err(HubError::new)?;
        }
        adjust(&mut spec);
        // A file may come from anywhere. It does not silently give an agent that is already here more than it has.
        if !accept_wider && let Some(agent) = self.agents.agent_by_slug(&self.tenant, &spec.slug).await? {
            let current = self.agents.version(&self.tenant, agent.id, agent.current_version).await?;
            if let Some(current) = current {
                let wider = zorix_agents::diff::widened(&current.spec, &spec);
                if !wider.is_empty() {
                    return Err(HubError::coded(
                        "agent.widens_access",
                        [("slug", spec.slug.to_string()), ("items", wider.join(", "))],
                    ));
                }
            }
        }
        if let Some(picture) = picture {
            self.agents.put_picture(&self.tenant, picture, SystemClock.now()).await?;
        }
        if only_new { self.create_agent(spec, note).await } else { self.save_spec(spec, note).await }
    }

    /// Create the agent of a spec, or add a version to the one with its slug.
    pub async fn save_spec(&self, spec: AgentSpec, note: Option<String>) -> Result<Imported, HubError> {
        self.require_picture(&spec.avatar).await?;
        let now = SystemClock.now();
        match self.agents.agent_by_slug(&self.tenant, &spec.slug).await? {
            None => {
                let (agent, version) = self.agents.create_agent(&self.tenant, spec, note, now).await?;
                Ok(Imported { agent, version, created: true, changed: true })
            }
            Some(agent) => {
                let (version, changed) = self.agents.save_version(&self.tenant, agent.id, spec, note, now).await?;
                let agent = self.agents.agent(&self.tenant, agent.id).await?.unwrap_or(agent);
                Ok(Imported { agent, version, created: false, changed })
            }
        }
    }

    /// A new agent as it starts: nothing written, nothing given, reading freely (ADR-0083) and learning (ADR-0085).
    pub fn blank_agent(&self) -> Result<AgentSpec, HubError> {
        let slug = AgentSlug::new("new-agent").map_err(HubError::new)?;
        let mut spec = AgentSpec::new(slug, "", "default");
        spec.permissions = Some(AgentPermissions::new(PermissionLevel::ReadFreely));
        spec.learning = Some(Learning::automatic());
        Ok(spec)
    }

    /// Make a new agent. A name that is taken, by an archived agent too, is refused: saving over it would change another agent
    /// without a word.
    pub async fn create_agent(&self, spec: AgentSpec, note: Option<String>) -> Result<Imported, HubError> {
        spec.validate().map_err(|e| HubError::new(e.to_string()))?;
        self.require_picture(&spec.avatar).await?;
        if self.agents.agent_by_slug(&self.tenant, &spec.slug).await?.is_some() {
            return Err(HubError::coded("agent.name_taken", [("slug", spec.slug.to_string())]));
        }
        let (agent, version) = self.agents.create_agent(&self.tenant, spec, note, SystemClock.now()).await?;
        Ok(Imported { agent, version, created: true, changed: true })
    }

    /// A copy of an agent's newest version under another short name, with its evaluation cases. Conversations and memory stay
    /// with the original.
    pub async fn duplicate_agent(&self, slug: &str, new_slug: &str, name: Option<&str>) -> Result<Imported, HubError> {
        let (agent, version) = self.agent(slug).await?;
        let mut spec = version.spec.clone();
        spec.slug = AgentSlug::new(new_slug).map_err(HubError::new)?;
        spec.name = match name.map(str::trim).filter(|n| !n.is_empty()) {
            Some(name) => name.to_string(),
            None => spec.name.chars().take(73).collect::<String>() + " (copy)",
        };
        let cases = self.agents.eval_cases(&self.tenant, agent.id).await?;
        let copy = self.create_agent(spec, Some(format!("A copy of {slug} v{}.", version.version))).await?;
        for stored in cases {
            self.agents.put_eval_case(&self.tenant, copy.agent.id, stored.case, SystemClock.now()).await?;
        }
        Ok(copy)
    }

    /// Check and keep a picture somebody chose; the answer is its name, to put in an avatar.
    pub async fn put_picture(&self, bytes: Vec<u8>) -> Result<String, HubError> {
        let picture = Picture::read(bytes)?;
        Ok(self.agents.put_picture(&self.tenant, picture, SystemClock.now()).await?)
    }

    /// A picture by its hash, when it is here.
    pub async fn picture(&self, hash: &str) -> Result<Option<Picture>, HubError> {
        if !is_picture_hash(hash) {
            return Ok(None);
        }
        Ok(self.agents.picture(&self.tenant, hash).await?)
    }

    /// An avatar that shows a picture shows one that is here.
    pub(crate) async fn require_picture(&self, avatar: &Avatar) -> Result<(), HubError> {
        match &avatar.image {
            Some(hash) if self.picture(hash).await?.is_none() => Err(HubError::coded("agent.picture_missing", [])),
            _ => Ok(()),
        }
    }

    /// Hide an agent from lists and pickers, or show it again. Its history and memory stay.
    pub async fn archive_agent(&self, slug: &str, archived: bool) -> Result<Agent, HubError> {
        let (agent, _) = self.agent(slug).await?;
        self.agents.set_archived(&self.tenant, agent.id, archived).await?;
        Ok(Agent { archived, ..agent })
    }

    /// Answer an approval. With `remember`, the run stops asking about that tool and the agent gets a new version that always
    /// allows it (ADR-0083). The engine decides whether that may be asked; nothing is saved unless it accepts the answer.
    pub async fn answer_approval(
        &self,
        engine: &dyn ExecutionEngine,
        id: ExecutionId,
        approval: ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<Answered, zorix_core::Error> {
        let asked = if decision.remember {
            engine.detail(&self.tenant, id).await?.approvals.into_iter().find(|a| a.id == approval)
        } else {
            None
        };
        let execution = engine.decide(&self.tenant, id, approval, decision).await?;
        let (mut saved, mut not_saved) = (None, None);
        if let (Some(asked), Some(binding)) = (asked, execution.agent.as_ref()) {
            match self.allow_from_now(binding.agent, &asked.tool, id).await {
                Ok(version) => saved = Some(version),
                Err(error) => not_saved = Some(error),
            }
        }
        Ok(Answered { execution, saved, not_saved })
    }

    /// A new version of the agent that runs this tool without asking, on top of whatever its newest version says.
    async fn allow_from_now(&self, id: AgentId, tool: &str, run: ExecutionId) -> Result<Imported, HubError> {
        let agent = self.agents.agent(&self.tenant, id).await?.ok_or_else(|| {
            HubError::new("The agent of this run was deleted, so there is nowhere to save the choice.")
        })?;
        let (_, version) = self.agent(agent.slug.as_str()).await?;
        let mut spec = version.spec;
        let mut permissions = spec.permissions.unwrap_or_default();
        if permissions.forbids(tool) {
            return Err(HubError::new(format!("{tool} is turned off in the newest version of {}.", agent.slug)));
        }
        permissions.remember(tool);
        spec.permissions = Some(permissions);
        self.save_spec(spec, Some(format!("{tool} no longer asks: approved in run {run}"))).await
    }

    /// What deleting an agent would take with it, and where it is used.
    pub async fn agent_uses(&self, slug: &str, places: AgentPlaces<'_>) -> Result<AgentUses, HubError> {
        let (agent, _) = self.agent(slug).await?;
        let own = agent.slug.clone();
        let mut uses = AgentUses::default();
        for team in self.agents.teams(&self.tenant).await? {
            if team.lead == own || team.members.contains(&own) {
                uses.teams.push(team.name);
            }
        }
        for workflow in places.workflows.workflows(&self.tenant).await? {
            let live = match workflow.live_version {
                Some(v) => places.workflows.version(&self.tenant, workflow.id, v).await?,
                None => None,
            };
            if names_agent(&workflow.draft, &own) || live.is_some_and(|v| names_agent(&v.spec, &own)) {
                uses.workflows.push(workflow.slug.to_string());
            }
        }
        let asks = format!("agent:{own}");
        for other in self.agents.agents(&self.tenant, false).await?.into_iter().filter(|a| a.id != agent.id) {
            if let Some(version) = self.agents.version(&self.tenant, other.id, other.current_version).await?
                && version.spec.access.iter().any(|a| a.trim() == asks)
            {
                uses.delegators.push(other.slug.to_string());
            }
        }
        let workers = places.org.workers(&self.tenant).await?;
        if workers.iter().any(|w| w.agent == own && w.kind.is_agent()) {
            uses.worker = true;
            uses.reports =
                workers.iter().filter(|w| w.reports_to.as_ref() == Some(&own)).map(|w| w.agent.to_string()).collect();
            uses.leads = places
                .org
                .settings(&self.tenant)
                .await?
                .departments
                .into_iter()
                .find(|d| d.lead.as_ref() == Some(&own))
                .map(|d| d.name);
        }
        (uses.conversations, uses.running) = places.retention.conversation_counts(&self.tenant, agent.id).await?;
        uses.memories = places.memory.scope_memories(&self.tenant, &Scope::Agent(agent.id)).await?.len() as u32;
        Ok(uses)
    }

    /// Delete an archived agent's definition and nothing else: its conversations and memory stay.
    pub async fn delete_archived_agent(&self, slug: &str) -> Result<(), HubError> {
        let (agent, _) = self.agent(slug).await?;
        if !agent.archived {
            return Err(HubError::new(format!("{slug} is not archived. Archive it first, then delete it.")));
        }
        self.agents.remove_agent(&self.tenant, agent.id).await?;
        Ok(())
    }

    /// Delete an agent, with its conversations and what it remembers when the person asks for that. An agent that works in the
    /// organisation is let go first, by the caller.
    pub async fn delete_agent(
        &self,
        slug: &str,
        options: DeleteAgent,
        engine: &dyn ExecutionEngine,
        retention: &SqliteRetention,
        memory: &dyn MemoryStore,
    ) -> Result<AgentDeleted, HubError> {
        let (agent, _) = self.agent(slug).await?;
        let mut done = AgentDeleted::default();
        if options.conversations {
            let ids = retention.conversation_roots(&self.tenant, None, Some(agent.id)).await?;
            crate::runs::stop_runs(engine, &self.tenant, &ids).await;
            done.runs = retention.erase(&self.tenant, &ids).await?;
        }
        if options.memory {
            for id in memory.scope_memories(&self.tenant, &Scope::Agent(agent.id)).await? {
                done.forgotten += u64::from(memory.forget(&self.tenant, id).await?);
            }
        }
        self.agents.remove_agent(&self.tenant, agent.id).await?;
        Ok(done)
    }

    /// Delete an evaluation run with the runs its cases made; only what they cost stays. One whose cases are still going is
    /// refused: it is cancelled first.
    pub async fn delete_eval_run(
        &self,
        id: EvalRunId,
        engine: &dyn ExecutionEngine,
        retention: &SqliteRetention,
    ) -> Result<EraseReport, HubError> {
        let gone = || HubError::new("There is no such evaluation run.");
        let found = self.agents.eval_run(&self.tenant, id).await?.ok_or_else(gone)?;
        let (ids, going) = retention.eval_roots(&self.tenant, id).await?;
        if found.status == "running" && going > 0 {
            return Err(HubError::new("This evaluation is still running. Cancel it first."));
        }
        // The record goes first, so an evaluation that is between two cases finds it gone and stops.
        if !self.agents.remove_eval_run(&self.tenant, id).await? {
            return Err(gone());
        }
        crate::runs::stop_runs(engine, &self.tenant, &ids).await;
        Ok(retention.erase(&self.tenant, &ids).await?)
    }

    /// Delete an agent with its versions and evaluation cases. What it remembered stays until a person forgets it.
    pub async fn remove_agent(&self, slug: &str) -> Result<(), HubError> {
        let (agent, _) = self.agent(slug).await?;
        self.agents.remove_agent(&self.tenant, agent.id).await?;
        Ok(())
    }

    /// Copy the files of every skill an agent version pins into `dir/<name>/`, so the agent file can travel with them.
    /// Returns the names written.
    pub async fn export_skills(&self, slug: &str, version: Option<u32>, dir: &Path) -> Result<Vec<String>, HubError> {
        let (_, found) = self.agent_version(slug, version).await?;
        let mut written = Vec::new();
        for pin in &found.spec.skills {
            if !self.skills.has(&pin.hash) {
                return Err(HubError::new(format!(
                    "The files of the skill {} are not in the library any more (they were cleaned up).",
                    pin.name
                )));
            }
            let target = dir.join(&pin.name);
            if target.exists() {
                return Err(HubError::new(format!("{} already exists. Choose an empty folder.", target.display())));
            }
            let record = self.agents.skill_version(&self.tenant, &pin.name, &pin.hash).await?;
            let files: Vec<String> = match record {
                Some(r) => r.files.into_iter().map(|f| f.path).collect(),
                None => return Err(HubError::new(format!("The skill {} is not known here.", pin.name))),
            };
            for rel in files {
                let bytes =
                    self.skills.read(&pin.hash, &rel, 20 * 1024 * 1024).map_err(|e| HubError::new(e.to_string()))?;
                let out = target.join(&rel);
                if let Some(parent) = out.parent() {
                    std::fs::create_dir_all(parent).map_err(|e| HubError::new(e.to_string()))?;
                }
                std::fs::write(&out, bytes).map_err(|e| HubError::new(e.to_string()))?;
            }
            written.push(pin.name.clone());
        }
        Ok(written)
    }

    /// An agent's file as it reads here: a picture is named by its hash. This is the text to edit on this computer.
    pub async fn agent_text(&self, slug: &str, version: Option<u32>) -> Result<String, HubError> {
        let (_, found) = self.agent_version(slug, version).await?;
        Ok(format::render(&found.spec, Some(found.version)))
    }

    /// An agent version as a Markdown file.
    pub async fn export_agent(&self, slug: &str, version: Option<u32>) -> Result<String, HubError> {
        let (_, found) = self.agent_version(slug, version).await?;
        let file = format::render(&found.spec, Some(found.version));
        match &found.spec.avatar.image {
            Some(hash) => Ok(match self.picture(hash).await? {
                Some(picture) => format::embed_picture(&file, &picture),
                None => file,
            }),
            None => Ok(file),
        }
    }

    /// What changed between two versions of an agent.
    pub async fn diff_agent(&self, slug: &str, from: u32, to: u32) -> Result<Vec<DiffLine>, HubError> {
        let (_, a) = self.agent_version(slug, Some(from)).await?;
        let (_, b) = self.agent_version(slug, Some(to)).await?;
        Ok(diff(&a.spec, &b.spec))
    }

    /// Write a new version that copies an older one.
    pub async fn rollback_agent(&self, slug: &str, to: u32) -> Result<AgentVersion, HubError> {
        let (agent, _) = self.agent(slug).await?;
        if self.agents.version(&self.tenant, agent.id, to).await?.is_none() {
            return Err(HubError::new(format!(
                "{} has no version {to}. `zorix agent versions {}` lists them.",
                agent.slug, agent.slug
            )));
        }
        Ok(self.agents.rollback(&self.tenant, agent.id, to, SystemClock.now()).await?)
    }

    /// The execution for a request to an agent (`version` `None` means the newest).
    pub async fn prepare_agent_run(
        &self,
        slug: &str,
        version: Option<u32>,
        ask: AgentAsk,
        resolver: &dyn ModelResolver,
    ) -> Result<NewExecution, HubError> {
        let (agent, found) = self.agent_version(slug, version).await?;
        if agent.archived {
            return Err(HubError::coded("agent.archived", [("slug", agent.slug.to_string())]));
        }
        prepare(&agent, &found, ask, &*self.agents, resolver).await.map_err(|e| HubError::new(e.to_string()))
    }

    // -----------------------------------------------------------------------------------------------------------------
    // Skills

    /// Import a skill from a folder or a zip file into the library and remember it as the newest of its name.
    pub async fn import_skill(&self, path: &Path) -> Result<SkillRecord, HubError> {
        let now = SystemClock.now();
        let library = self.skills.clone();
        let owned = path.to_path_buf();
        let is_zip = owned.is_file();
        let record = tokio::task::spawn_blocking(move || {
            if is_zip { library.import_zip(&owned, None, now) } else { library.import_folder(&owned, None, now) }
        })
        .await
        .map_err(|e| HubError::new(e.to_string()))?
        .map_err(|e| HubError::new(e.to_string()))?;
        self.agents.record_skill(&self.tenant, record.clone()).await?;
        Ok(record)
    }

    /// Every skill, by name.
    pub async fn skills_list(&self) -> Result<Vec<SkillRecord>, HubError> {
        Ok(self.agents.skills(&self.tenant).await?)
    }

    /// One skill by name.
    pub async fn skill(&self, name: &str) -> Result<SkillRecord, HubError> {
        self.agents
            .skill(&self.tenant, name)
            .await?
            .ok_or_else(|| HubError::new(format!("There is no skill called {name}. `zorix skill list` shows them.")))
    }

    /// Forget a skill. Agents that pinned it keep working until its files are cleaned up.
    pub async fn remove_skill(&self, name: &str) -> Result<(), HubError> {
        if self.agents.remove_skill(&self.tenant, name).await? {
            Ok(())
        } else {
            Err(HubError::new(format!("There is no skill called {name}.")))
        }
    }

    /// Delete the files of skills that nothing refers to (no agent version names them, none is current), and the package files
    /// no kept skill names.
    pub async fn clean_skills(&self) -> Result<zorix_agents::skills::GcReport, HubError> {
        let keep: std::collections::HashSet<String> =
            self.agents.referenced_skill_hashes(&self.tenant).await?.into_iter().collect();
        let packages: std::collections::HashSet<String> = self
            .agents
            .skill_records(&self.tenant)
            .await?
            .into_iter()
            .filter(|record| keep.contains(&record.hash))
            .flat_map(|record| record.packages.into_iter().map(|p| p.sha256))
            .collect();
        let (library, files) = (self.skills.clone(), self.packages.clone());
        tokio::task::spawn_blocking(move || {
            files.gc(&packages)?;
            library.gc(&keep)
        })
        .await
        .map_err(|e| HubError::new(e.to_string()))?
        .map_err(|e| HubError::new(e.to_string()))
    }

    /// Whether a person agreed to the packages of the newest version of a skill, and whether its files are all here.
    pub async fn skill_packages(&self, name: &str) -> Result<SkillPackagesState, HubError> {
        let record = self.skill(name).await?;
        self.packages_state(record).await
    }

    /// The same for one version of a skill, such as the one an agent pins.
    pub async fn skill_packages_at(&self, name: &str, hash: &str) -> Result<SkillPackagesState, HubError> {
        let record = self.skill_version(name, hash).await?;
        self.packages_state(record).await
    }

    async fn skill_version(&self, name: &str, hash: &str) -> Result<SkillRecord, HubError> {
        self.agents.skill_version(&self.tenant, name, hash).await?.ok_or_else(|| {
            HubError::new(format!("The skill {name} does not have that version. Look at its packages again."))
        })
    }

    async fn packages_state(&self, record: SkillRecord) -> Result<SkillPackagesState, HubError> {
        let approval = self.agents.skill_approval(&self.tenant, &record.hash).await?;
        let (files, packages) = (self.packages.clone(), record.packages.clone());
        let present = tokio::task::spawn_blocking(move || files.present(&packages))
            .await
            .map_err(|e| HubError::new(e.to_string()))?;
        Ok(SkillPackagesState { record, approval, present })
    }

    /// A person agrees to the packages of one version of a skill, the one shown to them by its `hash`: its files are fetched,
    /// checked and recorded. Another version, imported later or pinned elsewhere, is not covered.
    pub async fn approve_skill(&self, name: &str, hash: &str, by: &str) -> Result<SkillPackagesState, HubError> {
        let record = self.skill_version(name, hash).await?;
        if record.packages.is_empty() {
            return Err(HubError::new(format!(
                "The skill {name} declares no packages, so there is nothing to approve."
            )));
        }
        self.packages.fetch(&record.packages).await.map_err(|e| HubError::new(e.to_string()))?;
        // A skill with native code runs in a container: its image is fetched now, not during a run.
        if record.packages.iter().any(SkillPackage::is_native)
            && let Some(runtime) = container_runtime()
        {
            ensure_image(&runtime, PYTHON_IMAGE).await.map_err(|e| HubError::new(e.to_string()))?;
        }
        let approval = SkillApproval { hash: record.hash.clone(), by: by.to_string(), at: SystemClock.now() };
        self.agents.approve_skill(&self.tenant, approval).await?;
        self.packages_state(record).await
    }
}
