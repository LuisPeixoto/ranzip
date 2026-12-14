//! What the architecture stage is checked against (ADR-0111): the agents of the build and their limits, who of the architects ran and
//! what each read. All of it comes from the records, never from what a model says.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Component, Path};

use ranzip_core::architecture::CHIEF_ARCHITECT;
use ranzip_core::repository::ToolCallRecord;
use ranzip_core::{
    AgentSlug, ExecutionState, PlanTask, Result, TaskPlan, TaskSize, ToolCallStatus, Work, WorkEventKind, WorkFilter,
    WorkId, WorkStage, WorkStatus,
};

use super::WorkService;
use crate::architecture::{Activity, Architecture, Expected, check_architecture, read_architecture};
use crate::design::{self as documents, Documents};

/// The tool whose calls count as having read a file.
const READ_TOOL: &str = "workspace.read";

impl WorkService {
    /// Show the tasks of the plan of a work that is being built on its board, and keep the two in step. A board that cannot be
    /// written does not stop the work: what went wrong is said on its record.
    pub(crate) async fn sync_board(&self, id: WorkId) {
        let Some(board) = self.board.lock().clone() else { return };
        let _one_at_a_time = self.mirroring.lock().await;
        let Ok(work) = self.get(id).await else { return };
        if work.task_plan.is_none() || work.stage != WorkStage::Building {
            return;
        }
        match board.mirror(&work).await {
            Ok((project, map)) => {
                self.stale_boards.lock().remove(&id);
                let behind =
                    work.project.as_ref() != Some(&project) || work.task_plan.as_ref().is_some_and(|p| p.board != map);
                if !behind {
                    return;
                }
                let kept = self
                    .update(id, |w| {
                        w.project = Some(project.clone());
                        if let Some(plan) = &mut w.task_plan {
                            plan.board.clone_from(&map);
                        }
                        Ok(())
                    })
                    .await;
                match kept {
                    Ok(_) => {
                        let said = format!("The tasks of the plan are on the board of {project}.");
                        self.note(id, WorkEventKind::Activities, &said).await;
                    }
                    Err(e) => tracing::warn!(work = %id, "the board of the work could not be written down: {e}"),
                }
            }
            Err(e) => {
                tracing::warn!(work = %id, "the plan could not be put on the board: {e}");
                // Said once; tried again until it works.
                if self.stale_boards.lock().insert(id) {
                    let said =
                        format!("The tasks of the plan could not be put on the board, and it is tried again: {e}");
                    self.note(id, WorkEventKind::Failed, &said).await;
                }
            }
        }
    }

    /// Bring in step the boards that a failed write left behind, and, once after the program starts, those of the works that are
    /// not running: a board nobody would otherwise write again keeps its tasks held.
    pub(crate) async fn retry_boards(&self) {
        if self.board.lock().is_none() {
            return;
        }
        let mut behind: Vec<WorkId> = self.stale_boards.lock().iter().copied().collect();
        if !self.boards_checked.swap(true, std::sync::atomic::Ordering::Relaxed) {
            match self.store.works(&self.tenant, &WorkFilter::default()).await {
                Ok(works) => behind.extend(
                    works.iter().filter(|w| w.task_plan.is_some() && w.status != WorkStatus::Running).map(|w| w.id),
                ),
                Err(e) => tracing::warn!("the boards of the work could not be looked at: {e}"),
            }
        }
        for id in behind {
            self.sync_board(id).await;
        }
    }

    /// The agents of the build of a work: before Start those of the envelope proposed, afterwards those in force.
    pub(crate) fn builders(work: &Work) -> Vec<String> {
        match (&work.build, work.stage.is_design()) {
            (Some(build), true) => build.envelope.agents.clone(),
            _ => work.envelope.agents.clone(),
        }
    }

    /// The limits of each builder.
    pub(crate) async fn builder_limits(&self, work: &Work) -> Result<BTreeMap<String, TaskSize>> {
        self.limits_of(&Self::builders(work)).await
    }

    /// The limits of each of these agents, from the version in use: the most one run of it may take.
    pub(crate) async fn limits_of(&self, names: &[String]) -> Result<BTreeMap<String, TaskSize>> {
        let Some(store) = self.agents.lock().clone() else { return Ok(BTreeMap::new()) };
        let most = self.settings.lock().max_iterations.clamp(1, 1000);
        let mut limits = BTreeMap::new();
        for name in names {
            let Ok(slug) = AgentSlug::new(name) else { continue };
            let Some(agent) = store.agent_by_slug(&self.tenant, &slug).await? else { continue };
            let versions = store.versions(&self.tenant, agent.id).await?;
            let Some(version) = versions.iter().find(|v| v.version == agent.current_version) else { continue };
            let size = TaskSize {
                steps: version.spec.limits.max_iterations.min(most),
                tool_calls: version.spec.limits.max_tool_calls,
            };
            limits.insert(name.clone(), size);
        }
        Ok(limits)
    }

    /// Of the tasks `reported` as newly done, those a run of their owner did: it was asked for that task since the plan last
    /// touched it, ended well, and left its work in the copy.
    pub(crate) async fn built_by_owners(
        &self,
        work: &Work,
        reported: &[ranzip_core::Activity],
    ) -> Result<BTreeSet<String>> {
        let mut built = BTreeSet::new();
        let Some(plan) = work.task_plan.as_ref().filter(|_| work.stage == ranzip_core::WorkStage::Building) else {
            return Ok(built);
        };
        let finishes = |id: &str| {
            let number = ranzip_core::architecture::task_number(id);
            let is = |a: &ranzip_core::Activity, done: bool| {
                Some(a.id) == number && (a.status == ranzip_core::ActivityStatus::Done) == done
            };
            reported.iter().any(|a| is(a, true)) && !work.activities.iter().any(|a| is(a, true))
        };
        let mut wanted: Vec<&PlanTask> = plan.tasks.iter().filter(|t| finishes(&t.id)).collect();
        for round in work.rounds.iter().rev() {
            if wanted.is_empty() {
                break;
            }
            let Some(execution) = round.execution else { continue };
            for run in self.engine.tree(&self.tenant, execution).await? {
                let Some(id) = run.request.metadata.get(ranzip_core::delegation::meta::PLAN_TASK) else { continue };
                let Some(at) = wanted.iter().position(|t| &t.id == id) else { continue };
                let task = wanted[at];
                let owner = run.agent.as_ref().is_some_and(|a| a.slug.to_string() == task.owner);
                if !owner || run.state != ExecutionState::Completed || run.created_at < work.task_since(id) {
                    continue;
                }
                let calls = self.engine.detail(&self.tenant, run.id).await?.tool_calls;
                if self.left_its_work(work, task, &calls) {
                    built.insert(wanted.swap_remove(at).id.clone());
                }
            }
        }
        Ok(built)
    }

    /// Whether a run that ended well did its task, and did not only say what it would do. An owner that may change files wrote
    /// one, or ran a command that succeeded and left every file the task names there. Files that are there already show nothing
    /// by themselves: a command of another run can leave them.
    fn left_its_work(&self, work: &Work, task: &PlanTask, calls: &[ToolCallRecord]) -> bool {
        let access = work.envelope.crew.get(&task.owner).unwrap_or(&work.envelope.access);
        let ran = |tools: &[&str]| {
            calls.iter().any(|c| c.status == ToolCallStatus::Succeeded && tools.contains(&c.tool.as_str()))
        };
        if !access.iter().any(|a| a.starts_with("write:")) || ran(&["workspace.write", "workspace.edit"]) {
            return true;
        }
        // A command that ends in an error answers the run all the same: only its exit says it did something.
        let worked = calls.iter().any(|c| {
            c.status == ToolCallStatus::Succeeded
                && c.tool == "exec.run"
                && c.result.as_ref().and_then(|r| r.get("exit_code")).and_then(serde_json::Value::as_i64) == Some(0)
        });
        if !worked {
            return false;
        }
        let root = self.workspace_dir(work);
        task.files.iter().all(|file| {
            let inside = Path::new(file).components().all(|c| matches!(c, Component::Normal(_)));
            inside && std::fs::symlink_metadata(root.join(file)).is_ok_and(|m| m.file_type().is_file())
        })
    }

    /// Who ran in the rounds of a work and which files each read, from the record of the runs.
    async fn architects_activity(&self, work: &Work) -> Result<Activity> {
        let mut activity = Activity::default();
        let changed = work.revisions.last().map(|r| r.at).max(work.replan.as_ref().map(|r| r.at));
        for round in &work.rounds {
            let Some(execution) = round.execution else { continue };
            let since_change = changed.is_none_or(|at| round.started_at >= at);
            for run in self.engine.tree(&self.tenant, execution).await? {
                let Some(agent) = run.agent.as_ref().map(|a| a.slug.to_string()) else { continue };
                if !work.architects.contains(&agent) {
                    continue;
                }
                for call in self.engine.detail(&self.tenant, run.id).await?.tool_calls {
                    if call.tool != READ_TOOL || call.status != ToolCallStatus::Succeeded {
                        continue;
                    }
                    if let Some(path) = call.arguments.get("path").and_then(|p| p.as_str()) {
                        let path = path.trim_start_matches("./").to_string();
                        activity.read.entry(agent.clone()).or_default().insert(path);
                    }
                }
                if since_change {
                    activity.ran_since_change.insert(agent.clone());
                }
                activity.ran.insert(agent);
            }
        }
        Ok(activity)
    }

    /// The files the decisions name that are plain files of the copy.
    fn files_named(&self, work: &Work, docs: &Documents) -> BTreeSet<String> {
        let root = self.workspace_dir(work);
        let (architecture, _, _) = read_architecture(&docs.architecture);
        architecture
            .decisions
            .iter()
            .flat_map(|d| d.based_on.iter())
            .filter(|path| {
                let inside = Path::new(path).components().all(|c| matches!(c, Component::Normal(_)));
                inside && std::fs::symlink_metadata(root.join(path)).is_ok_and(|m| m.file_type().is_file())
            })
            .cloned()
            .collect()
    }

    /// Check what the architects wrote against the approved requirements and the builders: the plan it makes, or what is wrong.
    pub(crate) async fn checked_plan(
        &self,
        work: &Work,
        docs: &Documents,
    ) -> Result<std::result::Result<(TaskPlan, Architecture), Vec<String>>> {
        let criteria: BTreeSet<String> =
            docs.requirements.as_deref().map(documents::criteria_ids).unwrap_or_default().into_iter().collect();
        let builders: BTreeSet<String> = Self::builders(work).into_iter().collect();
        let limits = self.builder_limits(work).await?;
        let activity = self.architects_activity(work).await?;
        let files = self.files_named(work, docs);
        let built = work.built_tasks();
        let mut checked = check_architecture(
            &docs.architecture,
            &Expected {
                architects: &work.architects,
                criteria: &criteria,
                builders: &builders,
                limits: &limits,
                built: &built,
                activity: &activity,
                files: &files,
            },
        );
        // A builder whose limits are not known cannot have its tasks sized; a plan is never accepted unmeasured.
        let unknown: Vec<String> = builders.iter().filter(|b| !limits.contains_key(*b)).cloned().collect();
        let review_required =
            work.build.as_ref().is_some_and(|b| b.envelope.access.iter().any(|a| a == ranzip_core::REVIEW_ACCESS));
        let mut more = Vec::new();
        // A change nobody of the architects looked at is not designed: the chief has to have run since it was asked.
        if (!work.revisions.is_empty() || work.replan.is_some()) && !activity.ran_since_change.contains(CHIEF_ARCHITECT)
        {
            more.push("The chief-architect has not run since the last change was asked: delegate to it.".into());
        }
        if !unknown.is_empty() {
            more.push(format!("The limits of {} are not known: they are not agents you have.", unknown.join(", ")));
        }
        if let Ok((plan, _)) = &checked
            && review_required
            && builders.iter().all(|b| plan.tasks.iter().any(|t| &t.owner == b))
        {
            more.push(
                "Every builder owns a task, so nobody is left to review what was built: give one of them no task."
                    .into(),
            );
        }
        if !more.is_empty() {
            let mut problems = checked.err().unwrap_or_default();
            problems.extend(more);
            checked = Err(problems);
        }
        Ok(checked)
    }
}
