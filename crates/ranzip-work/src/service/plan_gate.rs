//! The plan holds the delegations of a build (ADR-0111): the task says who is asked, what it waits for and whether it may start, and
//! the run gets the limits of its owner. It is enforced where the delegation is planned, so no instruction can talk its way past it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Weak;

use async_trait::async_trait;
use ranzip_core::delegation::TaskLimits;
use ranzip_core::{
    ActivityStatus, DelegateRequest, DelegateTask, Execution, PlanGate, PlanTask, TaskPlan, TaskSize, Work, WorkId,
    WorkStage, refusal,
};

use super::WorkService;
use crate::coordinator::LABEL;

/// The gate the planner asks, holding the service weakly: the service holds the engine, which holds the planner.
pub(crate) struct PlanKeeper(pub(crate) Weak<WorkService>);

#[async_trait]
impl PlanGate for PlanKeeper {
    async fn gate(&self, parent: &Execution, request: &DelegateRequest) -> Result<Vec<Option<TaskLimits>>, String> {
        let free = vec![None; request.tasks.len()];
        // Only what the coordinator of a work asks is part of its plan.
        let Some(id) = parent.request.metadata.get(LABEL).filter(|_| parent.depth == 0) else { return Ok(free) };
        let Some(service) = self.0.upgrade() else {
            return Err("The work service is closing: nothing was delegated.".into());
        };
        let id: WorkId = id.parse().map_err(|_| "The work of this round cannot be read.".to_string())?;
        let work = service.get(id).await.map_err(|e| e.to_string())?;
        let Some(plan) = work.task_plan.as_ref().filter(|_| work.stage == WorkStage::Building) else {
            return Ok(free);
        };
        let limits = service.builder_limits(&work).await.map_err(|e| e.to_string())?;
        hold_to_plan(&work, plan, &limits, parent, &request.tasks)
    }
}

/// The limits each task of a delegation gets, or why the call is refused.
pub(crate) fn hold_to_plan(
    work: &Work,
    plan: &TaskPlan,
    limits: &BTreeMap<String, TaskSize>,
    parent: &Execution,
    tasks: &[DelegateTask],
) -> Result<Vec<Option<TaskLimits>>, String> {
    let frozen = work.frozen_tasks();
    let mut asked = BTreeSet::new();
    let mut given = Vec::with_capacity(tasks.len());
    for task in tasks {
        let Some(id) = task.plan_task.as_deref() else {
            let owned: Vec<&str> = plan.tasks.iter().filter(|t| t.owner == task.agent).map(|t| t.id.as_str()).collect();
            if owned.is_empty() {
                // Who owns nothing reviews or looks: that is not a task of the plan.
                given.push(None);
                continue;
            }
            return Err(refusal(
                &format!("{} owns tasks of the plan ({}).", task.agent, owned.join(", ")),
                "say which one this delegation does, with plan_task.",
            ));
        };
        let Some(planned) = plan.task(id) else {
            return Err(refusal(&format!("The plan has no task {id}."), "delegate the tasks listed under PLAN."));
        };
        if planned.owner != task.agent {
            return Err(refusal(
                &format!("{id} is owned by {}, not by {}.", planned.owner, task.agent),
                &format!("ask {}.", planned.owner),
            ));
        }
        if frozen.contains(id) {
            return Err(refusal(
                &format!("{id} waits for the person to approve a change of the plan."),
                "do a task the change does not touch.",
            ));
        }
        if !asked.insert(id) {
            return Err(refusal(&format!("{id} is asked twice in one call."), "ask it once."));
        }
        if let Some(waiting) = waiting_for(work, planned) {
            return Err(refusal(
                &format!("{id} waits for {waiting}, which is not done."),
                "delegate that first, or mark it done with work.progress when it is.",
            ));
        }
        given.push(Some(room_for(planned, limits, parent)?));
    }
    Ok(given)
}

/// The first task this one waits for that is not done.
fn waiting_for(work: &Work, task: &PlanTask) -> Option<String> {
    let done = |id: &str| {
        let number = ranzip_core::architecture::task_number(id);
        work.activities.iter().any(|a| Some(a.id) == number && a.status == ActivityStatus::Done)
    };
    task.depends_on.iter().find(|d| !done(d)).cloned()
}

/// The steps and tool calls of the run that does a task: all its owner may take, as far as the round has them. A round that cannot
/// hold the task does not start it.
fn room_for(task: &PlanTask, limits: &BTreeMap<String, TaskSize>, parent: &Execution) -> Result<TaskLimits, String> {
    let size = task.size();
    let owner = limits.get(&task.owner).copied().unwrap_or(size);
    let steps = owner.steps.min(parent.limits.max_iterations.saturating_sub(parent.iteration));
    let tool_calls = owner.tool_calls.min(parent.limits.max_tool_calls.saturating_sub(parent.tool_calls_requested));
    if steps < size.steps || tool_calls < size.tool_calls {
        return Err(refusal(
            &format!(
                "{} takes {} steps and {} tool calls, and this round has {steps} and {tool_calls} left for it.",
                task.id, size.steps, size.tool_calls
            ),
            "end your turn: the next round has them.",
        ));
    }
    Ok(TaskLimits { steps: Some(steps), tool_calls: Some(tool_calls) })
}
