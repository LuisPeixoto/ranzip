//! The checks of the steps about workflows and the servers they may need.

use std::collections::BTreeSet;

use ranzip_core::plan::{Known, Operation};
use ranzip_core::{ProjectKey, StepKind, TaskOn, TaskState, Who, WorkflowSlug, WorkflowSpec};
use ranzip_workflows::WorkflowService;

use super::sim::{Sim, SimFlow, close_to, close_warning};
use super::{Checked, broke, no};
use crate::shape::{delete_mark, fingerprint, publish_mark};
use crate::tools::Platform;

impl Sim {
    /// The definitions that run with nobody asking: those of the workflows that are on, and those these run.
    fn automatic(&self) -> Vec<&WorkflowSpec> {
        let mut found = Vec::new();
        let mut seen = BTreeSet::new();
        let mut next: Vec<&str> = self.flows.iter().filter(|(_, f)| f.enabled).map(|(slug, _)| slug.as_str()).collect();
        while let Some(slug) = next.pop() {
            if !seen.insert(slug) {
                continue;
            }
            let Some(spec) = self.flows.get(slug).and_then(|f| f.live.as_ref()) else { continue };
            found.push(spec);
            next.extend(spec.steps.iter().filter_map(|step| match &step.kind {
                StepKind::Workflow { workflow, .. } => Some(workflow.as_str()),
                _ => None,
            }));
        }
        found
    }

    fn automatic_steps(&self) -> impl Iterator<Item = &StepKind> {
        self.automatic().into_iter().flat_map(|spec| spec.steps.iter().map(|step| &step.kind))
    }

    pub(super) fn runs_workflow(&self, slug: &str) -> bool {
        self.automatic_steps()
            .any(|kind| matches!(kind, StepKind::Workflow { workflow, .. } if workflow.as_str() == slug))
    }

    pub(super) fn runs_team(&self, slug: &str) -> bool {
        self.automatic_steps().any(|kind| match kind {
            StepKind::Team { team, .. } => team.as_str() == slug,
            StepKind::Task { assign: Some(Who::Team { slug: team }), .. } => team.as_str() == slug,
            _ => false,
        })
    }

    /// Whether the agent is run by one of them, itself or as one of a team they run.
    pub(super) fn runs_agent(&self, slug: &str) -> bool {
        let named = self.automatic_steps().any(|kind| match kind {
            StepKind::Agent { agent, .. } | StepKind::Loop { agent, .. } => agent.as_str() == slug,
            StepKind::Task { assign: Some(Who::Agent { slug: agent }), .. } => agent.as_str() == slug,
            _ => false,
        });
        named
            || self.teams.values().any(|team| {
                let of_it = team.lead.as_str() == slug || team.members.iter().any(|m| m.as_str() == slug);
                of_it && self.runs_team(team.slug.as_str())
            })
    }

    /// Whether a workflow that is on starts when a task of the project is made, or moves to `to`.
    pub(super) fn watched(&self, project: &ProjectKey, to: Option<TaskState>) -> bool {
        self.flows.values().filter(|f| f.enabled).filter_map(|f| f.live.as_ref()).any(|spec| {
            spec.triggers().any(|trigger| match &trigger.kind {
                StepKind::TaskChanged { project: watched, on, to: lane } if watched == project => match (on, to) {
                    (TaskOn::Created, None) => true,
                    (TaskOn::Moved, Some(to)) => lane.is_none_or(|lane| lane == to),
                    _ => false,
                },
                _ => false,
            })
        })
    }

    pub(super) fn flow(&self, slug: &str) -> Checked<&SimFlow> {
        self.flows.get(slug).ok_or_else(|| no(format!("there is no workflow called {slug}.")))
    }

    pub(super) fn published(&self, slug: &str) -> Checked<()> {
        if self.flow(slug)?.live.is_some() {
            Ok(())
        } else {
            Err(no(format!("{slug} is not published. Publish it first with publish_workflow.")))
        }
    }

    pub(super) fn free_flow_slug(&self, slug: &str) -> Checked<()> {
        if self.flows.contains_key(slug) {
            Err(no(format!(
                "there is already a workflow called {slug}. Change it with update_workflow, or list it as reused."
            )))
        } else {
            Ok(())
        }
    }

    /// What the steps of a workflow name. With `strict`, a missing agent, team or project refuses the step; without it
    /// (a draft made from a starter, which a person still reads and fills in) it is only said.
    pub(super) async fn check_names(
        &mut self,
        platform: &Platform,
        step: usize,
        spec: &WorkflowSpec,
        strict: bool,
    ) -> Checked<()> {
        let mut gone = Vec::new();
        let mut later = Vec::new();
        for part in &spec.steps {
            let id = part.id.as_str();
            match &part.kind {
                StepKind::Agent { agent, .. } | StepKind::Loop { agent, .. }
                    if self.live_agent(agent.as_str()).is_err() =>
                {
                    gone.push(format!("its step {id} names the agent {agent}, which is not here"));
                }
                StepKind::Team { team, .. } if !self.teams.contains_key(team.as_str()) => {
                    gone.push(format!("its step {id} names the team {team}, which is not here"));
                }
                StepKind::Task { project, .. } | StepKind::TaskChanged { project, .. }
                    if self.projects.get(project.as_str()).is_none_or(|p| p.archived) =>
                {
                    gone.push(format!("its step {id} names the project {project}, which is not here"));
                }
                StepKind::Workflow { workflow, .. }
                    if self.flows.get(workflow.as_str()).is_none_or(|f| f.live.is_none()) =>
                {
                    later.push(format!("its step {id} runs {workflow}, which is not published yet"));
                }
                _ => {}
            }
        }
        for missing in platform.workflows.missing(spec).await.map_err(broke)? {
            if missing.kind == "connection" {
                later.push(format!(
                    "its step {} needs a {} connection, which the person adds in Integrations",
                    missing.step, missing.name
                ));
            }
        }
        if strict && !gone.is_empty() {
            return Err(no(format!("{}.", gone.join("; "))));
        }
        for sentence in gone.into_iter().chain(later) {
            self.warn(step, format!("{sentence}."));
        }
        Ok(())
    }

    pub(super) fn insert_flow(&mut self, step: usize, slug: &WorkflowSlug, spec: WorkflowSpec) {
        let existing = self.flows.iter().map(|(s, f)| (s.as_str(), f.name.as_str()));
        if let Some(close) = close_to(slug.as_str(), &spec.name, existing) {
            self.warn(step, close_warning("workflow", &close));
        }
        let flow = SimFlow { name: spec.name.clone(), draft: spec, live: None, enabled: false };
        self.flows.insert(slug.to_string(), flow);
    }

    pub(super) async fn workflow_step(
        &mut self,
        platform: &Platform,
        index: usize,
        operation: &mut Operation,
    ) -> Checked<Known> {
        let mut known = Known::default();
        match operation {
            Operation::CreateWorkflow { slug, spec } => {
                self.free_flow_slug(slug.as_str())?;
                ranzip_workflows::check::validate(spec).map_err(no)?;
                self.check_names(platform, index, spec, true).await?;
                self.insert_flow(index, slug, (**spec).clone());
            }
            Operation::WorkflowFromTemplate { template, slug } => {
                let file = WorkflowService::template_file(template).map_err(|_| {
                    let known: Vec<String> = WorkflowService::templates().into_iter().map(|t| t.id).collect();
                    no(format!("there is no workflow starter {template}. They are: {}.", known.join(", ")))
                })?;
                let target = slug.get_or_insert(file.slug).clone();
                self.free_flow_slug(target.as_str())?;
                self.check_names(platform, index, &file.workflow, false).await?;
                self.insert_flow(index, &target, file.workflow);
            }
            Operation::UpdateWorkflow { workflow, spec } => {
                // Saving replaces the draft, so it is the one that was read that is replaced.
                known.against = Some(fingerprint(&self.flow(workflow.as_str())?.draft));
                ranzip_workflows::check::validate(spec).map_err(no)?;
                self.check_names(platform, index, spec, true).await?;
                if let Some(flow) = self.flows.get_mut(workflow.as_str()) {
                    flow.name.clone_from(&spec.name);
                    flow.draft = (**spec).clone();
                }
            }
            Operation::PublishWorkflow { workflow, .. } => {
                let flow = self.flow(workflow.as_str())?;
                let draft = flow.draft.clone();
                let flow_enabled = flow.enabled;
                known.workflow_enabled = flow_enabled;
                known.against = Some(publish_mark(&draft, flow_enabled));
                known.acts = draft.unattended().iter().map(|step| step.title.clone()).collect();
                known.acts_without_asking = !known.acts.is_empty();
                known.runs_unattended = self.runs_workflow(workflow.as_str());
                self.check_names(platform, index, &draft, true).await?;
                if let Some(flow) = self.flows.get_mut(workflow.as_str()) {
                    flow.live = Some(draft);
                }
            }
            Operation::EnableWorkflow { workflow, enabled } => {
                if *enabled {
                    self.published(workflow.as_str())?;
                    known.against = self.flow(workflow.as_str())?.live.as_ref().map(fingerprint);
                } else {
                    self.flow(workflow.as_str())?;
                }
                if let Some(flow) = self.flows.get_mut(workflow.as_str()) {
                    flow.enabled = *enabled;
                }
            }
            Operation::DeleteWorkflow { workflow } => {
                let flow = self.flow(workflow.as_str())?;
                known.against = Some(delete_mark(&flow.draft, flow.live.as_ref(), flow.enabled));
                self.flows.remove(workflow.as_str());
            }
            Operation::RunWorkflow { workflow, .. } => {
                self.published(workflow.as_str())?;
                known.against = self.flow(workflow.as_str())?.live.as_ref().map(fingerprint);
            }
            _ => {}
        }
        Ok(known)
    }

    pub(super) fn add_server(&mut self, index: usize, catalogue: &str, name: &mut Option<String>) -> Checked<()> {
        let entries = &ranzip_mcp::catalog().entries;
        let entry = entries.iter().find(|e| e.id == catalogue).ok_or_else(|| {
            let known: Vec<&str> = entries.iter().map(|e| e.id.as_str()).collect();
            no(format!("there is no catalogue entry {catalogue}. They are: {}.", known.join(", ")))
        })?;
        let chosen = name.get_or_insert_with(|| entry.default_name.clone()).clone();
        if self.servers.contains(&chosen) {
            return Err(no(format!("there is already a server called {chosen}. List it as reused.")));
        }
        let (_, needed) = entry
            .to_new_server(Some(&chosen), &Default::default())
            .map_err(|why| no(format!("{why} Use needs_you, so the person adds it in Integrations.")))?;
        if !needed.is_empty() {
            self.warn(index, format!("{chosen} works only after the person signs in or gives its key."));
        }
        self.servers.insert(chosen);
        Ok(())
    }
}
