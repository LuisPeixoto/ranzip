//! Architects and the plan of a build (ADR-0111).
//!
//! Between the screens and the person's review, a team of architects closes the API and the data model and breaks the build into small
//! tasks. How many architects there are follows the size of what was asked, and is decided here, not by a model. A task has an owner, the
//! tasks it waits for, the contracts it provides and uses, how to know it is done, and a size that must fit its owner's limits.
//!
//! Everything here is plain data and pure rules. Reading the files of the copy lives in `ranzip-work`.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::approval::canonical_hash;
use crate::design::DesignBrief;
use crate::time::Timestamp;
use crate::work::{Activity, ActivityStatus};

/// The architect who decides the conflicts, and the only one of a small project.
pub const CHIEF_ARCHITECT: &str = "chief-architect";
/// Every ready-made architect, the chief first.
pub const ARCHITECTS: [&str; 6] = [
    CHIEF_ARCHITECT,
    "product-architect",
    "data-architect",
    "backend-architect",
    "frontend-architect",
    "security-architect",
];
/// A summary with at most this many items (users, roles, data and rules) is a small project.
pub const SMALL_PROJECT_ITEMS: usize = 8;
/// A summary with at most this many items is a medium project; more is a large one.
pub const MEDIUM_PROJECT_ITEMS: usize = 24;
/// The most tasks a plan has.
pub const MAX_PLAN_TASKS: usize = crate::work::MAX_ACTIVITIES;
/// The most files one task changes.
pub const MAX_TASK_FILES: usize = 8;
/// The most acceptance criteria of its own one task has.
pub const MAX_TASK_ACCEPTANCE: usize = 6;
/// The most requirement criteria one task meets. A task that meets them all (the tests of the whole system) does not fit in one run,
/// whatever its estimate says.
pub const MAX_TASK_REQUIREMENTS: usize = 12;
/// The longest title, acceptance criterion or file name of a task, in characters.
pub const MAX_TASK_LINE: usize = 300;
/// The most endpoints and entities one task builds. Every contract has to be built by some task, and a model that names them all
/// on its first task has planned nothing.
pub const MAX_TASK_PROVIDES: usize = 6;
/// The most parts a split that needs no approval may have.
pub const MAX_SPLIT_PARTS: usize = 5;
/// The part of its owner's limits a task may take, leaving room to read, fail and try again.
pub const TASK_SHARE_PERCENT: u32 = 60;

/// How many steps and tool calls a task is expected to take, or a limit of an agent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TaskSize {
    /// Model turns.
    pub steps: u32,
    /// Tool calls.
    pub tool_calls: u32,
}

impl TaskSize {
    /// The most a task may take of a limit.
    pub fn share(limit: TaskSize) -> TaskSize {
        let share = |n: u32| u32::try_from(u64::from(n) * u64::from(TASK_SHARE_PERCENT) / 100).unwrap_or(u32::MAX);
        TaskSize { steps: share(limit.steps), tool_calls: share(limit.tool_calls) }
    }
}

/// One small task of the build.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlanTask {
    /// `T1`, `T2`, …
    pub id: String,
    /// What it is.
    pub title: String,
    /// The agent of the build that does it.
    pub owner: String,
    /// The tasks that must be done first.
    #[serde(default)]
    pub depends_on: Vec<String>,
    /// The acceptance criteria of the requirements it meets (`R1.2`).
    #[serde(default)]
    pub requirements: Vec<String>,
    /// The endpoints (`A1`) and entities (`E1`) it builds.
    #[serde(default)]
    pub provides: Vec<String>,
    /// The endpoints and entities another task builds that it needs.
    #[serde(default)]
    pub uses: Vec<String>,
    /// How to know it is done.
    #[serde(default)]
    pub acceptance: Vec<String>,
    /// The files it writes.
    #[serde(default)]
    pub files: Vec<String>,
    /// How big the architects expect it to be.
    #[serde(default)]
    pub estimate: TaskSize,
}

impl PlanTask {
    /// The size it is held to: what the architects said, never below what its files take (each one written and checked, plus reading
    /// what is there and saying what happened).
    pub fn size(&self) -> TaskSize {
        let files = u32::try_from(self.files.len()).unwrap_or(u32::MAX);
        TaskSize {
            steps: self.estimate.steps.max(files.saturating_add(3)),
            tool_calls: self.estimate.tool_calls.max(files.saturating_mul(2).saturating_add(4)),
        }
    }

    /// The number of its id, when it is `T` and a number from 1.
    pub fn number(&self) -> Option<u32> {
        task_number(&self.id)
    }
}

/// The number of a task id (`T3` is 3).
pub fn task_number(id: &str) -> Option<u32> {
    let digits = id.strip_prefix('T')?;
    if digits.is_empty() || digits.len() > 4 || digits.starts_with('0') || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    digits.parse().ok()
}

/// The plan of a build: the tasks, and the contracts they were written against.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskPlan {
    /// The tasks.
    pub tasks: Vec<PlanTask>,
    /// Each endpoint and entity by its id, with the hash of what it says.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub contracts: BTreeMap<String, String>,
    /// The project task made for each task of the plan, once the build started. Not part of what is reviewed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub board: BTreeMap<String, String>,
    /// When a change approved after Start last touched a task: what ran before does not count as having done it. Not part of
    /// what is reviewed.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub since: BTreeMap<String, Timestamp>,
}

impl TaskPlan {
    /// The hash of the tasks and contracts: what a person approves.
    pub fn hash(&self) -> String {
        canonical_hash(&json!({"tasks": self.tasks, "contracts": self.contracts}))
    }

    /// A task by its id.
    pub fn task(&self, id: &str) -> Option<&PlanTask> {
        self.tasks.iter().find(|t| t.id == id)
    }

    /// The tasks as the activities of the work, keeping where a task of the same number stands in `before`.
    pub fn activities(&self, before: &[Activity]) -> Vec<Activity> {
        self.tasks
            .iter()
            .filter_map(|task| {
                let id = task.number()?;
                let was = before.iter().find(|a| a.id == id);
                Some(Activity {
                    id,
                    title: task.title.clone(),
                    owner: Some(task.owner.clone()),
                    status: was.map_or(ActivityStatus::Todo, |a| a.status),
                    depends_on: task.depends_on.iter().filter_map(|d| task_number(d)).collect(),
                    note: was.and_then(|a| a.note.clone()),
                })
            })
            .collect()
    }
}

/// A change to the plan the person asked for after Start: only what it touches stops, and only that is approved again.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct PlanChange {
    /// What they asked for, in their words.
    pub request: String,
    /// Who asked.
    pub by: String,
    /// When.
    pub at: Timestamp,
    /// The hash of the plan in force when they asked.
    pub base_hash: String,
    /// The plan the architects wrote for it, once it passed the checks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub proposed: Option<TaskPlan>,
    /// The hash an approval must name: of the proposed plan and the files it came from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hash: Option<String>,
    /// Ranzip asked for it: the task that was too big for its owner and is to be split.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub split_of: Option<String>,
    /// The files of the architecture as they were when it was asked, to put back if the change is dropped: the hash of each. The
    /// text is kept beside the work's copy, never in the record.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub before: BTreeMap<String, String>,
    /// Tasks found too big while this change waited: each is split once it is settled.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub then_split: Vec<String>,
}

/// The architects a project of this size gets. Decided from the confirmed summary, so a model cannot ask for more or skip them.
pub fn architects_for(brief: &DesignBrief) -> Vec<String> {
    let items = brief.users.len() + brief.roles.len() + brief.data.len() + brief.rules.len();
    let wanted: Vec<&str> = if items <= SMALL_PROJECT_ITEMS {
        vec![CHIEF_ARCHITECT]
    } else {
        ARCHITECTS
            .into_iter()
            .filter(|a| match *a {
                "product-architect" => items > MEDIUM_PROJECT_ITEMS,
                "frontend-architect" => brief.interface,
                "security-architect" => items > MEDIUM_PROJECT_ITEMS || brief.roles.len() >= 2,
                _ => true,
            })
            .collect()
    };
    wanted.into_iter().map(str::to_string).collect()
}

/// What a plan is checked against.
#[derive(Clone, Copy, Debug)]
pub struct PlanContext<'a> {
    /// Every acceptance criterion of the requirements.
    pub criteria: &'a BTreeSet<String>,
    /// Every endpoint and entity of the contracts.
    pub contracts: &'a BTreeSet<String>,
    /// The agents of the build.
    pub agents: &'a BTreeSet<String>,
    /// The limits of each of them.
    pub limits: &'a BTreeMap<String, TaskSize>,
    /// The tasks already built, as they were. One that still says the same is not measured again: it is not run again, and a limit
    /// lowered or a rule added since must not leave a plan no change can touch.
    pub built: &'a [PlanTask],
}

/// Every reason a plan cannot be built as it is, as sentences for the architect who wrote it.
pub fn check_plan_tasks(tasks: &[PlanTask], context: &PlanContext<'_>) -> Vec<String> {
    if tasks.is_empty() {
        return vec!["The plan has no tasks.".to_string()];
    }
    if tasks.len() > MAX_PLAN_TASKS {
        return vec![format!("The plan has at most {MAX_PLAN_TASKS} tasks; this one has {}.", tasks.len())];
    }
    let mut problems = Vec::new();
    let mut ids = BTreeSet::new();
    for task in tasks {
        if task.number().is_none() {
            problems.push(format!("A task has the id “{}”: use T1, T2, …", task.id.escape_default()));
        }
        if !ids.insert(task.id.as_str()) {
            problems.push(format!("{} is there twice.", task.id));
        }
    }
    let mut built_by: BTreeMap<&str, Vec<&str>> = BTreeMap::new();
    let mut covered: BTreeSet<&str> = BTreeSet::new();
    for task in tasks {
        check_one(task, &ids, context, &mut problems);
        covered.extend(task.requirements.iter().map(String::as_str));
        for contract in &task.provides {
            built_by.entry(contract).or_default().push(&task.id);
        }
    }
    for criterion in context.criteria {
        if !covered.contains(criterion.as_str()) {
            problems.push(format!("No task meets {criterion}: name it in the requirements of a task."));
        }
    }
    for contract in context.contracts {
        match built_by.get(contract.as_str()).map(Vec::as_slice) {
            None => problems.push(format!("{contract} is built by no task: name it in the provides of one.")),
            Some([_]) => {}
            Some(several) => problems.push(format!(
                "{contract} is built by {}: one task builds it, the others use it.",
                several.join(" and ")
            )),
        }
    }
    let Some(order) = in_order(tasks) else {
        problems.push("The tasks wait for each other in a circle.".to_string());
        return problems;
    };
    // What each task waits for, directly or through others, in an order where the ones it waits for are done first.
    let mut before: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for task in order {
        let mut all = BTreeSet::new();
        for dependency in &task.depends_on {
            all.insert(dependency.as_str());
            if let Some(more) = before.get(dependency.as_str()) {
                all.extend(more.iter().copied());
            }
        }
        for contract in &task.uses {
            let Some([builder]) = built_by.get(contract.as_str()).map(Vec::as_slice) else { continue };
            if *builder != task.id && !all.contains(builder) {
                problems.push(format!(
                    "{} uses {contract}, which {builder} builds: add {builder} to what {} depends on.",
                    task.id, task.id
                ));
            }
        }
        before.insert(&task.id, all);
    }
    problems
}

fn check_one(task: &PlanTask, ids: &BTreeSet<&str>, context: &PlanContext<'_>, problems: &mut Vec<String>) {
    let built = context.built.contains(task);
    let id = task.id.as_str();
    // A task becomes an activity of the work, so its title is bounded as theirs are: a longer one could never start.
    if task.title.trim().is_empty() || task.title.chars().count() > crate::work::MAX_TITLE {
        problems.push(format!("{id} needs a title of at most {} characters.", crate::work::MAX_TITLE));
    }
    let lines = std::iter::once(&task.title).chain(&task.acceptance).chain(&task.files);
    if lines.into_iter().any(|l| l.chars().any(char::is_control) || l.chars().count() > MAX_TASK_LINE) {
        problems.push(format!("A line of {id} is too long or has a control character."));
    }
    for dependency in &task.depends_on {
        if dependency == id || !ids.contains(dependency.as_str()) {
            problems.push(format!("{id} depends on {dependency}, which is not another task of the plan."));
        }
    }
    for criterion in &task.requirements {
        if !context.criteria.contains(criterion) {
            problems.push(format!("{id} names {criterion}, which docs/requirements.md does not have."));
        }
    }
    for contract in task.provides.iter().chain(&task.uses) {
        if !context.contracts.contains(contract) {
            problems.push(format!("{id} names {contract}, which the API and the data model do not have."));
        }
    }
    if task.acceptance.iter().all(|a| a.trim().is_empty()) {
        problems.push(format!("{id} needs its acceptance criteria: how to know it is done."));
    } else if !built && task.acceptance.len() > MAX_TASK_ACCEPTANCE {
        problems.push(format!("{id} has more than {MAX_TASK_ACCEPTANCE} acceptance criteria: split it."));
    }
    if !built && task.requirements.len() > MAX_TASK_REQUIREMENTS {
        problems.push(format!(
            "{id} meets {} requirements, and a task meets at most {MAX_TASK_REQUIREMENTS}: split it, by area when it is tests or documentation.",
            task.requirements.len()
        ));
    }
    if !built && task.files.len() > MAX_TASK_FILES {
        problems.push(format!("{id} writes at most {MAX_TASK_FILES} files: split it."));
    }
    if !built && task.provides.len() > MAX_TASK_PROVIDES {
        problems.push(format!(
            "{id} builds more than {MAX_TASK_PROVIDES} endpoints and entities: name each in the provides of the task that writes its code."
        ));
    }
    if !context.agents.contains(&task.owner) {
        let agents: Vec<&str> = context.agents.iter().map(String::as_str).collect();
        problems.push(format!("{id} is owned by {}: the owners are {}.", task.owner, agents.join(", ")));
        return;
    }
    let Some(limit) = context.limits.get(&task.owner) else { return };
    let (size, most) = (task.size(), TaskSize::share(*limit));
    if !built && (size.steps > most.steps || size.tool_calls > most.tool_calls) {
        problems.push(format!(
            "{id} is too big for {}: it takes {} steps and {} tool calls, and a task may take {} and {}. Split it into smaller tasks.",
            task.owner, size.steps, size.tool_calls, most.steps, most.tool_calls
        ));
    }
}

/// The tasks in an order where each comes after what it waits for, or `None` when they wait for each other in a circle. What a task
/// waits for that is not in the list is taken as done.
pub fn in_order(tasks: &[PlanTask]) -> Option<Vec<&PlanTask>> {
    let ids: BTreeSet<&str> = tasks.iter().map(|t| t.id.as_str()).collect();
    let mut left: Vec<&PlanTask> = tasks.iter().collect();
    let mut done: BTreeSet<&str> = BTreeSet::new();
    let mut order = Vec::with_capacity(tasks.len());
    while !left.is_empty() {
        let (free, waiting): (Vec<&PlanTask>, Vec<&PlanTask>) = left.into_iter().partition(|t| {
            t.depends_on.iter().all(|d| *d == t.id || done.contains(d.as_str()) || !ids.contains(d.as_str()))
                && !t.depends_on.contains(&t.id)
        });
        if free.is_empty() {
            return None;
        }
        done.extend(free.iter().map(|t| t.id.as_str()));
        order.extend(free);
        left = waiting;
    }
    Some(order)
}

/// What changed between two plans.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct PlanDiff {
    /// Tasks that were not there.
    pub added: Vec<String>,
    /// Tasks that say something else, or whose contracts do.
    pub changed: Vec<String>,
    /// Tasks that are gone.
    pub removed: Vec<String>,
    /// The tasks of the new plan the change touches: added, changed, and everything that waits for one of those or for a removed one.
    pub affected: Vec<String>,
}

impl PlanDiff {
    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.changed.is_empty() && self.removed.is_empty()
    }
}

/// What changed from `old` to `new`.
pub fn diff_plans(old: &TaskPlan, new: &TaskPlan) -> PlanDiff {
    diff_plans_keeping(old, new, &BTreeSet::new())
}

/// The same, with the tasks already built: one of `done` that says what it said stays built, whatever changed around it, and what
/// changed in a contract of its own is built by another task.
pub fn diff_plans_keeping(old: &TaskPlan, new: &TaskPlan, done: &BTreeSet<String>) -> PlanDiff {
    let stays = |id: &str| done.contains(id) && old.task(id) == new.task(id);
    let mut diff = PlanDiff::default();
    for task in &new.tasks {
        match old.task(&task.id) {
            None => diff.added.push(task.id.clone()),
            Some(before) => {
                let contract_changed =
                    task.provides.iter().chain(&task.uses).any(|c| old.contracts.get(c) != new.contracts.get(c));
                if before != task || (contract_changed && !stays(&task.id)) {
                    diff.changed.push(task.id.clone());
                }
            }
        }
    }
    diff.removed = old.tasks.iter().filter(|t| new.task(&t.id).is_none()).map(|t| t.id.clone()).collect();
    let mut touched: BTreeSet<&str> =
        diff.added.iter().chain(&diff.changed).chain(&diff.removed).map(String::as_str).collect();
    // A task that waited for a removed one is touched even when the new plan no longer says so.
    loop {
        let more: Vec<&str> = new
            .tasks
            .iter()
            .chain(old.tasks.iter().filter(|t| new.task(&t.id).is_some()))
            .filter(|t| !touched.contains(t.id.as_str()) && t.depends_on.iter().any(|d| touched.contains(d.as_str())))
            .filter(|t| !stays(&t.id))
            .map(|t| t.id.as_str())
            .collect();
        if more.is_empty() {
            break;
        }
        touched.extend(more);
    }
    diff.affected = new.tasks.iter().filter(|t| touched.contains(t.id.as_str())).map(|t| t.id.clone()).collect();
    diff
}

/// Whether `new` only splits the task `id` of `old` into smaller ones of the same owner that do the same: the same requirements,
/// contracts and criteria, the same contracts, nothing else touched. Such a split needs no new approval.
pub fn only_splits(old: &TaskPlan, new: &TaskPlan, id: &str) -> bool {
    let Some(big) = old.task(id) else { return false };
    if new.task(id).is_some() || old.contracts != new.contracts {
        return false;
    }
    let parts: Vec<&PlanTask> = new.tasks.iter().filter(|t| old.task(&t.id).is_none()).collect();
    if parts.len() < 2 || parts.len() > MAX_SPLIT_PARTS || parts.iter().any(|p| p.owner != big.owner) {
        return false;
    }
    let together =
        |of: fn(&PlanTask) -> &Vec<String>| -> BTreeSet<&String> { parts.iter().flat_map(|p| of(p)).collect() };
    let same = |of: fn(&PlanTask) -> &Vec<String>| together(of) == of(big).iter().collect();
    if !same(|t| &t.requirements) || !same(|t| &t.provides) || !same(|t| &t.acceptance) {
        return false;
    }
    let part_ids: BTreeSet<&str> = parts.iter().map(|p| p.id.as_str()).collect();
    // The parts wait for nothing new: what the big task waited for, or each other.
    let waits_for_no_more =
        parts.iter().all(|p| p.depends_on.iter().all(|d| part_ids.contains(d.as_str()) || big.depends_on.contains(d)));
    let uses_no_more = parts.iter().all(|p| p.uses.iter().all(|c| big.uses.contains(c) || big.provides.contains(c)));
    // Every other task is as it was, except that what waited for the big one now waits for its parts.
    let others_kept = old.tasks.iter().filter(|t| t.id != id).all(|before| {
        let Some(after) = new.task(&before.id) else { return false };
        let mut expected: BTreeSet<&str> = before.depends_on.iter().map(String::as_str).collect();
        if expected.remove(id) {
            expected.extend(part_ids.iter().copied());
        }
        let actual: BTreeSet<&str> = after.depends_on.iter().map(String::as_str).collect();
        actual == expected && PlanTask { depends_on: before.depends_on.clone(), ..after.clone() } == *before
    });
    waits_for_no_more && uses_no_more && others_kept
}

#[cfg(test)]
mod tests {
    use super::*;

    fn brief(items: usize, roles: usize, interface: bool) -> DesignBrief {
        DesignBrief {
            summary: "A system.".into(),
            users: vec!["u".into()],
            roles: (0..roles).map(|i| format!("role {i}")).collect(),
            data: vec!["d".into()],
            rules: (0..items.saturating_sub(roles + 2)).map(|i| format!("rule {i}")).collect(),
            out_of_scope: vec!["payments".into()],
            interface,
        }
    }

    #[test]
    fn a_small_project_has_one_architect() {
        assert_eq!(architects_for(&brief(8, 2, true)), [CHIEF_ARCHITECT]);
    }

    #[test]
    fn a_medium_project_has_architects_for_data_and_backend_and_what_it_needs() {
        assert_eq!(
            architects_for(&brief(9, 2, true)),
            [CHIEF_ARCHITECT, "data-architect", "backend-architect", "frontend-architect", "security-architect"]
        );
        assert_eq!(architects_for(&brief(24, 1, false)), [CHIEF_ARCHITECT, "data-architect", "backend-architect"]);
    }

    #[test]
    fn a_large_project_has_every_architect_and_the_frontend_only_with_an_interface() {
        assert_eq!(architects_for(&brief(25, 1, true)), ARCHITECTS);
        let without = architects_for(&brief(25, 1, false));
        assert!(!without.contains(&"frontend-architect".to_string()), "{without:?}");
        assert!(without.contains(&"product-architect".to_string()), "{without:?}");
    }

    fn task(n: u32, deps: &[u32]) -> PlanTask {
        PlanTask {
            id: format!("T{n}"),
            title: format!("Task {n}"),
            owner: "software-engineer".into(),
            depends_on: deps.iter().map(|d| format!("T{d}")).collect(),
            requirements: vec!["R1.1".into()],
            acceptance: vec!["It answers 200".into()],
            files: vec![format!("src/{n}.js")],
            estimate: TaskSize { steps: 6, tool_calls: 10 },
            ..Default::default()
        }
    }

    struct Ctx {
        criteria: BTreeSet<String>,
        contracts: BTreeSet<String>,
        agents: BTreeSet<String>,
        limits: BTreeMap<String, TaskSize>,
        built: Vec<PlanTask>,
    }

    impl Ctx {
        fn new(criteria: &[&str], contracts: &[&str]) -> Self {
            Self {
                criteria: criteria.iter().map(|s| s.to_string()).collect(),
                contracts: contracts.iter().map(|s| s.to_string()).collect(),
                agents: ["software-engineer".to_string()].into(),
                limits: [("software-engineer".to_string(), TaskSize { steps: 20, tool_calls: 40 })].into(),
                built: Vec::new(),
            }
        }

        fn check(&self, tasks: &[PlanTask]) -> Vec<String> {
            check_plan_tasks(
                tasks,
                &PlanContext {
                    criteria: &self.criteria,
                    contracts: &self.contracts,
                    agents: &self.agents,
                    limits: &self.limits,
                    built: &self.built,
                },
            )
        }
    }

    fn says(problems: &[String], words: &str) -> bool {
        problems.iter().any(|p| p.contains(words))
    }

    #[test]
    fn a_plan_with_tasks_that_fit_cover_everything_and_wait_for_what_they_use_is_accepted() {
        let ctx = Ctx::new(&["R1.1"], &["E1", "A1"]);
        let mut store = task(1, &[]);
        store.provides = vec!["E1".into()];
        let mut route = task(2, &[1]);
        route.provides = vec!["A1".into()];
        route.uses = vec!["E1".into()];
        let mut page = task(3, &[2]);
        page.uses = vec!["A1".into(), "E1".into()];
        assert_eq!(ctx.check(&[store, route, page]), Vec::<String>::new());
    }

    #[test]
    fn a_task_that_uses_a_contract_waits_for_the_task_that_builds_it() {
        let ctx = Ctx::new(&["R1.1"], &["E1"]);
        let mut store = task(1, &[]);
        store.provides = vec!["E1".into()];
        let mut user = task(2, &[]);
        user.uses = vec!["E1".into()];
        let problems = ctx.check(&[store, user]);
        assert!(says(&problems, "T2 uses E1") && says(&problems, "add T1"), "{problems:?}");
    }

    #[test]
    fn every_criterion_and_every_contract_is_in_a_task_and_each_contract_has_one_builder() {
        let ctx = Ctx::new(&["R1.1", "R1.2"], &["E1", "A1"]);
        let mut a = task(1, &[]);
        a.provides = vec!["E1".into()];
        let mut b = task(2, &[]);
        b.provides = vec!["E1".into()];
        let problems = ctx.check(&[a, b]);
        assert!(says(&problems, "R1.2"), "{problems:?}");
        assert!(says(&problems, "A1 is built by no task"), "{problems:?}");
        assert!(says(&problems, "E1 is built by T1 and T2"), "{problems:?}");
    }

    #[test]
    fn unknown_names_and_bad_ids_and_circles_are_refused() {
        let ctx = Ctx::new(&["R1.1"], &[]);
        let mut a = task(1, &[2]);
        a.requirements.push("R9.9".into());
        a.uses = vec!["E7".into()];
        a.owner = "nobody".into();
        let b = task(2, &[1]);
        let mut c = task(3, &[9]);
        c.id = "three".into();
        let problems = ctx.check(&[a, b, c, task(4, &[]), task(4, &[])]);
        for words in ["R9.9", "E7", "nobody", "three", "T4 is there twice", "T9", "circle"] {
            assert!(says(&problems, words), "{words}: {problems:?}");
        }
        assert!(says(&ctx.check(&[]), "no tasks"));
        let many: Vec<PlanTask> = (1..=MAX_PLAN_TASKS as u32 + 1).map(|n| task(n, &[])).collect();
        assert!(says(&ctx.check(&many), "at most"));
    }

    #[test]
    fn a_task_too_big_for_its_owner_is_refused_and_told_to_be_split() {
        let ctx = Ctx::new(&["R1.1"], &[]);
        let mut big = task(1, &[]);
        big.estimate = TaskSize { steps: 13, tool_calls: 10 };
        assert!(says(&ctx.check(&[big.clone()]), "Split"), "13 steps of 12");
        big.estimate = TaskSize { steps: 12, tool_calls: 24 };
        assert_eq!(ctx.check(&[big.clone()]), Vec::<String>::new());
        big.estimate.tool_calls = 25;
        assert!(says(&ctx.check(&[big.clone()]), "Split"));
        // The architect's small estimate does not hide many files.
        let mut files = task(1, &[]);
        files.estimate = TaskSize { steps: 1, tool_calls: 1 };
        files.files = (0..MAX_TASK_FILES).map(|i| format!("f{i}")).collect();
        assert_eq!(files.size(), TaskSize { steps: 11, tool_calls: 20 });
        files.files.push("one-more".into());
        assert!(says(&ctx.check(&[files]), "at most 8 files"));
        let mut criteria = task(1, &[]);
        criteria.acceptance = vec!["x".into(); MAX_TASK_ACCEPTANCE + 1];
        assert!(says(&ctx.check(&[criteria]), "acceptance"));
        let mut none = task(1, &[]);
        none.acceptance.clear();
        assert!(says(&ctx.check(&[none]), "acceptance"));
    }

    #[test]
    fn a_task_meets_no_more_requirements_than_one_run_can_work_through() {
        let all: Vec<String> = (1..=13).map(|n| format!("R1.{n}")).collect();
        let ctx = Ctx::new(&all.iter().map(String::as_str).collect::<Vec<_>>(), &[]);
        let mut tests = task(1, &[]);
        tests.requirements = all.clone();
        let problems = ctx.check(&[tests.clone()]).join(" ");
        assert!(problems.contains("T1 meets 13 requirements, and a task meets at most 12"), "{problems}");
        tests.requirements.pop();
        let mut rest = task(2, &[]);
        rest.requirements = vec!["R1.13".into()];
        let problems = ctx.check(&[tests, rest]).join(" ");
        assert!(!problems.contains("meets"), "{problems}");
    }

    #[test]
    fn a_task_already_built_as_it_stands_is_not_measured_again() {
        let mut ctx = Ctx::new(&["R1.1"], &[]);
        let mut done = task(1, &[]);
        done.requirements = vec!["R1.1".into()];
        done.files = (0..=MAX_TASK_FILES).map(|i| format!("f{i}")).collect();
        done.estimate = TaskSize { steps: 19, tool_calls: 30 };
        assert!(!ctx.check(&[done.clone()]).is_empty());
        ctx.built = vec![done.clone()];
        assert_eq!(ctx.check(&[done.clone()]), Vec::<String>::new());
        // Changed, it is a task to run again, and is measured like any other.
        done.title.push_str(", and more");
        assert!(says(&ctx.check(&[done]), "at most 8 files"));
    }

    #[test]
    fn a_title_is_no_longer_than_the_activity_it_becomes() {
        let ctx = Ctx::new(&["R1.1"], &[]);
        let mut long = task(1, &[]);
        long.title = "x".repeat(crate::work::MAX_TITLE + 1);
        long.requirements = vec!["R1.1".into()];
        let problems = ctx.check(&[long]).join(" ");
        assert!(problems.contains("a title of at most 200"), "{problems}");
    }

    #[test]
    fn a_task_does_not_claim_to_build_the_whole_api() {
        let contracts: Vec<String> = (1..=MAX_TASK_PROVIDES + 1).map(|n| format!("A{n}")).collect();
        let names: Vec<&str> = contracts.iter().map(String::as_str).collect();
        let ctx = Ctx::new(&["R1.1"], &names);
        let mut all = task(1, &[]);
        all.requirements = vec!["R1.1".into()];
        all.provides.clone_from(&contracts);
        assert!(says(&ctx.check(&[all]), "the task that writes its code"), "{:?}", ctx.check(&[]));
    }

    #[test]
    fn a_split_into_too_many_parts_waits_for_the_person() {
        let big = task(1, &[]);
        let old = plan(vec![big.clone()], &[]);
        let part = |n: u32| {
            let mut part = task(n, &[]);
            part.owner.clone_from(&big.owner);
            part.acceptance.clone_from(&big.acceptance);
            part.requirements.clone_from(&big.requirements);
            part
        };
        assert!(only_splits(&old, &plan(vec![part(2), part(3)], &[]), "T1"));
        let many = (2..2 + MAX_SPLIT_PARTS as u32 + 1).map(part).collect();
        assert!(!only_splits(&old, &plan(many, &[]), "T1"), "too many parts");
    }

    #[test]
    fn the_order_puts_each_task_after_what_it_waits_for() {
        let tasks = [task(1, &[3]), task(2, &[1]), task(3, &[])];
        let order: Vec<&str> = in_order(&tasks).unwrap().iter().map(|t| t.id.as_str()).collect();
        assert_eq!(order, ["T3", "T1", "T2"]);
        assert!(in_order(&[task(1, &[2]), task(2, &[1])]).is_none());
        assert!(in_order(&[task(1, &[1])]).is_none());
    }

    fn plan(tasks: Vec<PlanTask>, contracts: &[(&str, &str)]) -> TaskPlan {
        TaskPlan {
            tasks,
            contracts: contracts.iter().map(|(a, b)| (a.to_string(), b.to_string())).collect(),
            ..Default::default()
        }
    }

    #[test]
    fn a_change_touches_the_task_and_what_waits_for_it_and_nothing_else() {
        let old = plan(vec![task(1, &[]), task(2, &[1]), task(3, &[2]), task(4, &[])], &[]);
        let mut changed = old.clone();
        changed.tasks[1].title = "Another".into();
        let diff = diff_plans(&old, &changed);
        assert_eq!(diff.changed, ["T2"]);
        assert_eq!(diff.affected, ["T2", "T3"]);
        assert!(diff_plans(&old, &old).is_empty());

        let mut fewer = old.clone();
        fewer.tasks.retain(|t| t.id != "T1");
        fewer.tasks[0].depends_on.clear();
        fewer.tasks.push(task(5, &[]));
        let diff = diff_plans(&old, &fewer);
        assert_eq!(diff.removed, ["T1"]);
        assert_eq!(diff.added, ["T5"]);
        assert_eq!(diff.changed, ["T2"]);
        assert_eq!(diff.affected, ["T2", "T3", "T5"]);
    }

    #[test]
    fn a_contract_that_says_something_else_changes_the_tasks_that_build_and_use_it() {
        let mut a = task(1, &[]);
        a.provides = vec!["E1".into()];
        let mut b = task(2, &[1]);
        b.uses = vec!["E1".into()];
        let old = plan(vec![a, b, task(3, &[])], &[("E1", "one")]);
        let mut new = old.clone();
        new.contracts.insert("E1".into(), "two".into());
        let diff = diff_plans(&old, &new);
        assert_eq!(diff.changed, ["T1", "T2"]);
        assert_eq!(diff.affected, ["T1", "T2"]);
        assert_ne!(old.hash(), new.hash());
        let mut linked = old.clone();
        linked.board.insert("T1".into(), "OPS-1".into());
        assert_eq!(old.hash(), linked.hash(), "the board is not what was approved");
    }

    #[test]
    fn a_split_that_does_the_same_work_needs_no_approval() {
        let mut big = task(2, &[1]);
        big.requirements = vec!["R1.1".into(), "R1.2".into()];
        big.acceptance = vec!["a".into(), "b".into()];
        big.provides = vec!["A1".into(), "A2".into()];
        let old = plan(vec![task(1, &[]), big, task(3, &[2])], &[("A1", "x"), ("A2", "y")]);
        let mut first = task(4, &[1]);
        first.requirements = vec!["R1.1".into()];
        first.acceptance = vec!["a".into()];
        first.provides = vec!["A1".into()];
        let mut second = task(5, &[4]);
        second.requirements = vec!["R1.2".into()];
        second.acceptance = vec!["b".into()];
        second.provides = vec!["A2".into()];
        let mut after = task(3, &[]);
        after.depends_on = vec!["T4".into(), "T5".into()];
        let new = plan(vec![task(1, &[]), first, second, after], &[("A1", "x"), ("A2", "y")]);
        assert!(only_splits(&old, &new, "T2"), "{:?}", diff_plans(&old, &new));

        let mut more = new.clone();
        more.tasks[1].acceptance.push("c".into());
        assert!(!only_splits(&old, &more, "T2"), "a new criterion is a change");
        let mut other = new.clone();
        other.tasks[1].owner = "qa-engineer".into();
        assert!(!only_splits(&old, &other, "T2"), "another owner is a change");
        let mut contract = new.clone();
        contract.contracts.insert("A1".into(), "z".into());
        assert!(!only_splits(&old, &contract, "T2"), "another contract is a change");
        let mut elsewhere = new.clone();
        elsewhere.tasks[0].title = "Changed".into();
        assert!(!only_splits(&old, &elsewhere, "T2"), "a change to another task is a change");
        let mut lost = new.clone();
        lost.tasks[3].depends_on = vec!["T4".into()];
        assert!(!only_splits(&old, &lost, "T2"), "what waited for the task waits for all its parts");
    }
}
