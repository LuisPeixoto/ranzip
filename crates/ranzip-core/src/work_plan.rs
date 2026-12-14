//! The plan of a piece of work: setting it, changing it before the build, and replanning after Start (ADR-0111, ADR-0112).

use std::collections::{BTreeMap, BTreeSet};

use crate::access_request::claims_to_be_an_agent;
use crate::architecture::{PlanChange, PlanDiff, PlanTask, TaskPlan, diff_plans_keeping, only_splits};
use crate::design::{MAX_REVISION, MAX_REVISIONS, Revision, WorkStage};
use crate::error::Result;
use crate::time::Timestamp;
use crate::work::{Activity, ActivityStatus, Work, invalid};

/// Who is recorded when Ranzip itself asks for a task to be split.
const RANZIP: &str = "ranzip";

fn words(what: &str, value: &str) -> Result<String> {
    let value = crate::redact::redact_text(value.trim());
    if value.is_empty() || value.chars().count() > MAX_REVISION {
        return invalid(format!("{what} has 1 to {MAX_REVISION} characters."));
    }
    if value.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return invalid(format!("{what} has a control character."));
    }
    Ok(value)
}

fn person(by: &str, automatic: bool, what: &str) -> Result<String> {
    let by = by.trim();
    if automatic || by.is_empty() || by.chars().count() > 100 || claims_to_be_an_agent(by) || by == RANZIP {
        return invalid(format!("Only a person {what}."));
    }
    Ok(by.to_string())
}

impl Work {
    /// Keep the plan the architects wrote, once its checks passed. Before the build only: afterwards a plan changes by replanning.
    pub fn set_plan(&mut self, plan: TaskPlan, now: Timestamp) -> Result<()> {
        if !matches!(self.stage, WorkStage::Architecture | WorkStage::AwaitingApproval) {
            return invalid("The plan is written by the architects, before the build.");
        }
        self.task_plan = Some(plan);
        self.updated_at = now;
        Ok(())
    }

    /// Record a change to the plan only (who does what, in what order), asked while reviewing: the requirements and screens stay as
    /// they are, and the work goes back to the architects.
    pub fn revise_plan(&mut self, request: &str, by: &str, now: Timestamp) -> Result<()> {
        if !matches!(self.stage, WorkStage::AwaitingApproval | WorkStage::Architecture) || self.architects.is_empty() {
            return invalid("There is no plan under review to change.");
        }
        let by = person(by, false, "asks for a change to what they review")?;
        let request = words("The change", request)?;
        if self.revisions.len() >= MAX_REVISIONS {
            return invalid(format!("A piece of work takes at most {MAX_REVISIONS} changes before the build."));
        }
        self.revisions.push(Revision { at: now, by, request, plan_only: true });
        self.previous_plan = self.task_plan.clone();
        self.back_to_the_architects(now);
        Ok(())
    }

    /// Ranzip's own check found the architecture wrong after a round: it goes back to the architects, with what was found.
    pub fn send_back_to_architects(&mut self, why: &str, now: Timestamp) -> Result<()> {
        if self.stage != WorkStage::AwaitingApproval || self.architects.is_empty() {
            return invalid("There is no architecture under review to send back.");
        }
        let request = words("Why", why)?;
        if self.revisions.len() >= MAX_REVISIONS {
            return invalid(format!("A piece of work takes at most {MAX_REVISIONS} changes before the build."));
        }
        self.revisions.push(Revision { at: now, by: RANZIP.into(), request, plan_only: true });
        self.back_to_the_architects(now);
        Ok(())
    }

    fn back_to_the_architects(&mut self, now: Timestamp) {
        self.stage = WorkStage::Architecture;
        self.architecture_done = false;
        self.review = None;
        self.updated_at = now;
    }

    fn may_replan(&self) -> Result<&TaskPlan> {
        if self.stage != WorkStage::Building {
            return invalid("Before the build the plan is changed on the review.");
        }
        if self.replan.is_some() {
            return invalid("A change to the plan is already waiting: approve it or drop it first.");
        }
        match &self.task_plan {
            Some(plan) => Ok(plan),
            None => invalid("This piece of work has no plan of tasks to change."),
        }
    }

    /// The person asks for a change after Start: the architects plan it, and only the tasks it affects wait.
    pub fn request_replan(&mut self, request: &str, by: &str, automatic: bool, now: Timestamp) -> Result<()> {
        let base_hash = self.may_replan()?.hash();
        let by = person(by, automatic, "changes what is being built")?;
        let request = words("The change", request)?;
        self.replan = Some(PlanChange {
            request,
            by,
            at: now,
            base_hash,
            proposed: None,
            hash: None,
            split_of: None,
            before: Default::default(),
            then_split: Vec::new(),
        });
        self.updated_at = now;
        Ok(())
    }

    /// Ranzip asks the architects to split a task that was too big for its owner.
    pub fn request_split(&mut self, task: &str, why: &str, now: Timestamp) -> Result<()> {
        let plan = self.may_replan()?;
        if plan.task(task).is_none() {
            return invalid(format!("The plan has no task {task}."));
        }
        let base_hash = plan.hash();
        let request = words("Why", &format!("Split {task}: {why}"))?;
        self.replan = Some(PlanChange {
            request,
            by: RANZIP.into(),
            at: now,
            base_hash,
            proposed: None,
            hash: None,
            split_of: Some(task.to_string()),
            before: Default::default(),
            then_split: Vec::new(),
        });
        self.updated_at = now;
        Ok(())
    }

    /// Whether the architects are planning a change: the next round is theirs.
    pub fn is_replanning(&self) -> bool {
        self.replan.as_ref().is_some_and(|r| r.proposed.is_none())
    }

    /// Whether the round that is running is the architects' for a change. One that was already building when the change was asked
    /// is not.
    pub fn architects_are_planning(&self) -> bool {
        let Some(change) = self.replan.as_ref().filter(|r| r.proposed.is_none()) else { return false };
        self.running_round().is_some_and(|round| round.started_at >= change.at)
    }

    /// A task was too big while another change waited: its split is asked once that change is settled.
    pub fn split_later(&mut self, task: &str) {
        if let Some(change) = &mut self.replan
            && change.split_of.as_deref() != Some(task)
            && !change.then_split.iter().any(|t| t == task)
        {
            change.then_split.push(task.to_string());
        }
    }

    /// Ask for the next split that waited, for a task the plan still has and that is still failed.
    fn split_next(&mut self, waiting: Vec<String>, now: Timestamp) -> Result<()> {
        let mut waiting = waiting.into_iter().filter(|id| {
            let number = crate::architecture::task_number(id);
            self.task_plan.as_ref().is_some_and(|p| p.task(id).is_some())
                && self.activities.iter().any(|a| Some(a.id) == number && a.status == ActivityStatus::Failed)
        });
        let Some(task) = waiting.next() else { return Ok(()) };
        let rest: Vec<String> = waiting.collect();
        self.request_split(&task, "it ended on its limit while another change waited.", now)?;
        if let Some(change) = &mut self.replan {
            change.then_split = rest;
        }
        Ok(())
    }

    /// Keep the plan the architects wrote for the change. A split that does the same work, with the decisions and contracts as they
    /// were (`prose_unchanged`), goes in force at once; anything else waits for the person, under `hash`. Returns what changes, and
    /// whether it is in force.
    pub fn propose_replan(
        &mut self,
        proposed: TaskPlan,
        hash: &str,
        prose_unchanged: bool,
        now: Timestamp,
    ) -> Result<(PlanDiff, bool)> {
        let Some(replan) = self.replan.as_ref() else { return invalid("No change to the plan was asked for.") };
        let Some(current) = self.task_plan.as_ref() else { return invalid("This piece of work has no plan of tasks.") };
        let done = self.done_tasks();
        let diff = diff_plans_keeping(current, &proposed, &done);
        if let Some(done) = diff.removed.iter().chain(&diff.changed).find(|id| done.contains(*id)) {
            // What was built stays; a change to it is a task of its own, so the record says what happened.
            return invalid(format!("{done} is already done: keep it as it was and add a new task for the change."));
        }
        // A contract a done task built may change, when a task still to be done builds the change.
        let names =
            |task: &PlanTask, contract: &String| task.provides.contains(contract) || task.uses.contains(contract);
        if let Some(contract) = proposed.contracts.iter().find_map(|(contract, hash)| {
            let changed = current.contracts.get(contract) != Some(hash);
            let built = current.tasks.iter().any(|t| done.contains(&t.id) && names(t, contract));
            let taken = proposed.tasks.iter().any(|t| !done.contains(&t.id) && names(t, contract));
            (changed && built && !taken).then_some(contract)
        }) {
            return invalid(format!(
                "{contract} changes, and only tasks already done use it: add a task that uses {contract} and builds the change."
            ));
        }
        if diff.is_empty() {
            return invalid("The plan says the same as before: change the tasks or contracts the request is about.");
        }
        if prose_unchanged && replan.split_of.as_deref().is_some_and(|task| only_splits(current, &proposed, task)) {
            let waiting = replan.then_split.clone();
            self.put_in_force(proposed, now)?;
            self.split_next(waiting, now)?;
            return Ok((diff, true));
        }
        if let Some(replan) = self.replan.as_mut() {
            replan.proposed = Some(proposed);
            replan.hash = Some(hash.to_string());
        }
        self.updated_at = now;
        Ok((diff, false))
    }

    /// The tasks of the plan that are built, as the plan has them.
    pub fn built_tasks(&self) -> Vec<crate::architecture::PlanTask> {
        let done = self.done_tasks();
        self.task_plan.iter().flat_map(|p| &p.tasks).filter(|t| done.contains(&t.id)).cloned().collect()
    }

    /// The ids of the tasks of the plan that are built.
    fn done_tasks(&self) -> BTreeSet<String> {
        let done = self.task_activities().iter().filter(|a| a.status == ActivityStatus::Done);
        done.map(|a| format!("T{}", a.id)).collect()
    }

    /// Where the tasks of the plan stand: the activity with a task's number is that task. Before the build there is nothing to say,
    /// as the activities are then the coordinator's own notes of the design.
    pub fn task_activities(&self) -> &[Activity] {
        match self.stage {
            WorkStage::Building => &self.activities,
            _ => &[],
        }
    }

    /// What the proposed change touches.
    pub fn replan_diff(&self) -> Option<PlanDiff> {
        let proposed = self.replan.as_ref()?.proposed.as_ref()?;
        Some(diff_plans_keeping(self.task_plan.as_ref()?, proposed, &self.done_tasks()))
    }

    /// The tasks that wait while the person looks at a change: the ones it touches or takes away. The others go on.
    pub fn frozen_tasks(&self) -> BTreeSet<String> {
        self.replan_diff().map(|d| d.affected.into_iter().chain(d.removed).collect()).unwrap_or_default()
    }

    /// The tasks of the plan that are not built yet: what a hand-over still waits for.
    pub fn unbuilt_tasks(&self) -> Vec<String> {
        let Some(plan) = &self.task_plan else { return Vec::new() };
        let done = self.done_tasks();
        plan.tasks.iter().filter(|t| !done.contains(&t.id)).map(|t| t.id.clone()).collect()
    }

    /// Since when a run counts as having done a task: Start, or the change to the plan that last touched it.
    pub fn task_since(&self, task: &str) -> Timestamp {
        let changed = self.task_plan.as_ref().and_then(|p| p.since.get(task).copied());
        changed.unwrap_or(self.approved_at)
    }

    /// What the coordinator reports while it builds a plan: where each task stands, and a line about it. The tasks are the ones the
    /// person approved, so nothing is added, removed, renamed or given to someone else, and a task becomes done only when it is
    /// among `built`, the ones whose owner's run did them. Without a plan the list is the coordinator's own.
    pub fn report_progress(
        &mut self,
        activities: Vec<Activity>,
        built: &BTreeSet<String>,
        now: Timestamp,
    ) -> Result<()> {
        if self.task_plan.is_none() || self.stage != WorkStage::Building {
            return self.set_activities(activities, now);
        }
        let frozen = self.frozen_tasks();
        let mut next = self.activities.clone();
        let mut finished = Vec::new();
        for reported in activities {
            let id = format!("T{}", reported.id);
            let Some(current) = next.iter_mut().find(|a| a.id == reported.id) else {
                return invalid(format!(
                    "The plan has no task {id}. The tasks are those the person approved: report where those stand."
                ));
            };
            let started = matches!(reported.status, ActivityStatus::Doing | ActivityStatus::Done);
            if current.status != reported.status && started && frozen.contains(&id) {
                return invalid(format!("{id} waits for the person to approve a change of the plan."));
            }
            if reported.status == ActivityStatus::Done && current.status != ActivityStatus::Done {
                finished.push(reported.id);
            }
            current.status = reported.status;
            current.note = reported.note;
        }
        let done: BTreeSet<u32> = next.iter().filter(|a| a.status == ActivityStatus::Done).map(|a| a.id).collect();
        for activity in next.iter().filter(|a| finished.contains(&a.id)) {
            if let Some(waiting) = activity.depends_on.iter().find(|d| !done.contains(*d)) {
                return invalid(format!("T{} waits for T{waiting}, which is not done.", activity.id));
            }
        }
        let owners = self.task_plan.iter().flat_map(|p| &p.tasks);
        let owners: BTreeMap<&str, &str> = owners.map(|t| (t.id.as_str(), t.owner.as_str())).collect();
        for number in &finished {
            let id = format!("T{number}");
            if !built.contains(&id) {
                let owner = owners.get(id.as_str()).copied().unwrap_or("its owner");
                return invalid(crate::policy::refusal(
                    &format!("{id} is done when {owner} has done it, and no run of theirs has"),
                    &format!(
                        "delegate it to {owner} with plan_task, and mark it done when that run has written its files."
                    ),
                ));
            }
        }
        self.set_activities(next, now)
    }

    /// The person approves the change they were shown.
    pub fn approve_replan(&mut self, hash: &str, by: &str, automatic: bool, now: Timestamp) -> Result<PlanDiff> {
        person(by, automatic, "approves a change to the plan")?;
        let Some(replan) = self.replan.as_ref() else { return invalid("No change to the plan is waiting.") };
        if replan.hash.as_deref() != Some(hash) {
            return invalid("That is not the change that is waiting now: look at it again.");
        }
        let (Some(proposed), Some(current)) = (replan.proposed.clone(), self.task_plan.as_ref()) else {
            return invalid("The architects have not finished planning the change.");
        };
        let diff = diff_plans_keeping(current, &proposed, &self.done_tasks());
        let waiting = replan.then_split.clone();
        self.put_in_force(proposed, now)?;
        self.split_next(waiting, now)?;
        Ok(diff)
    }

    /// Drop a change that was asked for: the plan stays as it was. A person's act.
    pub fn drop_replan(&mut self, by: &str, automatic: bool, now: Timestamp) -> Result<()> {
        person(by, automatic, "drops a change to the plan")?;
        let Some(dropped) = self.replan.take() else { return invalid("No change to the plan is waiting.") };
        self.updated_at = now;
        self.split_next(dropped.then_split, now)
    }

    fn put_in_force(&mut self, mut proposed: TaskPlan, now: Timestamp) -> Result<()> {
        let current = self.task_plan.clone().unwrap_or_default();
        let diff = diff_plans_keeping(&current, &proposed, &self.done_tasks());
        proposed.board = current.board.clone();
        proposed.board.retain(|task, _| proposed.tasks.iter().any(|t| &t.id == task));
        proposed.since = current.since.clone();
        proposed.since.extend(diff.affected.iter().map(|task| (task.clone(), now)));
        proposed.since.retain(|task, _| proposed.tasks.iter().any(|t| &t.id == task));
        // What the change touches starts again; the rest stays where it stands.
        let affected: BTreeSet<u32> =
            diff.affected.iter().filter_map(|id| crate::architecture::task_number(id)).collect();
        let kept: Vec<_> = self.activities.iter().filter(|a| !affected.contains(&a.id)).cloned().collect();
        let activities = proposed.activities(&kept);
        self.set_activities(activities, now)?;
        self.task_plan = Some(proposed);
        self.replan = None;
        self.updated_at = now;
        Ok(())
    }
}
