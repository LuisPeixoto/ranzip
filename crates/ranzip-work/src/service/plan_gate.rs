//! The plan holds the delegations of a build (ADR-0111): the task says who is asked, what it waits for and whether it may start, and
//! the run gets the limits of its owner. It is enforced where the delegation is planned, so no instruction can talk its way past it.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Weak;

use async_trait::async_trait;
use ranzip_core::delegation::{TaskLimits, meta};
use ranzip_core::{
    ActivityKind, ActivityStatus, DelegateRequest, DelegateTask, Execution, ExecutionId, LimitKind, NewProblem,
    PlanGate, PlanTask, Severity, TaskPlan, TaskSize, Work, WorkEventKind, WorkId, WorkStage, refusal,
};

use super::WorkService;
use crate::coordinator::LABEL;

/// The gate the planner asks, holding the service weakly: the service holds the engine, which holds the planner.
pub(crate) struct PlanKeeper(pub(crate) Weak<WorkService>);

#[async_trait]
impl PlanGate for PlanKeeper {
    async fn gate(&self, parent: &Execution, request: &DelegateRequest) -> Result<Vec<Option<TaskLimits>>, String> {
        let free = vec![None; request.tasks.len()];
        // Every run of a work carries its label, so what a member asks for is held too.
        let Some(id) = parent.request.metadata.get(LABEL) else { return Ok(free) };
        let Some(service) = self.0.upgrade() else {
            return Err("The work service is closing: nothing was delegated.".into());
        };
        let id: WorkId = id.parse().map_err(|_| "The work of this round cannot be read.".to_string())?;
        let work = service.get(id).await.map_err(|e| e.to_string())?;
        if parent.depth == 0 && (work.stage.is_design() || work.architects_are_planning()) {
            return service.own_limits(parent, &request.tasks).await.map_err(|e| e.to_string());
        }
        let Some(plan) = work.task_plan.as_ref().filter(|_| work.stage == WorkStage::Building) else {
            return Ok(free);
        };
        if parent.depth > 0 {
            return Err(refusal(
                "While a work builds its plan, only its coordinator delegates.",
                "do your own task, and say in your answer what else is needed.",
            ));
        }
        let limits = service.builder_limits(&work).await.map_err(|e| e.to_string())?;
        hold_to_plan(&work, plan, &limits, parent, &request.tasks)
    }
}

impl WorkService {
    /// In a design round each agent gets all its own steps and tool calls, as far as the round has them. The writers and the
    /// architects do one job each: a coordinator that hands over a smaller share only makes them stop halfway and be asked again.
    async fn own_limits(
        &self,
        parent: &Execution,
        tasks: &[DelegateTask],
    ) -> ranzip_core::Result<Vec<Option<TaskLimits>>> {
        let names: Vec<String> = tasks.iter().map(|t| t.agent.trim().to_string()).collect();
        let limits = self.limits_of(&names).await?;
        let steps = parent.limits.max_iterations.saturating_sub(parent.iteration);
        let tool_calls = parent.limits.max_tool_calls.saturating_sub(parent.tool_calls_requested);
        Ok(names
            .iter()
            .map(|name| {
                limits.get(name).map(|own| TaskLimits {
                    steps: Some(own.steps.min(steps)),
                    tool_calls: Some(own.tool_calls.min(tool_calls)),
                })
            })
            .collect())
    }

    /// A task whose run ended on its own steps or tool calls was too big, whatever its estimate said: it is marked, and the problem
    /// is on record. What cannot be read is said instead of passed over.
    pub(crate) async fn record_oversized(&self, work: &Work, execution: ExecutionId, round: u32) {
        if work.task_plan.is_none() || work.stage != WorkStage::Building {
            return;
        }
        let runs = match self.engine.tree(&self.tenant, execution).await {
            Ok(runs) => runs,
            Err(e) => {
                let said = format!(
                    "The runs of the round could not be read, so tasks too big for it were not looked for: {e}"
                );
                self.note(work.id, WorkEventKind::Failed, &said).await;
                return;
            }
        };
        // The last run of each task of the round is the one that counts: a later attempt may have finished it.
        let mut last: BTreeMap<String, &Execution> = BTreeMap::new();
        let mut planned: Vec<&Execution> = runs.iter().filter(|r| r.id != execution).collect();
        planned.sort_by_key(|r| r.created_at);
        for run in planned {
            if let Some(task) = run.request.metadata.get(meta::PLAN_TASK) {
                last.insert(task.clone(), run);
            }
        }
        for (task, run) in last {
            let Some(what) = run.failure.as_ref().and_then(|f| match f.limit {
                Some(LimitKind::Iterations) => Some("steps"),
                Some(LimitKind::ToolCalls) => Some("tool calls"),
                _ => None,
            }) else {
                continue;
            };
            let now = self.now();
            let text = format!("{task} ended on its limit of {what} before it was done: the task is too big.");
            let owner = run.agent.as_ref().map(|a| a.slug.to_string());
            let recorded = self
                .update(work.id, |w| {
                    let number = ranzip_core::architecture::task_number(&task);
                    let Some(activity) = w.activities.iter_mut().find(|a| Some(a.id) == number) else {
                        return Ok((false, None));
                    };
                    if activity.status == ActivityStatus::Done {
                        return Ok((false, None));
                    }
                    let again = activity.status == ActivityStatus::Failed;
                    activity.status = ActivityStatus::Failed;
                    activity.note = Some(text.clone());
                    let mut unrecorded = None;
                    if !again {
                        let problem = NewProblem {
                            text: text.clone(),
                            severity: Severity::High,
                            owner: owner.clone(),
                            cause: None,
                        };
                        unrecorded = w.record_problem(round, problem, now).err().map(|e| e.to_string());
                    }
                    // The architects split it, after a change that already waits.
                    if w.replan.is_none() {
                        w.request_split(&task, &text, now)?;
                    } else {
                        w.split_later(&task);
                    }
                    Ok((true, unrecorded))
                })
                .await;
            match recorded {
                Ok((_, (true, unrecorded))) => {
                    self.note(work.id, WorkEventKind::Activities, &text).await;
                    if let Some(why) = unrecorded {
                        let said = format!("Its problem could not be put on record: {why}");
                        self.note(work.id, WorkEventKind::Failed, &said).await;
                    }
                }
                // The board follows at the end of the round.
                Ok((_, (false, _))) => {}
                Err(e) => {
                    let said = format!("That {task} was too big could not be recorded: {e}");
                    self.note(work.id, WorkEventKind::Failed, &said).await;
                }
            }
        }
        self.keep_before(work.id).await;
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
        // The name the planner will run: what is around it does not make it another agent.
        let agent = task.agent.trim();
        let Some(id) = task.plan_task.as_deref() else {
            let owned: Vec<&PlanTask> = plan.tasks.iter().filter(|t| t.owner == agent).collect();
            if owned.is_empty() {
                let writes = work.envelope.crew.get(agent).is_some_and(|a| a.iter().any(|a| a.starts_with("write:")));
                if writes {
                    return Err(refusal(
                        &format!("{agent} may change files and owns no task of the plan."),
                        "give the change to the owner of its task, with plan_task.",
                    ));
                }
                given.push(None);
                continue;
            }
            // Checking what others made is no task of the plan, unless one of its own waits for the person: a review restricts
            // nothing, so it would build what they have not approved.
            let held = |t: &&PlanTask| !is_done(work, &t.id) && frozen.contains(&t.id);
            if task.kind == Some(ActivityKind::Review) && !owned.iter().any(held) {
                given.push(None);
                continue;
            }
            let ids: Vec<&str> = owned.iter().map(|t| t.id.as_str()).collect();
            return Err(refusal(
                &format!("{agent} owns tasks of the plan ({}).", ids.join(", ")),
                "say which one this delegation does, with plan_task.",
            ));
        };
        let Some(planned) = plan.task(id) else {
            return Err(refusal(&format!("The plan has no task {id}."), "delegate the tasks listed under PLAN."));
        };
        if planned.owner != agent {
            return Err(refusal(
                &format!("{id} is owned by {}, not by {agent}.", planned.owner),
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

/// Whether a task of the plan is built.
fn is_done(work: &Work, id: &str) -> bool {
    let number = ranzip_core::architecture::task_number(id);
    work.activities.iter().any(|a| Some(a.id) == number && a.status == ActivityStatus::Done)
}

/// The first task this one waits for that is not done.
fn waiting_for(work: &Work, task: &PlanTask) -> Option<String> {
    task.depends_on.iter().find(|d| !is_done(work, d)).cloned()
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
