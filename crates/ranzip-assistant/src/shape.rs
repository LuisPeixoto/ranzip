//! The definitions a step makes or changes, built one way for checking a plan and for applying it, so that what was
//! checked is what is made; and the fingerprints of what a step acts on, which a yes is bound to.

use ranzip_core::plan::{Operation, TaskRef};
use ranzip_core::{
    AgentPermissions, AgentSpec, Avatar, Error, Project, ProjectKey, Result, TaskKey, Team, TenantId, Timestamp,
    Worker, WorkerKind, WorkflowSpec, canonical_hash,
};
use ranzip_projects::{ProjectFields, TaskFields};
use ranzip_workforce::WorkerFields;
use serde_json::{Value, json};

use crate::tools::Platform;

/// The agent a `create_agent` step makes. `model` is used when the step names none.
pub(crate) fn new_agent(operation: &Operation, model: &str) -> Option<AgentSpec> {
    let Operation::CreateAgent { slug, name, description, instructions, model: chosen, tools, access, level } =
        operation
    else {
        return None;
    };
    let model = chosen.clone().unwrap_or_else(|| model.to_string());
    let mut spec = AgentSpec::new(slug.clone(), name.clone(), model);
    spec.description.clone_from(description);
    spec.instructions.clone_from(instructions);
    spec.tools.clone_from(tools);
    spec.access.clone_from(access);
    spec.permissions = level.map(AgentPermissions::new);
    Some(spec)
}

/// Apply an `update_agent` step: what it leaves out stays, and a list replaces the whole list.
pub(crate) fn change_agent(spec: &mut AgentSpec, operation: &Operation) {
    let Operation::UpdateAgent { name, description, instructions, model, tools, access, level, .. } = operation else {
        return;
    };
    if let Some(name) = name {
        spec.name.clone_from(name);
    }
    if let Some(description) = description {
        spec.description.clone_from(description);
    }
    if let Some(instructions) = instructions {
        spec.instructions.clone_from(instructions);
    }
    if let Some(model) = model {
        spec.models.default.clone_from(model);
    }
    if let Some(tools) = tools {
        spec.tools.clone_from(tools);
    }
    if let Some(access) = access {
        spec.access.clone_from(access);
    }
    if let Some(level) = level {
        spec.permissions.get_or_insert_with(AgentPermissions::default).level = *level;
    }
}

/// The team a `create_team` step makes.
pub(crate) fn new_team(operation: &Operation, tenant: &TenantId, now: Timestamp) -> Option<Team> {
    let Operation::CreateTeam { slug, name, description, lead, members } = operation else {
        return None;
    };
    Some(Team {
        tenant: tenant.clone(),
        slug: slug.clone(),
        name: name.clone(),
        description: description.clone(),
        avatar: Avatar::default(),
        lead: lead.clone(),
        members: members.clone(),
        updated_at: now,
        version: 1,
    })
}

/// Apply an `update_team` step.
pub(crate) fn change_team(team: &mut Team, operation: &Operation) {
    let Operation::UpdateTeam { name, description, lead, members, .. } = operation else {
        return;
    };
    if let Some(name) = name {
        team.name.clone_from(name);
    }
    if let Some(description) = description {
        team.description.clone_from(description);
    }
    if let Some(lead) = lead {
        team.lead = lead.clone();
    }
    if let Some(members) = members {
        team.members.clone_from(members);
    }
}

/// Apply an `update_project` step.
pub(crate) fn change_project(fields: &mut ProjectFields, operation: &Operation) {
    let Operation::UpdateProject { name, description, manager, due, .. } = operation else {
        return;
    };
    if let Some(name) = name {
        fields.name.clone_from(name);
    }
    if let Some(description) = description {
        fields.description.clone_from(description);
    }
    if manager.is_some() {
        fields.manager.clone_from(manager);
    }
    if due.is_some() {
        fields.due.clone_from(due);
    }
}

/// Apply an `update_task` step. The tasks it waits for are given by key, since the step may name them by an earlier one.
pub(crate) fn change_task(fields: &mut TaskFields, operation: &Operation, waits_for: Option<Vec<TaskKey>>) {
    let Operation::UpdateTask { title, description, priority, assignee, due, .. } = operation else {
        return;
    };
    if let Some(title) = title {
        fields.title.clone_from(title);
    }
    if let Some(description) = description {
        fields.description.clone_from(description);
    }
    if let Some(priority) = priority {
        fields.priority = *priority;
    }
    if assignee.is_some() {
        fields.assignee.clone_from(assignee);
    }
    if due.is_some() {
        fields.due.clone_from(due);
    }
    if let Some(waits_for) = waits_for {
        fields.depends_on = waits_for;
    }
}

/// Apply an `edit_worker` step.
pub(crate) fn change_worker(fields: &mut WorkerFields, operation: &Operation) {
    let Operation::EditWorker {
        role,
        department,
        reports_to,
        autonomy,
        weekly_budget_micros,
        still_ask,
        rank,
        class,
        model,
        ..
    } = operation
    else {
        return;
    };
    if rank.is_some() {
        fields.rank = *rank;
    }
    if class.is_some() {
        fields.class = *class;
    }
    if model.is_some() {
        fields.model.clone_from(model);
    }
    if let Some(role) = role {
        fields.role.clone_from(role);
    }
    if let Some(department) = department {
        fields.department.clone_from(department);
    }
    if reports_to.is_some() {
        fields.reports_to.clone_from(reports_to);
    }
    if let Some(autonomy) = autonomy {
        fields.autonomy = *autonomy;
    }
    if weekly_budget_micros.is_some() {
        fields.weekly_budget_micros = *weekly_budget_micros;
    }
    if let Some(still_ask) = still_ask {
        fields.still_ask.clone_from(still_ask);
    }
}

/// Apply a `set_allocation_policy` step to the policy it changes.
pub(crate) fn change_policy(policy: &mut ranzip_core::AllocationPolicy, operation: &Operation) {
    let Operation::SetAllocationPolicy {
        enabled,
        class_models,
        max_class,
        advanced_weekly_cap_micros,
        no_advanced_cap,
        escalation,
        max_escalations,
    } = operation
    else {
        return;
    };
    if let Some(enabled) = enabled {
        policy.enabled = *enabled;
    }
    for (class, models) in class_models.iter().flatten() {
        if models.is_empty() {
            policy.class_models.remove(class);
        } else {
            policy.class_models.insert(*class, models.clone());
        }
    }
    if let Some(max_class) = max_class {
        policy.max_class = *max_class;
    }
    if *no_advanced_cap {
        policy.advanced_weekly_cap_micros = None;
    } else if advanced_weekly_cap_micros.is_some() {
        policy.advanced_weekly_cap_micros = *advanced_weekly_cap_micros;
    }
    if let Some(escalation) = escalation {
        policy.escalation = *escalation;
    }
    if let Some(n) = max_escalations {
        policy.max_escalations = *n;
    }
}

/// The keys of a step's tasks, once every one of them is named by its key.
pub(crate) fn keys(references: &[TaskRef]) -> Option<Vec<TaskKey>> {
    references
        .iter()
        .map(|reference| match reference {
            TaskRef::Key(key) => Some(key.clone()),
            TaskRef::Step { .. } => None,
        })
        .collect()
}

/// The fingerprint of a workflow's definition, which a step about "this workflow" is bound to. Where a step sits on the
/// canvas is no part of it.
pub(crate) fn fingerprint(spec: &WorkflowSpec) -> String {
    spec.hash()
}

/// What publishing is bound to: the draft, and whether the workflow is on, which says whether it then runs on its own.
pub(crate) fn publish_mark(draft: &WorkflowSpec, enabled: bool) -> String {
    canonical_hash(&json!({"draft": draft.hash(), "enabled": enabled}))
}

/// What deleting is bound to: all of the workflow a person can see.
pub(crate) fn delete_mark(draft: &WorkflowSpec, live: Option<&WorkflowSpec>, enabled: bool) -> String {
    canonical_hash(&json!({"draft": draft.hash(), "live": live.map(WorkflowSpec::hash), "enabled": enabled}))
}

fn worker_seen(worker: &Worker) -> Value {
    json!({"hired": worker.hired_at, "role": worker.role, "department": worker.department,
        "reports_to": worker.reports_to, "autonomy": worker.autonomy, "budget": worker.weekly_budget_micros,
        "still_ask": worker.still_ask, "rank": worker.rank, "class": worker.class, "model": worker.model})
}

impl Platform {
    /// The fingerprint of what a step acts on, as it is now: an agent, a team, a project, a task or a worker. A yes to a
    /// step that still asks is about that, and about nothing it turned into since. `None` for what a step makes and for
    /// what is not there. Workflows are read through the simulation, which knows what earlier steps do to them.
    pub(crate) async fn seen(&self, operation: &Operation) -> Result<Option<String>> {
        let hub = |e: ranzip_hub::HubError| Error::Storage(e.to_string());
        let value = match operation {
            Operation::UpdateAgent { agent, .. }
            | Operation::ArchiveAgent { agent }
            | Operation::DeleteAgent { agent }
            | Operation::RunAgent { agent, .. } => {
                let cards = self.hub.agent_cards(true).await.map_err(hub)?;
                if !cards.iter().any(|card| card.slug == agent.as_str()) {
                    return Ok(None);
                }
                let (here, version) = self.hub.agent(agent.as_str()).await.map_err(hub)?;
                json!({"agent": here.id, "archived": here.archived, "spec": version.spec})
            }
            Operation::UpdateTeam { team, .. } | Operation::DeleteTeam { team } | Operation::RunTeam { team, .. } => {
                let teams = self.hub.teams().await.map_err(hub)?;
                let Some(card) = teams.into_iter().find(|card| card.team.slug == *team) else { return Ok(None) };
                let team = card.team;
                json!({"name": team.name, "description": team.description, "lead": team.lead, "members": team.members})
            }
            Operation::UpdateProject { project, .. } => {
                let Some(found) = self.stored_project(project).await? else { return Ok(None) };
                json!({"project": found.id, "manager": found.manager, "archived": found.archived})
            }
            Operation::UpdateTask { task: TaskRef::Key(key), .. }
            | Operation::MoveTask { task: TaskRef::Key(key), .. }
            | Operation::DeleteTask { task: TaskRef::Key(key) } => {
                if self.stored_project(&key.project).await?.is_none() {
                    return Ok(None);
                }
                let (_, tasks) = self.projects.stored_tasks(&key.project).await?;
                let Some(task) = tasks.into_iter().find(|task| task.key == *key) else { return Ok(None) };
                // A step that replaces what the task waits for is about that list too.
                let waits_for =
                    matches!(operation, Operation::UpdateTask { depends_on: Some(_), .. }).then_some(&task.depends_on);
                json!({"created": task.created_at, "title": task.title, "description": task.description,
                    "priority": task.priority, "assignee": task.assignee, "due": task.due, "state": task.state,
                    "waits_for": waits_for})
            }
            Operation::EditWorker { agent, .. } => {
                let workers = self.workforce.workers().await?;
                let Some(worker) = workers.iter().find(|w| w.agent == *agent) else { return Ok(None) };
                worker_seen(worker)
            }
            // A team takes its lead's limits' place, so hiring one is about those.
            Operation::HireWorker { agent, kind: WorkerKind::Team, .. } => {
                let teams = self.hub.teams().await.map_err(hub)?;
                let Some(card) = teams.into_iter().find(|card| card.team.slug == *agent) else { return Ok(None) };
                let workers = self.workforce.workers().await?;
                let lead = workers.iter().find(|w| w.agent == card.team.lead);
                json!({"lead": card.team.lead, "limits": lead.map(worker_seen)})
            }
            _ => return Ok(None),
        };
        Ok(Some(canonical_hash(&value)))
    }

    /// Whether what a step that changes something would write is there already, so that applying it would change
    /// nothing. That is how a change that was interrupted, or whose result could not be written, is known to be made.
    pub(crate) async fn in_effect(&self, operation: &Operation) -> Result<bool> {
        let hub = |e: ranzip_hub::HubError| Error::Storage(e.to_string());
        Ok(match operation {
            Operation::UpdateAgent { agent, .. } => {
                let cards = self.hub.agent_cards(true).await.map_err(hub)?;
                if !cards.iter().any(|card| card.slug == agent.as_str()) {
                    return Ok(false);
                }
                let (_, version) = self.hub.agent(agent.as_str()).await.map_err(hub)?;
                let mut next = version.spec.clone();
                change_agent(&mut next, operation);
                next == version.spec
            }
            Operation::UpdateTeam { team, .. } => {
                let teams = self.hub.teams().await.map_err(hub)?;
                teams.into_iter().find(|card| card.team.slug == *team).is_some_and(|card| {
                    let mut next = card.team.clone();
                    change_team(&mut next, operation);
                    next == card.team
                })
            }
            Operation::UpdateWorkflow { workflow, spec } => {
                let found = self.workflows.store().workflow_by_slug(&self.tenant, workflow).await?;
                found.is_some_and(|found| found.draft == **spec)
            }
            Operation::UpdateProject { project, .. } => self.stored_project(project).await?.is_some_and(|project| {
                let before = ProjectFields::of(&project);
                let mut next = before.clone();
                change_project(&mut next, operation);
                next == before
            }),
            Operation::UpdateTask { task: TaskRef::Key(key), depends_on, .. } => {
                if self.stored_project(&key.project).await?.is_none() {
                    return Ok(false);
                }
                let (_, tasks) = self.projects.stored_tasks(&key.project).await?;
                tasks.into_iter().find(|task| task.key == *key).is_some_and(|task| {
                    let before = TaskFields::of(&task);
                    let mut next = before.clone();
                    change_task(&mut next, operation, depends_on.as_deref().and_then(keys));
                    next == before
                })
            }
            Operation::EditWorker { agent, .. } => {
                let workers = self.workforce.workers().await?;
                workers.iter().find(|w| w.agent == *agent).is_some_and(|worker| {
                    let before = WorkerFields::of(worker);
                    let mut next = before.clone();
                    change_worker(&mut next, operation);
                    next == before
                })
            }
            Operation::SetAllocationPolicy { .. } => {
                let before = self.workforce.settings().await?.allocation;
                let mut next = before.clone();
                change_policy(&mut next, operation);
                next == before
            }
            _ => false,
        })
    }

    /// A project, archived or not.
    async fn stored_project(&self, key: &ProjectKey) -> Result<Option<Project>> {
        for archived in [false, true] {
            let cards = self.projects.stored_projects(archived).await?;
            if let Some(card) = cards.into_iter().find(|card| card.project.key == *key) {
                return Ok(Some(card.project));
            }
        }
        Ok(None)
    }
}
