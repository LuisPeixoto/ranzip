//! What Ranzip checks in what the architects write (ADR-0111): the decisions, the API, the data model and the tasks in
//! `docs/architecture/`. The checks are pure functions over text; who ran and what each read come from the record of the runs, never
//! from what a model says.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::LazyLock;

use regex::Regex;
use serde::{Deserialize, Serialize};

use ranzip_core::architecture::{CHIEF_ARCHITECT, PlanContext, TaskSize, check_plan_tasks};
use ranzip_core::{PlanTask, TaskPlan};

use crate::design::sha256;

/// The folder of the architecture.
pub const ARCHITECTURE: &str = "docs/architecture";
/// The decisions, with who took each and what they read.
pub const DECISIONS: &str = "docs/architecture/decisions.md";
/// The API.
pub const API: &str = "docs/architecture/api.md";
/// The data model.
pub const DATA_MODEL: &str = "docs/architecture/data-model.md";
/// The tasks of the build.
pub const TASKS: &str = "docs/architecture/tasks.json";
/// The longest of these files.
pub const MAX_ARCHITECTURE_BYTES: u64 = 256 * 1024;
/// The most decisions, endpoints and entities each.
pub const MAX_ITEMS: usize = 200;

/// The files of the architecture as they are in the copy.
#[derive(Clone, Debug, Default)]
pub struct ArchitectureDocs {
    /// `decisions.md`.
    pub decisions: Option<String>,
    /// `api.md`.
    pub api: Option<String>,
    /// `data-model.md`.
    pub data_model: Option<String>,
    /// `tasks.json`.
    pub tasks: Option<String>,
}

impl ArchitectureDocs {
    /// Whether the architects wrote anything.
    pub fn is_empty(&self) -> bool {
        self.decisions.is_none() && self.api.is_none() && self.data_model.is_none() && self.tasks.is_none()
    }
}

/// One decision.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Decided {
    /// `D1`.
    pub id: String,
    /// What it is about.
    pub title: String,
    /// The architect who took it.
    pub owner: String,
    /// The files they read for it.
    pub based_on: Vec<String>,
    /// What was decided.
    pub decision: String,
    /// Why.
    pub why: String,
}

/// One endpoint.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Endpoint {
    /// `A1`.
    pub id: String,
    /// The method.
    pub method: String,
    /// The path.
    pub path: String,
    /// What it takes.
    pub input: String,
    /// What it answers.
    pub output: String,
    /// What can go wrong.
    pub errors: String,
    /// The criteria it serves.
    pub requirements: String,
}

/// One entity of the data model.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Entity {
    /// `E1`.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its fields: name, type, required, rules.
    pub fields: Vec<[String; 4]>,
}

/// What the architects wrote, as Ranzip read it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Architecture {
    /// The decisions.
    pub decisions: Vec<Decided>,
    /// The conflicts and who settled each.
    pub conflicts: Vec<String>,
    /// What was assumed.
    pub assumptions: Vec<String>,
    /// The API.
    pub endpoints: Vec<Endpoint>,
    /// The data model.
    pub entities: Vec<Entity>,
    /// Why there is no API, when there is none.
    pub no_api: Option<String>,
    /// Why nothing is kept, when nothing is.
    pub no_data: Option<String>,
}

impl Architecture {
    /// Each contract by its id, with the hash of what it says.
    pub fn contracts(&self) -> BTreeMap<String, String> {
        let endpoints = self.endpoints.iter().map(|e| {
            let said = [&e.method, &e.path, &e.input, &e.output, &e.errors, &e.requirements].map(String::as_str);
            (e.id.clone(), sha256(said.join("\u{1f}").as_bytes()))
        });
        let entities = self.entities.iter().map(|e| {
            let fields: Vec<String> = e.fields.iter().map(|f| f.join("\u{1f}")).collect();
            (e.id.clone(), sha256(format!("{}\u{1e}{}", e.name, fields.join("\u{1e}")).as_bytes()))
        });
        endpoints.chain(entities).collect()
    }
}

/// A note after a file's name, as in `docs/plan.md (step 3)`.
static PARENTHESES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+\([^()]*\)").expect("a valid pattern"));
static DECISION_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#{2,4}\s*(D\d{1,3})\b\s*[—:.\-–]?\s*(.*)$").expect("a valid pattern"));
static ENTITY_HEADING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^#{2,4}\s*(E\d{1,3})\b\s*[—:.\-–]?\s*(.*)$").expect("a valid pattern"));
static FIELD: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^\s*[-*]?\s*\**(owner|based on|decision|why)\**\s*:\**\s*(.*)$").expect("a valid pattern")
});

/// The cells of a row of a markdown table, when the line is one.
fn cells(line: &str) -> Option<Vec<String>> {
    let line = line.trim();
    let inner = line.strip_prefix('|')?;
    let inner = inner.strip_suffix('|').unwrap_or(inner);
    Some(inner.split('|').map(|c| c.trim().trim_matches('`').to_string()).collect())
}

fn is_separator(cells: &[String]) -> bool {
    cells.iter().all(|c| !c.is_empty() && c.chars().all(|ch| matches!(ch, '-' | ':')))
}

/// The line that says there is none, and why.
fn none_because(text: &str, start: &str) -> Option<String> {
    text.lines().find_map(|l| {
        let l = l.trim().trim_start_matches(['-', '*', ' ']);
        let rest = l.get(..start.len()).filter(|p| p.eq_ignore_ascii_case(start)).map(|_| &l[start.len()..])?;
        let why = rest.trim_start_matches([':', ' ']).trim();
        (!why.is_empty()).then(|| why.to_string())
    })
}

/// Read `decisions.md`: the decisions, the conflicts and the assumptions.
fn parse_decisions(text: &str, out: &mut Architecture) {
    #[derive(PartialEq)]
    enum Part {
        Other,
        Decision,
        Conflicts,
        Assumptions,
    }
    let mut part = Part::Other;
    for line in text.lines() {
        if let Some(found) = DECISION_HEADING.captures(line.trim()) {
            part = Part::Decision;
            out.decisions.push(Decided {
                id: found[1].to_string(),
                title: found[2].trim().to_string(),
                ..Default::default()
            });
            continue;
        }
        if let Some(heading) = line.trim().strip_prefix('#') {
            let heading = heading.trim_start_matches('#').trim().to_lowercase();
            part = if heading.contains("conflict") {
                Part::Conflicts
            } else if heading.contains("assumption") {
                Part::Assumptions
            } else {
                Part::Other
            };
            continue;
        }
        let item = line.trim().strip_prefix("- ").or_else(|| line.trim().strip_prefix("* "));
        match part {
            Part::Decision => {
                let (Some(found), Some(decision)) = (FIELD.captures(line), out.decisions.last_mut()) else { continue };
                let value = found[2].trim().to_string();
                match found[1].to_ascii_lowercase().as_str() {
                    "owner" => decision.owner = value.trim_matches(['`', '*']).to_string(),
                    "based on" => {
                        decision.based_on = PARENTHESES
                            .replace_all(&value, "")
                            .split(',')
                            .map(|p| p.trim().trim_matches(['`', '*', '.']).trim_start_matches("./").to_string())
                            .filter(|p| !p.is_empty())
                            .collect();
                    }
                    "decision" => decision.decision = value,
                    _ => decision.why = value,
                }
            }
            Part::Conflicts => out.conflicts.extend(item.map(str::to_string)),
            Part::Assumptions => out.assumptions.extend(item.map(str::to_string)),
            Part::Other => {}
        }
    }
}

/// Read `api.md`: one table, or `No API: why`.
fn parse_api(text: &str, out: &mut Architecture, problems: &mut Vec<String>) {
    out.no_api = none_because(text, "No API");
    for row in text.lines().filter_map(cells) {
        if is_separator(&row) || row.first().is_some_and(|c| c.eq_ignore_ascii_case("id")) {
            continue;
        }
        let Some(id) = row.first().map(|c| c.trim_matches('*').to_string()) else { continue };
        if !is_id(&id, 'A') {
            continue;
        }
        if row.len() < 7 {
            problems.push(format!(
                "{API}: {id} needs seven columns: | Id | Method | Path | Input | Output | Errors | Requirements |."
            ));
            continue;
        }
        let mut row = row.into_iter().skip(1);
        let mut next = || row.next().unwrap_or_default();
        out.endpoints.push(Endpoint {
            id,
            method: next(),
            path: next(),
            input: next(),
            output: next(),
            errors: next(),
            requirements: next(),
        });
    }
    if out.endpoints.is_empty() && out.no_api.is_none() {
        problems.push(format!(
            "{API} has no endpoint. Write a table such as:\n| Id | Method | Path | Input | Output | Errors | Requirements |\n|---|---|---|---|---|---|---|\n| A1 | GET | /items | none | 200 list | 500 | R1.1 |\nor the line `No API: <why>`."
        ));
    }
}

/// Read `data-model.md`: a heading and a table of fields per entity, or `No data: why`.
fn parse_data_model(text: &str, out: &mut Architecture, problems: &mut Vec<String>) {
    out.no_data = none_because(text, "No data");
    let mut inside = false;
    for line in text.lines() {
        if let Some(found) = ENTITY_HEADING.captures(line.trim()) {
            inside = true;
            out.entities.push(Entity {
                id: found[1].to_string(),
                name: found[2].trim().to_string(),
                ..Default::default()
            });
            continue;
        }
        if line.trim().starts_with('#') {
            inside = false;
            continue;
        }
        let (true, Some(row), Some(entity)) = (inside, cells(line), out.entities.last_mut()) else { continue };
        if is_separator(&row) || row.first().is_some_and(|c| c.eq_ignore_ascii_case("field")) {
            continue;
        }
        let mut row = row.into_iter();
        let mut next = || row.next().unwrap_or_default();
        entity.fields.push([next(), next(), next(), next()]);
    }
    for entity in &out.entities {
        if entity.fields.is_empty() {
            problems.push(format!(
                "{DATA_MODEL}: {} needs a table of its fields with the columns Field, Type, Required and Rules.",
                entity.id
            ));
        }
    }
    if out.entities.is_empty() && out.no_data.is_none() {
        problems.push(format!(
            "{DATA_MODEL} has no entity. Write `## E1 — Name` followed by a table with the columns Field, Type, Required and Rules, or the line `No data: <why>`."
        ));
    }
}

fn is_id(text: &str, letter: char) -> bool {
    text.strip_prefix(letter).is_some_and(|n| !n.is_empty() && n.len() <= 3 && n.bytes().all(|b| b.is_ascii_digit()))
}

/// The tasks file.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Tasks {
    tasks: Vec<PlanTask>,
}

const TASK_EXAMPLE: &str = r#"{"tasks": [{"id": "T1", "title": "Store the items", "owner": "software-engineer", "depends_on": [], "requirements": ["R1.1"], "provides": ["E1"], "uses": [], "acceptance": ["an added item is kept"], "files": ["src/store.js"], "estimate": {"steps": 10, "tool_calls": 20}}]}"#;

/// Read `tasks.json`.
fn parse_tasks(text: &str) -> Result<Vec<PlanTask>, String> {
    serde_json::from_str::<Tasks>(text)
        .or_else(|strict| match relaxed(text) {
            Some(file) => serde_json::from_value::<Tasks>(file),
            None => Err(strict),
        })
        .map(|t| t.tasks)
        .map_err(|e| format!("{TASKS} could not be read: {e}. It looks like this: {TASK_EXAMPLE}"))
}

/// The file without what models add of their own to a task: words about it are left aside, and `limits` is read as the estimate.
/// Any other unknown field still stops the reading: a misspelt `depends_on` must never be dropped in silence.
fn relaxed(text: &str) -> Option<serde_json::Value> {
    let mut file: serde_json::Value = serde_json::from_str(text).ok()?;
    for task in file.get_mut("tasks").and_then(|t| t.as_array_mut()).into_iter().flatten() {
        let Some(task) = task.as_object_mut() else { continue };
        task.remove("description");
        task.remove("notes");
        if !task.contains_key("estimate")
            && let Some(limits) = task.remove("limits")
        {
            task.insert("estimate".into(), limits);
        }
    }
    Some(file)
}

/// The plan is kept in the record of the work, which refuses anything that reads as a secret. A sentence about a password reads as
/// one when a word follows `password:`, so it is named here, where it can be written another way.
fn secrets_said(tasks: &[PlanTask]) -> Vec<String> {
    tasks
        .iter()
        .flat_map(|task| std::iter::once(&task.title).chain(&task.acceptance).map(move |said| (task, said)))
        .filter_map(|(task, said)| {
            let shown = ranzip_core::redact_text(said);
            (shown != *said).then(|| {
                format!(
                    "{}: “{shown}” reads as a secret written down, and secrets are never kept in a plan. Say it without a value after `password:`, `token=` and the like.",
                    task.id
                )
            })
        })
        .collect()
}

/// Parse what the architects wrote. What is missing or unreadable is a problem.
pub fn read_architecture(docs: &ArchitectureDocs) -> (Architecture, Vec<PlanTask>, Vec<String>) {
    let mut out = Architecture::default();
    let mut tasks = Vec::new();
    let mut problems = Vec::new();
    match &docs.decisions {
        Some(text) => parse_decisions(text, &mut out),
        None => problems.push(format!("{DECISIONS} is missing: write the decisions, `## D1 — Title` each.")),
    }
    match &docs.api {
        Some(text) => parse_api(text, &mut out, &mut problems),
        None => problems.push(format!("{API} is missing: close the API, or write `No API: <why>`.")),
    }
    match &docs.data_model {
        Some(text) => parse_data_model(text, &mut out, &mut problems),
        None => problems.push(format!("{DATA_MODEL} is missing: close the data model, or write `No data: <why>`.")),
    }
    match &docs.tasks {
        Some(text) => match parse_tasks(text) {
            Ok(found) => {
                problems.extend(secrets_said(&found));
                tasks = found;
            }
            Err(e) => problems.push(e),
        },
        None => {
            problems.push(format!("{TASKS} is missing: break the build into tasks. It looks like this: {TASK_EXAMPLE}"))
        }
    }
    if out.decisions.len() > MAX_ITEMS || out.endpoints.len() > MAX_ITEMS || out.entities.len() > MAX_ITEMS {
        problems.push(format!("The architecture has at most {MAX_ITEMS} decisions, endpoints and entities each."));
    }
    let mut seen = BTreeSet::new();
    let ids = out
        .decisions
        .iter()
        .map(|d| &d.id)
        .chain(out.endpoints.iter().map(|e| &e.id))
        .chain(out.entities.iter().map(|e| &e.id));
    for id in ids {
        if !seen.insert(id.clone()) {
            problems.push(format!("{id} is there twice in the architecture."));
        }
    }
    (out, tasks, problems)
}

/// What the record of the runs says of the architects.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Activity {
    /// The agents that ran.
    pub ran: BTreeSet<String>,
    /// The architects that ran after the last change asked for, when one was.
    pub ran_since_change: BTreeSet<String>,
    /// The files each of them read.
    pub read: BTreeMap<String, BTreeSet<String>>,
}

/// What the architecture is checked against.
#[derive(Clone, Debug)]
pub struct Expected<'a> {
    /// The architects of the work.
    pub architects: &'a [String],
    /// Every acceptance criterion of the requirements.
    pub criteria: &'a BTreeSet<String>,
    /// The agents of the build.
    pub builders: &'a BTreeSet<String>,
    /// The limits of each of them.
    pub limits: &'a BTreeMap<String, TaskSize>,
    /// The tasks already built, as they were.
    pub built: &'a [PlanTask],
    /// Who ran and what each read.
    pub activity: &'a Activity,
    /// The files of the copy that exist, by their path.
    pub files: &'a BTreeSet<String>,
}

/// Check what the architects wrote. When it holds, the plan it makes and what Ranzip read.
pub fn check_architecture(
    docs: &ArchitectureDocs,
    expected: &Expected<'_>,
) -> Result<(TaskPlan, Architecture), Vec<String>> {
    let (architecture, tasks, mut problems) = read_architecture(docs);
    check_decisions(&architecture, expected, &mut problems);
    let contracts = architecture.contracts();
    if docs.tasks.is_some() && !tasks.is_empty() || problems.is_empty() {
        let names: BTreeSet<String> = contracts.keys().cloned().collect();
        problems.extend(check_plan_tasks(
            &tasks,
            &PlanContext {
                criteria: expected.criteria,
                contracts: &names,
                agents: expected.builders,
                limits: expected.limits,
                built: expected.built,
            },
        ));
    }
    problems.dedup();
    if !problems.is_empty() {
        return Err(problems);
    }
    Ok((TaskPlan { tasks, contracts, ..Default::default() }, architecture))
}

fn check_decisions(architecture: &Architecture, expected: &Expected<'_>, problems: &mut Vec<String>) {
    for architect in expected.architects {
        if !expected.activity.ran.contains(architect) {
            problems.push(format!(
                "{architect} has not worked on the architecture yet: delegate its part to it with agents.delegate."
            ));
        }
    }
    let mut owners = BTreeSet::new();
    let mut based_on_requirements = false;
    for decision in &architecture.decisions {
        let id = &decision.id;
        if !expected.architects.contains(&decision.owner) {
            problems.push(format!(
                "{DECISIONS}: {id} needs `Owner:` with one of the architects ({}).",
                expected.architects.join(", ")
            ));
            continue;
        }
        owners.insert(decision.owner.as_str());
        if decision.decision.is_empty() || decision.why.is_empty() {
            problems.push(format!("{DECISIONS}: {id} needs the lines `Decision:` and `Why:`."));
        }
        if decision.based_on.is_empty() {
            problems.push(format!("{DECISIONS}: {id} needs `Based on:` with the files {} read.", decision.owner));
        }
        let read = expected.activity.read.get(&decision.owner);
        for file in &decision.based_on {
            based_on_requirements |= file == crate::design::REQUIREMENTS;
            if file.ends_with('/') {
                problems.push(format!(
                    "{DECISIONS}: {id} is based on {file}, which is a folder: name the files you read in it."
                ));
            } else if !expected.files.contains(file) {
                problems.push(format!("{DECISIONS}: {id} is based on {file}, which is not in the project."));
            } else if !read.is_some_and(|r| r.contains(file)) {
                problems.push(format!(
                    "{DECISIONS}: {id} is based on {file}, which {} has not read. Delegate to it again, to read the file with workspace.read before deciding.",
                    decision.owner
                ));
            }
        }
    }
    if architecture.decisions.is_empty() {
        problems.push(format!(
            "{DECISIONS} has no decision: write `## D1 — Title` with Owner, Based on, Decision and Why."
        ));
    } else {
        if !based_on_requirements {
            problems.push(format!("{DECISIONS}: no decision is based on docs/requirements.md."));
        }
        for architect in expected.architects {
            if !owners.contains(architect.as_str()) {
                problems.push(format!("{DECISIONS}: {architect} has no decision of its own."));
            }
        }
    }
    let settled = architecture
        .conflicts
        .iter()
        .all(|c| c.trim().trim_end_matches('.').eq_ignore_ascii_case("none") || c.contains(CHIEF_ARCHITECT));
    if !settled {
        problems.push(format!("{DECISIONS}: each conflict says `Decided by: {CHIEF_ARCHITECT}` and what was decided."));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DECISIONS_OK: &str = "\
# Decisions

## D1 — One JSON file
Owner: chief-architect
Based on: docs/requirements.md, `docs/plan.md`
Decision: Keep tickets in one file.
Why: One person, few tickets.

## Conflicts
- C1: a database or a file. Decided by: chief-architect. A file.

## Assumptions
- One process writes.
";
    const API_OK: &str = "\
| Id | Method | Path | Input | Output | Errors | Requirements |
|----|--------|------|-------|--------|--------|--------------|
| A1 | POST | /tickets | {title} | 201 ticket | 400 | R1.1 |
";
    const DATA_OK: &str = "\
## E1 — Ticket
| Field | Type | Required | Rules |
|---|---|---|---|
| id | string | yes | unique |
| title | string | yes | 1 to 100 |
";
    const TASKS_OK: &str = r#"{"tasks": [
      {"id":"T1","title":"Store","owner":"software-engineer","requirements":["R1.1"],"provides":["E1"],"acceptance":["kept"],"files":["src/store.js"],"estimate":{"steps":8,"tool_calls":12}},
      {"id":"T2","title":"Route","owner":"software-engineer","depends_on":["T1"],"provides":["A1"],"uses":["E1"],"acceptance":["201"],"files":["src/server.js"],"estimate":{"steps":8,"tool_calls":12}}
    ]}"#;

    fn docs() -> ArchitectureDocs {
        ArchitectureDocs {
            decisions: Some(DECISIONS_OK.into()),
            api: Some(API_OK.into()),
            data_model: Some(DATA_OK.into()),
            tasks: Some(TASKS_OK.into()),
        }
    }

    struct Ctx {
        architects: Vec<String>,
        criteria: BTreeSet<String>,
        builders: BTreeSet<String>,
        limits: BTreeMap<String, TaskSize>,
        activity: Activity,
        files: BTreeSet<String>,
    }

    fn ctx() -> Ctx {
        let read: BTreeSet<String> = ["docs/requirements.md".to_string(), "docs/plan.md".to_string()].into();
        Ctx {
            architects: vec![CHIEF_ARCHITECT.into()],
            criteria: ["R1.1".to_string()].into(),
            builders: ["software-engineer".to_string()].into(),
            limits: [("software-engineer".to_string(), TaskSize { steps: 40, tool_calls: 80 })].into(),
            activity: Activity {
                ran: [CHIEF_ARCHITECT.to_string()].into(),
                ran_since_change: BTreeSet::new(),
                read: [(CHIEF_ARCHITECT.to_string(), read.clone())].into(),
            },
            files: read,
        }
    }

    fn check(docs: &ArchitectureDocs, c: &Ctx) -> Result<(TaskPlan, Architecture), Vec<String>> {
        check_architecture(
            docs,
            &Expected {
                architects: &c.architects,
                criteria: &c.criteria,
                builders: &c.builders,
                limits: &c.limits,
                built: &[],
                activity: &c.activity,
                files: &c.files,
            },
        )
    }

    fn refused(docs: &ArchitectureDocs, c: &Ctx, words: &str) {
        let problems = check(docs, c).expect_err(words);
        assert!(problems.iter().any(|p| p.contains(words)), "{words}: {problems:?}");
    }

    #[test]
    fn a_closed_design_with_a_plan_that_holds_is_read() {
        let (plan, architecture) = check(&docs(), &ctx()).unwrap();
        assert_eq!(plan.tasks.len(), 2);
        assert_eq!(plan.contracts.keys().collect::<Vec<_>>(), ["A1", "E1"]);
        assert_eq!(architecture.decisions[0].based_on, ["docs/requirements.md", "docs/plan.md"]);
        assert_eq!(architecture.assumptions, ["One process writes."]);
        assert_eq!(architecture.endpoints[0].path, "/tickets");
        assert_eq!(architecture.entities[0].fields.len(), 2);
        // What a contract says is part of its hash.
        let mut other = docs();
        other.api = Some(API_OK.replace("201 ticket", "200 ticket"));
        assert_ne!(check(&other, &ctx()).unwrap().0.contracts["A1"], plan.contracts["A1"]);
    }

    #[test]
    fn what_models_add_around_a_file_name_or_a_task_does_not_stop_the_reading() {
        let mut d = docs();
        d.decisions = Some(DECISIONS_OK.replace(
            "Based on: docs/requirements.md, `docs/plan.md`",
            "Based on: docs/requirements.md (R1, R2), `docs/plan.md` (step 3)",
        ));
        d.tasks = Some(
            TASKS_OK
                .replace(r#""title":"Store","#, r#""title":"Store","description":"Keep them.","notes":"Small.","#)
                .replace(r#""files":["src/server.js"],"estimate""#, r#""files":["src/server.js"],"limits""#),
        );
        let (plan, _) = check(&d, &ctx()).unwrap();
        assert_eq!(plan.tasks[1].estimate, TaskSize { steps: 8, tool_calls: 12 });
        // A misspelt field still stops it: what a task waits for is never dropped in silence.
        d.tasks = Some(TASKS_OK.replace(r#""depends_on""#, r#""dependsOn""#));
        refused(&d, &ctx(), "unknown field `dependsOn`");
        let mut d = docs();
        d.decisions = Some(DECISIONS_OK.replace("`docs/plan.md`", "docs/screens/"));
        refused(&d, &ctx(), "is a folder: name the files");
    }

    #[test]
    fn a_decision_without_reading_the_file_or_by_nobody_is_refused() {
        let mut c = ctx();
        c.activity.read.get_mut(CHIEF_ARCHITECT).unwrap().remove("docs/plan.md");
        refused(&docs(), &c, "has not read");
        let mut c = ctx();
        c.files.remove("docs/plan.md");
        refused(&docs(), &c, "is not in the project");
        let mut c = ctx();
        c.activity.ran.clear();
        refused(&docs(), &c, "has not worked on the architecture yet");
        let mut d = docs();
        d.decisions = Some(DECISIONS_OK.replace("Owner: chief-architect", "Owner: software-engineer"));
        refused(&d, &ctx(), "needs `Owner:`");
        d.decisions = Some(DECISIONS_OK.replace("Why: One person, few tickets.", ""));
        refused(&d, &ctx(), "`Why:`");
        d.decisions =
            Some(DECISIONS_OK.replace("Based on: docs/requirements.md, `docs/plan.md`", "Based on: docs/plan.md"));
        refused(&d, &ctx(), "no decision is based on docs/requirements.md");
        d.decisions = Some(DECISIONS_OK.replace("Decided by: chief-architect. A file.", "A file."));
        refused(&d, &ctx(), "Decided by");
        d.decisions = Some("# Decisions\n".into());
        refused(&d, &ctx(), "has no decision");
    }

    #[test]
    fn every_architect_of_the_team_has_run_and_decided_something() {
        let mut c = ctx();
        c.architects.push("data-architect".into());
        refused(&docs(), &c, "data-architect has not worked");
        c.activity.ran.insert("data-architect".into());
        refused(&docs(), &c, "data-architect has no decision of its own");
    }

    #[test]
    fn missing_or_unreadable_files_are_refused_with_an_example() {
        type Break = fn(&mut ArchitectureDocs);
        let cases: [(Break, &str); 9] = [
            (|d: &mut ArchitectureDocs| d.decisions = None, "decisions.md is missing"),
            (|d: &mut ArchitectureDocs| d.api = None, "api.md is missing"),
            (|d: &mut ArchitectureDocs| d.data_model = None, "data-model.md is missing"),
            (|d: &mut ArchitectureDocs| d.tasks = None, "tasks.json is missing"),
            (|d: &mut ArchitectureDocs| d.tasks = Some("[1]".into()), "It looks like this"),
            (|d: &mut ArchitectureDocs| d.api = Some("nothing".into()), "has no endpoint"),
            (|d: &mut ArchitectureDocs| d.data_model = Some("## E1 — Ticket\n".into()), "table of its fields"),
            (|d: &mut ArchitectureDocs| d.api = Some(format!("{API_OK}| A2 | GET |\n")), "seven columns"),
            (|d: &mut ArchitectureDocs| d.api = Some(format!("{API_OK}{}", API_OK.lines().last().unwrap())), "twice"),
        ];
        for (make, words) in cases {
            let mut d = docs();
            make(&mut d);
            refused(&d, &ctx(), words);
        }
    }

    #[test]
    fn a_system_with_no_api_or_data_says_why() {
        let d = ArchitectureDocs {
            api: Some("No API: a command line tool.".into()),
            data_model: Some("- No data: nothing is kept.".into()),
            tasks: Some(r#"{"tasks":[{"id":"T1","title":"Tool","owner":"software-engineer","requirements":["R1.1"],"acceptance":["runs"]}]}"#.into()),
            ..docs()
        };
        let (plan, architecture) = check(&d, &ctx()).unwrap();
        assert!(plan.contracts.is_empty());
        assert_eq!(architecture.no_api.as_deref(), Some("a command line tool."));
    }

    #[test]
    fn a_task_that_reads_as_a_secret_is_named_with_how_to_say_it() {
        let mut d = docs();
        let tasks = d.tasks.unwrap();
        let spoken =
            tasks.replacen(r#""acceptance":["#, r#""acceptance":["A wrong password: eight or less is refused","#, 1);
        assert_ne!(spoken, tasks, "the test file has an acceptance to add to");
        d.tasks = Some(spoken);
        refused(&d, &ctx(), "reads as a secret");
    }

    #[test]
    fn a_task_too_big_is_refused_here_too() {
        let mut c = ctx();
        c.limits.insert("software-engineer".into(), TaskSize { steps: 10, tool_calls: 80 });
        refused(&docs(), &c, "too big");
    }
}
