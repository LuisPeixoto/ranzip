//! The checks of the steps about agents, teams and workers.

use zorix_agents::{format, starters};
use zorix_core::plan::{Known, Operation};
use zorix_core::{
    AgentPermissions, AgentSlug, AgentSpec, AutonomyLevel, Avatar, MAX_TEAMS, Permission, Team, Worker, WorkerKind,
    validate_org,
};
use zorix_workforce::WorkerFields;

use super::sim::{Sim, SimAgent, close_to, close_warning};
use super::{Checked, PROPOSE, broke, no, rule};
use crate::tools::{Platform, is_read_tool};

impl Sim {
    /// The most this agent may do on its own, as a worker or through a team it is of that is one.
    fn autonomy_of(&self, agent: &AgentSlug) -> Option<AutonomyLevel> {
        let own = self.workers.get(agent.as_str()).map(|w| w.autonomy);
        let through = self
            .teams
            .values()
            .filter(|team| team.lead == *agent || team.members.contains(agent))
            .filter_map(|team| self.workers.get(team.slug.as_str()))
            .filter(|worker| worker.kind == WorkerKind::Team)
            .map(|worker| worker.autonomy);
        own.into_iter().chain(through).max()
    }

    pub(super) fn live_agent(&self, slug: &str) -> Checked<()> {
        match self.agents.get(slug) {
            Some(agent) if !agent.archived => Ok(()),
            Some(_) => Err(no(format!("the agent {slug} is archived."))),
            None => Err(no(format!(
                "there is no agent called {slug}. Create it in an earlier step, or use one that agents.list shows."
            ))),
        }
    }

    pub(super) async fn spec(&mut self, platform: &Platform, slug: &str) -> Checked<AgentSpec> {
        self.live_agent(slug)?;
        if let Some(spec) = self.agents.get(slug).and_then(|a| a.spec.clone()) {
            return Ok(spec);
        }
        let (_, version) = platform.hub.agent(slug).await.map_err(broke)?;
        if let Some(agent) = self.agents.get_mut(slug) {
            agent.spec = Some(version.spec.clone());
        }
        Ok(version.spec)
    }

    pub(super) fn free_agent_slug(&self, slug: &str) -> Checked<()> {
        let Some(agent) = self.agents.get(slug) else { return Ok(()) };
        let archived = if agent.archived { " (archived)" } else { "" };
        Err(no(format!(
            "there is already an agent called {slug}{archived}. Change it with update_agent, or list it as reused."
        )))
    }

    pub(super) fn insert_agent(&mut self, step: usize, spec: AgentSpec) {
        let slug = spec.slug.to_string();
        let existing = self.agents.iter().map(|(s, a)| (s.as_str(), a.name.as_str()));
        if let Some(close) = close_to(&slug, &spec.name, existing) {
            self.warn(step, close_warning("agent", &close));
        }
        self.agents.insert(slug, SimAgent { name: spec.name.clone(), archived: false, spec: Some(spec) });
    }

    /// Only tools that exist may be given, and never the assistant's own.
    pub(super) fn check_tools(&self, patterns: &[String]) -> Checked<()> {
        for pattern in patterns {
            zorix_core::validate_tool_pattern(pattern).map_err(no)?;
            if pattern == PROPOSE || is_read_tool(pattern) {
                return Err(no(format!("only the assistant may use {pattern}; leave it out.")));
            }
            let of_a_server = pattern.strip_prefix("mcp.").is_some_and(|rest| {
                let server = rest.split('.').next().unwrap_or_default();
                server == "*" || self.servers.contains(server)
            });
            let wanted = Permission::use_tool(pattern.as_str());
            let known = self
                .tools
                .iter()
                .any(|id| id != PROPOSE && !is_read_tool(id) && wanted.covers(&Permission::use_tool(id.as_str())));
            if !known && !of_a_server {
                return Err(no(format!("there is no tool {pattern}. agents.get shows the tools agents use.")));
            }
        }
        Ok(())
    }

    pub(super) fn check_model(platform: &Platform, model: &str) -> Checked<()> {
        platform.resolver.candidates(model).map(|_| ()).map_err(|why| no(format!("the model {model}: {why}")))
    }

    pub(super) async fn agent_step(
        &mut self,
        platform: &Platform,
        model: &str,
        index: usize,
        operation: &mut Operation,
    ) -> Checked<Known> {
        let mut known = Known::default();
        match operation {
            Operation::CreateAgent { slug, name, description, instructions, model: chosen, tools, access, level } => {
                self.free_agent_slug(slug.as_str())?;
                self.check_tools(tools)?;
                let chosen = chosen.get_or_insert_with(|| model.to_string());
                Self::check_model(platform, chosen)?;
                let mut spec = AgentSpec::new(slug.clone(), name.clone(), chosen.clone());
                spec.description.clone_from(description);
                spec.instructions.clone_from(instructions);
                spec.tools.clone_from(tools);
                spec.access.clone_from(access);
                spec.permissions = level.map(AgentPermissions::new);
                spec.validate().map_err(rule)?;
                known.runs_unattended = self.runs_agent(slug.as_str());
                self.insert_agent(index, spec);
            }
            Operation::AgentFromTemplate { template, slug } => {
                let starter = starters::get(template).ok_or_else(|| {
                    let known: Vec<&str> = starters::all().iter().map(|s| s.id).collect();
                    no(format!("there is no agent template {template}. They are: {}.", known.join(", ")))
                })?;
                let mut spec = format::parse(starter.agent).map_err(broke)?.spec;
                if let Some(slug) = slug {
                    spec.slug = slug.clone();
                }
                *slug = Some(spec.slug.clone());
                self.free_agent_slug(spec.slug.as_str())?;
                if let Err(why) = platform.resolver.candidates(&spec.models.default) {
                    self.warn(index, format!("the template uses the model {}: {why}", spec.models.default));
                }
                known.access.clone_from(&spec.access);
                known.tools.clone_from(&spec.tools);
                known.level = spec.permissions.as_ref().map(|p| p.level);
                known.runs_unattended = self.runs_agent(spec.slug.as_str());
                self.insert_agent(index, spec);
            }
            Operation::UpdateAgent { agent, name, description, instructions, model: chosen, tools, access, level } => {
                let mut spec = self.spec(platform, agent.as_str()).await?;
                known.access.clone_from(&spec.access);
                known.tools.clone_from(&spec.tools);
                known.level = spec.permissions.as_ref().map(|p| p.level);
                known.always_allows = spec.permissions.as_ref().is_some_and(|p| !p.always_allow.is_empty());
                known.autonomy = self.autonomy_of(agent);
                known.runs_unattended = self.runs_agent(agent.as_str());
                if let Some(tools) = tools {
                    let new: Vec<String> = tools.iter().filter(|t| !spec.tools.contains(t)).cloned().collect();
                    self.check_tools(&new)?;
                    spec.tools.clone_from(tools);
                }
                if let Some(chosen) = chosen {
                    Self::check_model(platform, chosen)?;
                    spec.models.default.clone_from(chosen);
                }
                if let Some(name) = name {
                    spec.name.clone_from(name);
                }
                if let Some(description) = description {
                    spec.description.clone_from(description);
                }
                if let Some(instructions) = instructions {
                    spec.instructions.clone_from(instructions);
                }
                if let Some(access) = access {
                    spec.access.clone_from(access);
                }
                if let Some(level) = level {
                    spec.permissions.get_or_insert_with(AgentPermissions::default).level = *level;
                }
                spec.validate().map_err(rule)?;
                if let Some(entry) = self.agents.get_mut(agent.as_str()) {
                    entry.name.clone_from(&spec.name);
                    entry.spec = Some(spec);
                }
            }
            Operation::ArchiveAgent { agent } => {
                self.live_agent(agent.as_str())?;
                let teams: Vec<String> = self
                    .teams
                    .values()
                    .filter(|t| t.lead == *agent || t.members.contains(agent))
                    .map(|t| t.slug.to_string())
                    .collect();
                if !teams.is_empty() {
                    self.warn(index, format!("{agent} is in the teams {}.", teams.join(", ")));
                }
                if let Some(entry) = self.agents.get_mut(agent.as_str()) {
                    entry.archived = true;
                }
            }
            Operation::DeleteAgent { agent } => {
                match self.agents.get(agent.as_str()) {
                    None => return Err(no(format!("there is no agent called {agent}."))),
                    Some(entry) if !entry.archived => {
                        return Err(no(format!("archive {agent} first (archive_agent), then delete_agent.")));
                    }
                    Some(_) => {}
                }
                if self.workers.contains_key(agent.as_str()) {
                    return Err(no(format!("{agent} is a worker. Add a needs_you step: the person lets it go first.")));
                }
                self.agents.remove(agent.as_str());
            }
            _ => {}
        }
        Ok(known)
    }

    pub(super) fn check_team(&self, team: &Team) -> Checked<()> {
        for slug in std::iter::once(&team.lead).chain(&team.members) {
            self.live_agent(slug.as_str())?;
        }
        team.validate().map_err(rule)
    }

    pub(super) fn team(&self, slug: &str) -> Checked<&Team> {
        self.teams.get(slug).ok_or_else(|| no(format!("there is no team called {slug}.")))
    }

    pub(super) fn team_step(&mut self, platform: &Platform, index: usize, operation: &Operation) -> Checked<Known> {
        let mut known = Known::default();
        match operation {
            Operation::CreateTeam { slug, name, description, lead, members } => {
                if self.teams.contains_key(slug.as_str()) {
                    return Err(no(format!(
                        "there is already a team called {slug}. Change it with update_team, or list it as reused."
                    )));
                }
                if self.teams.len() >= MAX_TEAMS {
                    return Err(no(format!("there are {MAX_TEAMS} teams at most.")));
                }
                let team = Team {
                    tenant: platform.tenant.clone(),
                    slug: slug.clone(),
                    name: name.clone(),
                    description: description.clone(),
                    avatar: Avatar::default(),
                    lead: lead.clone(),
                    members: members.clone(),
                    updated_at: platform.clock.now(),
                    version: 1,
                };
                self.check_team(&team)?;
                known.runs_unattended = self.runs_team(slug.as_str());
                let existing = self.teams.values().map(|t| (t.slug.as_str(), t.name.as_str()));
                if let Some(close) = close_to(slug.as_str(), name, existing) {
                    self.warn(index, close_warning("team", &close));
                }
                self.teams.insert(slug.to_string(), team);
            }
            Operation::UpdateTeam { team, name, description, lead, members } => {
                let mut next = self.team(team.as_str())?.clone();
                known.lead = Some(next.lead.to_string());
                known.members = std::iter::once(&next.lead).chain(&next.members).map(ToString::to_string).collect();
                if let Some(name) = name {
                    next.name.clone_from(name);
                }
                if let Some(description) = description {
                    next.description.clone_from(description);
                }
                if let Some(lead) = lead {
                    next.lead = lead.clone();
                }
                if let Some(members) = members {
                    next.members.clone_from(members);
                }
                self.check_team(&next)?;
                self.teams.insert(team.to_string(), next);
            }
            Operation::DeleteTeam { team } => {
                self.team(team.as_str())?;
                self.teams.remove(team.as_str());
            }
            _ => {}
        }
        Ok(known)
    }

    pub(super) fn worker(&self, agent: &AgentSlug) -> Checked<&Worker> {
        self.workers.get(agent.as_str()).ok_or_else(|| no(format!("{agent} is not a worker. Hire it first.")))
    }

    /// The organisation with this worker in it must still hold together.
    pub(super) fn place_worker(&mut self, worker: Worker) -> Checked<()> {
        let mut all: Vec<Worker> = self.workers.values().filter(|w| w.agent != worker.agent).cloned().collect();
        all.push(worker.clone());
        validate_org(&self.settings, &all).map_err(rule)?;
        self.workers.insert(worker.agent.to_string(), worker);
        Ok(())
    }

    pub(super) fn worker_step(&mut self, platform: &Platform, operation: &Operation) -> Checked<Known> {
        let mut known = Known::default();
        match operation {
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
                match kind {
                    WorkerKind::Agent => self.live_agent(agent.as_str())?,
                    WorkerKind::Team => {
                        // The team's limits take the place of its lead's.
                        let lead = &self.team(agent.as_str())?.lead;
                        if let Some(lead) = self.workers.get(lead.as_str()) {
                            known.autonomy = Some(lead.autonomy);
                            known.budget_micros = lead.weekly_budget_micros;
                        }
                    }
                }
                if self.workers.contains_key(agent.as_str()) {
                    return Err(no(format!("{agent} is already a worker. Change it with edit_worker.")));
                }
                let tenant = platform.tenant.clone();
                let mut worker =
                    Worker::new(tenant, agent.clone(), role.trim(), department.clone(), platform.clock.now());
                worker.kind = *kind;
                worker.reports_to.clone_from(reports_to);
                worker.manager = *manager;
                worker.autonomy = *autonomy;
                worker.weekly_budget_micros = *weekly_budget_micros;
                worker.still_ask.clone_from(still_ask);
                self.place_worker(worker)?;
            }
            Operation::EditWorker {
                agent,
                role,
                department,
                reports_to,
                autonomy,
                weekly_budget_micros,
                still_ask,
            } => {
                let mut worker = self.worker(agent)?.clone();
                let before = WorkerFields::of(&worker);
                known.autonomy = Some(before.autonomy);
                known.budget_micros = before.weekly_budget_micros;
                known.still_ask = before.still_ask;
                if let Some(role) = role {
                    worker.role = role.trim().to_string();
                }
                if let Some(department) = department {
                    worker.department.clone_from(department);
                }
                if reports_to.is_some() {
                    worker.reports_to.clone_from(reports_to);
                }
                if let Some(autonomy) = autonomy {
                    worker.autonomy = *autonomy;
                }
                if weekly_budget_micros.is_some() {
                    worker.weekly_budget_micros = *weekly_budget_micros;
                }
                if let Some(still_ask) = still_ask {
                    worker.still_ask.clone_from(still_ask);
                }
                self.place_worker(worker)?;
            }
            _ => {}
        }
        Ok(known)
    }
}
