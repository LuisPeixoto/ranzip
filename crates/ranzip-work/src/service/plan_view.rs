//! What a person reads about a plan before they approve it or a change to it: who may reach what, how big it is and what it is
//! expected to cost. All of it comes from the record of the work and of its runs.

use std::collections::{BTreeMap, BTreeSet};

use ranzip_core::{Envelope, PlanDiff, PlanTask, Result, TaskPlan, Timestamp, Work};
use serde::Serialize;

use super::WorkService;
use crate::architecture::{API, ArchitectureDocs, DATA_MODEL, DECISIONS, TASKS, read_architecture};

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
    /// The decisions, endpoints and entities that differ from the ones in force.
    pub contracts: Vec<ContractChange>,
    /// What the owner of each of those tasks may reach.
    pub access: BTreeMap<String, Vec<String>>,
    /// Whether the architects' round for it is running now.
    pub planning: bool,
}

/// One thing of the architecture that a change adds, rewrites or takes away, in words. With neither side, it is a file whose text
/// changed outside what is listed.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct ContractChange {
    /// `D1`, `A2`, `E3`, or the name of a file.
    pub id: String,
    /// What it said, when it was there.
    pub before: Option<String>,
    /// What it says now, when it still is.
    pub after: Option<String>,
}

/// Everything the architects wrote, one entry for each thing a person can be shown.
fn items(docs: &ArchitectureDocs) -> Vec<(&'static str, String, String)> {
    let (read, _, _) = read_architecture(docs);
    let mut out = Vec::new();
    for d in &read.decisions {
        out.push((DECISIONS, d.id.clone(), format!("{} ({}): {} Why: {}", d.title, d.owner, d.decision, d.why)));
    }
    for (kind, lines) in [("Conflict", &read.conflicts), ("Assumption", &read.assumptions)] {
        out.extend(lines.iter().map(|line| (DECISIONS, format!("{kind}: {line}"), line.clone())));
    }
    for e in &read.endpoints {
        let said = format!(
            "{} {} · takes: {} · answers: {} · errors: {} · for: {}",
            e.method, e.path, e.input, e.output, e.errors, e.requirements
        );
        out.push((API, e.id.clone(), said));
    }
    for e in &read.entities {
        let fields: Vec<String> = e.fields.iter().map(|f| format!("{} ({}, {}, {})", f[0], f[1], f[2], f[3])).collect();
        out.push((DATA_MODEL, e.id.clone(), format!("{}: {}", e.name, fields.join("; "))));
    }
    out
}

/// What differs between the files of the architecture a change was asked over and the ones the copy holds now.
fn contract_changes(before: &BTreeMap<String, String>, now: &ArchitectureDocs) -> Vec<ContractChange> {
    let was = ArchitectureDocs {
        decisions: before.get(DECISIONS).cloned(),
        api: before.get(API).cloned(),
        data_model: before.get(DATA_MODEL).cloned(),
        tasks: before.get(TASKS).cloned(),
    };
    let (old, new) = (items(&was), items(now));
    let said = |list: &[(&str, String, String)], id: &str| list.iter().find(|i| i.1 == id).map(|i| i.2.clone());
    let mut out: Vec<ContractChange> = Vec::new();
    let mut listed = BTreeSet::new();
    let ids = new.iter().chain(&old).map(|i| (i.0, i.1.clone()));
    for (file, id) in ids {
        let (before, after) = (said(&old, &id), said(&new, &id));
        if before != after && !out.iter().any(|c| c.id == id) {
            listed.insert(file);
            out.push(ContractChange { id, before, after });
        }
    }
    // Words around the tables are read by the builders too: a file that changed with nothing to list is still said.
    for (file, now) in [(DECISIONS, &now.decisions), (API, &now.api), (DATA_MODEL, &now.data_model)] {
        if before.get(file) != now.as_ref() && !listed.contains(file) {
            out.push(ContractChange { id: file.to_string(), before: None, after: None });
        }
    }
    out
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
        let contracts = match proposed {
            Some(_) => {
                let before = self.kept_files(work.id, &change.before)?;
                contract_changes(&before, &self.documents(work).await?.architecture)
            }
            None => Vec::new(),
        };
        let access = access_of(&work.envelope, &tasks);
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
            contracts,
            access,
            planning: work.architects_are_planning(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_change_lists_what_the_contracts_said_and_say_now_and_names_a_file_changed_elsewhere() {
        let api = |output: &str| {
            format!(
                "| Id | Method | Path | Input | Output | Errors | Requirements |\n|---|---|---|---|---|---|---|\n\
                 | A1 | GET | /tickets | none | {output} | 401 | R1.1 |\n"
            )
        };
        let before: BTreeMap<String, String> =
            [(API.to_string(), api("tickets")), (DATA_MODEL.to_string(), "No data: nothing is kept.".to_string())]
                .into();
        let now = ArchitectureDocs {
            api: Some(api("every ticket")),
            data_model: Some("No data: it keeps nothing.".to_string()),
            ..ArchitectureDocs::default()
        };
        let found = contract_changes(&before, &now);
        assert_eq!(found[0].id, "A1");
        assert!(found[0].before.as_deref().is_some_and(|s| s.contains("answers: tickets")), "{found:?}");
        assert!(found[0].after.as_deref().is_some_and(|s| s.contains("answers: every ticket")), "{found:?}");
        assert_eq!(found[1], ContractChange { id: DATA_MODEL.to_string(), before: None, after: None });
        assert_eq!(found.len(), 2, "{found:?}");
    }
}
