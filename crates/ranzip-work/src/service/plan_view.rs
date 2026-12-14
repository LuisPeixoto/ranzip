//! What a person reads about a plan before they approve it or a change to it: who may reach what, how big it is and what it is
//! expected to cost. All of it comes from the record of the work and of its runs.

use std::collections::{BTreeMap, BTreeSet};

use ranzip_core::{Envelope, PlanDiff, PlanTask, Result, TaskPlan, Timestamp, Work};
use serde::Serialize;

use super::WorkService;

/// How big a set of tasks is and what it is expected to cost.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PlanCost {
    /// Steps the tasks are expected to take.
    pub steps: u32,
    /// Tool calls they are expected to make.
    pub tool_calls: u32,
    /// Those steps at what a step of this work has cost so far, in millionths. `None` when its models have no known price: unknown,
    /// not free.
    pub cost_micros: Option<u64>,
}

/// A change asked for after Start, as the person is shown it.
#[derive(Clone, Debug, Serialize)]
pub struct ChangeView {
    /// What was asked.
    pub request: String,
    /// Who asked.
    pub by: String,
    /// When.
    pub at: Timestamp,
    /// The task Ranzip asked to split, when it asked.
    pub split_of: Option<String>,
    /// What an approval must name. `None` while the architects are planning it.
    pub hash: Option<String>,
    /// Which tasks are new, changed, gone and touched.
    pub diff: PlanDiff,
    /// The tasks of the new plan the change touches, as they would be.
    pub tasks: Vec<PlanTask>,
    /// What those tasks take and cost.
    pub cost: PlanCost,
    /// What the envelope of the work has left, in millionths.
    pub left_micros: u64,
}

/// What each owner of a task may reach inside an envelope: its own share of the crew when one was set, else what the envelope grants.
pub(super) fn access_of(envelope: &Envelope, tasks: &[PlanTask]) -> BTreeMap<String, Vec<String>> {
    tasks
        .iter()
        .map(|t| t.owner.clone())
        .collect::<BTreeSet<_>>()
        .into_iter()
        .map(|owner| {
            let access = envelope.crew.get(&owner).unwrap_or(&envelope.access).clone();
            (owner, access)
        })
        .collect()
}

fn cost_of(tasks: &[PlanTask], step_price: Option<u64>) -> PlanCost {
    let (steps, tool_calls) = tasks.iter().fold((0u32, 0u32), |(steps, calls), task| {
        let size = task.size();
        (steps.saturating_add(size.steps), calls.saturating_add(size.tool_calls))
    });
    PlanCost { steps, tool_calls, cost_micros: step_price.map(|price| price.saturating_mul(u64::from(steps))) }
}

impl WorkService {
    /// What one step of this work has cost so far, over every run of its rounds. `None` when nothing that has a price ran.
    async fn step_price(&self, work: &Work) -> Result<Option<u64>> {
        let (mut cost, mut steps) = (0u64, 0u64);
        for round in &work.rounds {
            let Some(execution) = round.execution else { continue };
            for run in self.engine.tree(&self.tenant, execution).await? {
                cost = cost.saturating_add(run.usage.cost_micros);
                steps = steps.saturating_add(u64::from(run.iteration));
            }
        }
        Ok((cost > 0 && steps > 0).then(|| cost / steps))
    }

    /// The size and expected cost of the whole plan.
    pub(super) async fn plan_cost(&self, work: &Work) -> Result<Option<PlanCost>> {
        let Some(plan) = &work.task_plan else { return Ok(None) };
        Ok(Some(cost_of(&plan.tasks, self.step_price(work).await?)))
    }

    /// The change that waits, with the tasks it touches as they would be.
    pub(super) async fn change_view(&self, work: &Work) -> Result<Option<ChangeView>> {
        let Some(change) = &work.replan else { return Ok(None) };
        let diff = work.replan_diff().unwrap_or_default();
        let proposed: Option<&TaskPlan> = change.proposed.as_ref();
        let tasks: Vec<PlanTask> = proposed
            .map(|plan| plan.tasks.iter().filter(|t| diff.affected.contains(&t.id)).cloned().collect())
            .unwrap_or_default();
        let cost = cost_of(&tasks, self.step_price(work).await?);
        Ok(Some(ChangeView {
            request: change.request.clone(),
            by: change.by.clone(),
            at: change.at,
            split_of: change.split_of.clone(),
            hash: change.hash.clone(),
            diff,
            tasks,
            cost,
            left_micros: work.remaining().cost_micros,
        }))
    }
}
