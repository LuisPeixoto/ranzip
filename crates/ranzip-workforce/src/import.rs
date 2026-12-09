//! An org chart from a file (ADR-0072): `org/1` JSON or a CSV. A preview says, row by row, what would change; applying writes all
//! of it or none, and only what was shown. Agents and teams are never created, and nobody is removed.

use std::collections::{BTreeMap, BTreeSet};

use ranzip_core::{
    AgentSlug, AutonomyLevel, Department, Error, MAX_WORKERS, ModelClass, OrgEventKind, OrgSettings, Rank, Result,
    Worker, WorkerKind, canonical_hash, validate_org,
};
use serde::{Deserialize, Serialize};

use crate::service::WorkforceService;

/// The format name of the JSON file.
pub const FORMAT: &str = "org/1";
/// The CSV's first line, exactly.
pub const CSV_HEADER: [&str; 5] = ["name", "role", "department", "reports_to", "kind"];
/// The largest file that is read.
pub const MAX_FILE_BYTES: usize = 1024 * 1024;

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidInput(message.into())
}

/// An organisation as a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OrgFile {
    /// The format and its version.
    pub ranzip: String,
    /// Departments the chart needs; the missing ones are added.
    #[serde(default)]
    pub departments: Vec<Department>,
    /// The workers.
    pub workers: Vec<FileWorker>,
}

/// One worker in a file. What is absent stays as it is, or takes the usual value for a new worker.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileWorker {
    /// The agent or team: its short name, or what people call it.
    pub agent: String,
    /// Agent (the default) or team.
    #[serde(default)]
    pub kind: WorkerKind,
    /// What it does.
    pub role: String,
    /// Its department's short name or name.
    pub department: String,
    /// Who it answers to; absent, empty or `you` for you.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<String>,
    /// A virtual manager.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<bool>,
    /// Its level.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub autonomy: Option<AutonomyLevel>,
    /// The most it may spend in a week.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weekly_budget_micros: Option<u64>,
    /// The most active time for a task.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_time_ms: Option<u64>,
    /// What always asks.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub still_ask: Option<Vec<String>>,
    /// How much responsibility it carries (ADR-0097).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<Rank>,
    /// The class of model it works with.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<ModelClass>,
    /// A model it prefers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

/// What an import would do with one row.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum RowAction {
    /// Nothing changes.
    None,
    /// A worker changes.
    Update,
    /// An agent is hired.
    Hire,
    /// A team is hired.
    HireTeam,
    /// The row cannot be applied.
    Error,
}

/// What a person may want to look at before it changes.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ChangedField {
    /// The autonomy level.
    Level,
    /// The weekly budget, in millionths of a dollar.
    Budget,
    /// What always asks.
    StillAsk,
    /// Whether it plans and reports.
    Manager,
    /// The time for a task, in minutes.
    TaskTime,
    /// How much responsibility it carries.
    Rank,
    /// The class of model it works with.
    Class,
    /// The model it prefers.
    Model,
}

/// A value before and after; none means no limit or nothing, and a hire has no value before.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct RowChange {
    /// What changes.
    pub field: ChangedField,
    /// Its value now.
    pub before: Option<String>,
    /// Its value after.
    pub after: Option<String>,
}

/// One row of the preview.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PreviewRow {
    /// What people call it.
    pub name: String,
    /// What it does.
    pub role: String,
    /// Its department's name.
    pub department: String,
    /// Who it answers to: a name, or empty for you.
    pub reports_to: String,
    /// What would happen.
    pub action: RowAction,
    /// What is wrong, for a row that cannot be applied.
    pub problem: Option<String>,
    /// Changes to what it may do and spend, which the table does not show otherwise.
    pub changes: Vec<RowChange>,
}

/// What reading a file would do.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OrgPreview {
    /// The rows, in the file's order.
    pub rows: Vec<PreviewRow>,
    /// Departments that would be added.
    pub new_departments: Vec<String>,
    /// How many workers would be hired or changed.
    pub changes: usize,
    /// What is wrong with the organisation as a whole.
    pub problem: Option<String>,
    /// Names this preview: applying is refused when the plan is no longer this one.
    pub fingerprint: String,
}

impl OrgPreview {
    /// Whether it can be applied.
    pub fn valid(&self) -> bool {
        self.problem.is_none() && self.rows.iter().all(|r| r.action != RowAction::Error)
    }
}

/// Read the lines of a CSV: quoted fields may hold commas, quotes (doubled) and line breaks.
pub fn parse_csv(text: &str) -> Result<Vec<Vec<String>>> {
    let mut rows = Vec::new();
    let mut row = Vec::new();
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '"' if quoted && chars.peek() == Some(&'"') => {
                field.push('"');
                chars.next();
            }
            '"' if quoted => quoted = false,
            '"' if field.is_empty() => quoted = true,
            ',' if !quoted => row.push(std::mem::take(&mut field)),
            '\r' if !quoted && chars.peek() == Some(&'\n') => {}
            '\n' if !quoted => {
                row.push(std::mem::take(&mut field));
                rows.push(std::mem::take(&mut row));
                if rows.len() > MAX_WORKERS + 1 {
                    return Err(invalid(format!("An organisation has at most {MAX_WORKERS} workers.")));
                }
            }
            c => field.push(c),
        }
    }
    if quoted {
        return Err(invalid("A quoted field is not closed."));
    }
    if !field.is_empty() || !row.is_empty() {
        row.push(field);
        rows.push(row);
    }
    rows.retain(|r| r.iter().any(|f| !f.trim().is_empty()));
    Ok(rows)
}

/// Read a file: JSON when it starts with a brace, else CSV.
pub fn parse(text: &str) -> Result<OrgFile> {
    if text.len() > MAX_FILE_BYTES {
        return Err(invalid("An org file is at most 1 MB."));
    }
    let file = if text.trim_start().starts_with('{') {
        let file: OrgFile = serde_json::from_str(text).map_err(|e| invalid(format!("This is not an org file: {e}")))?;
        if file.ranzip != FORMAT {
            return Err(invalid(format!("This file is “{}”; this version of Ranzip reads “{FORMAT}”.", file.ranzip)));
        }
        file
    } else {
        let mut rows = parse_csv(text)?.into_iter();
        let header: Vec<String> = rows.next().unwrap_or_default().iter().map(|h| h.trim().to_lowercase()).collect();
        if header != CSV_HEADER {
            return Err(invalid(format!("The first line of the CSV is exactly: {}", CSV_HEADER.join(","))));
        }
        let mut workers = Vec::new();
        for (index, row) in rows.enumerate() {
            let [name, role, department, reports_to, kind] = <[String; 5]>::try_from(row)
                .map_err(|_| invalid(format!("Line {} does not have {} fields.", index + 2, CSV_HEADER.len())))?;
            let kind = match kind.trim().to_lowercase().as_str() {
                "" | "agent" => WorkerKind::Agent,
                "team" => WorkerKind::Team,
                other => return Err(invalid(format!("Line {}: “{other}” is not agent or team.", index + 2))),
            };
            workers.push(FileWorker {
                agent: name,
                kind,
                role,
                department,
                reports_to: Some(reports_to),
                ..FileWorker::default()
            });
        }
        OrgFile { ranzip: FORMAT.into(), departments: Vec::new(), workers }
    };
    if file.workers.len() > MAX_WORKERS {
        return Err(invalid(format!("An organisation has at most {MAX_WORKERS} workers.")));
    }
    Ok(file)
}

/// What exists here, by short name, with what people call it.
#[derive(Default)]
struct Names {
    agents: BTreeMap<AgentSlug, String>,
    teams: BTreeMap<AgentSlug, String>,
}

impl Names {
    fn of(&self, kind: WorkerKind) -> &BTreeMap<AgentSlug, String> {
        match kind {
            WorkerKind::Agent => &self.agents,
            WorkerKind::Team => &self.teams,
        }
    }

    /// By short name first, else by the one name that matches.
    fn find(&self, kind: WorkerKind, text: &str) -> Option<AgentSlug> {
        let text = text.trim();
        let found = self.of(kind);
        if let Some((slug, _)) = found.iter().find(|(slug, _)| slug.as_str().eq_ignore_ascii_case(text)) {
            return Some(slug.clone());
        }
        let mut matching = found.iter().filter(|(_, name)| name.to_lowercase() == text.to_lowercase());
        match (matching.next(), matching.next()) {
            (Some((slug, _)), None) => Some(slug.clone()),
            _ => None,
        }
    }

    fn label(&self, slug: &AgentSlug) -> String {
        self.agents.get(slug).or_else(|| self.teams.get(slug)).cloned().unwrap_or_else(|| slug.to_string())
    }
}

struct Plan {
    preview: OrgPreview,
    settings: OrgSettings,
    writes: Vec<(Worker, Option<u64>)>,
}

/// How one field of a worker is read for the preview.
type Read = fn(&Worker) -> Option<String>;

/// What a change does to what a worker may do and spend.
fn widening(before: Option<&Worker>, after: &Worker) -> Vec<RowChange> {
    let level: Read = |w| Some(w.autonomy.as_str().to_string());
    let budget: Read = |w| w.weekly_budget_micros.map(|m| m.to_string());
    let asks: Read = |w| (!w.still_ask.is_empty()).then(|| w.still_ask.join(", "));
    let manager: Read = |w| Some(w.manager.to_string());
    let minutes: Read = |w| Some((w.task_time_ms / 60_000).to_string());
    let rank: Read = |w| w.rank.map(|r| r.as_str().to_string());
    let class: Read = |w| w.class.map(|c| c.as_str().to_string());
    let model: Read = |w| w.model.clone();
    let fields: [(ChangedField, Read); 8] = [
        (ChangedField::Level, level),
        (ChangedField::Budget, budget),
        (ChangedField::StillAsk, asks),
        (ChangedField::Manager, manager),
        (ChangedField::TaskTime, minutes),
        (ChangedField::Rank, rank),
        (ChangedField::Class, class),
        (ChangedField::Model, model),
    ];
    fields
        .into_iter()
        .filter_map(|(field, read)| {
            let new = read(after);
            match before {
                // For a hire, what it starts with: its level, its money and whether it manages.
                None => (matches!(field, ChangedField::Level | ChangedField::Budget)
                    || (field == ChangedField::Manager && after.manager)
                    || (matches!(field, ChangedField::Rank | ChangedField::Class | ChangedField::Model)
                        && new.is_some()))
                .then_some(RowChange { field, before: None, after: new }),
                Some(old) => {
                    let old = read(old);
                    (old != new).then_some(RowChange { field, before: old, after: new })
                }
            }
        })
        .collect()
}

impl WorkforceService {
    async fn names(&self) -> Result<Names> {
        let mut names = Names::default();
        for agent in self.agents.agents(&self.tenant, false).await? {
            let version = self.agents.version(&self.tenant, agent.id, agent.current_version).await?;
            let name = version.map_or_else(|| agent.slug.to_string(), |v| v.spec.name);
            names.agents.insert(agent.slug, name);
        }
        for team in self.agents.teams(&self.tenant).await? {
            names.teams.insert(team.slug, team.name);
        }
        Ok(names)
    }

    async fn plan_org(&self, text: &str) -> Result<Plan> {
        let file = parse(text)?;
        let names = self.names().await?;
        let mut settings = self.org.settings(&self.tenant).await?;
        let stored = self.org.workers(&self.tenant).await?;
        let mut new_departments = Vec::new();
        for department in file.departments {
            if !settings.departments.iter().any(|d| d.slug == department.slug) {
                new_departments.push(department.name.clone());
                // A lead is set once its workers are in.
                settings.departments.push(department);
            }
        }
        let department_of = |settings: &OrgSettings, text: &str| {
            let text = text.trim().to_lowercase();
            settings.departments.iter().find(|d| d.slug == text || d.name.to_lowercase() == text).cloned()
        };

        // First who each row is, so rows may report to others that the file hires.
        let ids: Vec<Option<AgentSlug>> = file.workers.iter().map(|w| names.find(w.kind, &w.agent)).collect();
        let mut seen = BTreeSet::new();
        let mut after: BTreeMap<AgentSlug, Worker> = stored.iter().map(|w| (w.agent.clone(), w.clone())).collect();
        let mut rows = Vec::new();
        let mut writes = Vec::new();
        let now = self.now();
        for (row, id) in file.workers.iter().zip(&ids) {
            let boss_text = row.reports_to.as_deref().map(str::trim).unwrap_or_default();
            let mut preview = PreviewRow {
                name: id.as_ref().map_or_else(|| row.agent.trim().to_string(), |s| names.label(s)),
                role: row.role.trim().to_string(),
                department: row.department.trim().to_string(),
                reports_to: boss_text.to_string(),
                action: RowAction::Error,
                problem: None,
                changes: Vec::new(),
            };
            let result = (|| -> std::result::Result<(Option<&Worker>, Worker), String> {
                let id = id.clone().ok_or_else(|| {
                    let what = if row.kind == WorkerKind::Team { "team" } else { "agent" };
                    format!("{} is not an {what} here.", row.agent.trim()).replace("an team", "a team")
                })?;
                if !seen.insert(id.clone()) {
                    return Err(format!("{id} is in the file twice."));
                }
                let before = stored.iter().find(|w| w.agent == id);
                if before.is_some_and(|w| w.kind != row.kind) {
                    return Err(format!("{id} is already a worker of the other kind."));
                }
                let department = department_of(&settings, &row.department)
                    .ok_or_else(|| format!("There is no department {}.", row.department.trim()))?;
                let reports_to = if boss_text.is_empty() || boss_text.eq_ignore_ascii_case("you") {
                    None
                } else {
                    let boss = names
                        .find(WorkerKind::Agent, boss_text)
                        .filter(|b| stored.iter().any(|w| &w.agent == b) || ids.iter().flatten().any(|i| i == b))
                        .ok_or_else(|| format!("{boss_text} is not a worker here or in the file."))?;
                    Some(boss)
                };
                let mut worker = match before {
                    Some(w) => w.clone(),
                    None => {
                        let mut w = Worker::new(self.tenant.clone(), id.clone(), "", department.slug.clone(), now);
                        w.kind = row.kind;
                        w.autonomy = settings.default_level;
                        w
                    }
                };
                worker.role = row.role.trim().to_string();
                worker.department = department.slug.clone();
                worker.reports_to = reports_to;
                worker.manager = row.manager.unwrap_or(worker.manager);
                worker.autonomy = row.autonomy.unwrap_or(worker.autonomy);
                worker.weekly_budget_micros = row.weekly_budget_micros.or(worker.weekly_budget_micros);
                worker.task_time_ms = row.task_time_ms.unwrap_or(worker.task_time_ms);
                worker.still_ask = row.still_ask.clone().unwrap_or(worker.still_ask);
                worker.rank = row.rank.or(worker.rank);
                worker.class = row.class.or(worker.class);
                worker.model = row.model.clone().or(worker.model);
                worker.validate().map_err(|e| e.to_string())?;
                preview.department = department.name;
                preview.reports_to = worker.reports_to.as_ref().map(|b| names.label(b)).unwrap_or_default();
                Ok((before, worker))
            })();
            match result {
                Ok((before, mut worker)) => {
                    preview.action = match before {
                        Some(b) if *b == worker => RowAction::None,
                        Some(_) => RowAction::Update,
                        None if worker.kind == WorkerKind::Team => RowAction::HireTeam,
                        None => RowAction::Hire,
                    };
                    if preview.action != RowAction::None {
                        preview.changes = widening(before, &worker);
                        let expected = before.map(|b| b.revision);
                        worker.updated_at = now;
                        after.insert(worker.agent.clone(), worker.clone());
                        writes.push((worker, expected));
                    }
                }
                Err(problem) => preview.problem = Some(problem),
            }
            rows.push(preview);
        }

        // The rules of the organisation hold for the whole result, not row by row.
        let all: Vec<Worker> = after.into_values().collect();
        let problem = if rows.iter().any(|r| r.action == RowAction::Error) {
            None
        } else {
            validate_org(&settings, &all).err().map(|e| e.to_string())
        };
        // What the person approves is what is written: the times of the plan are left out.
        let shown: Vec<_> = writes
            .iter()
            .map(|(w, expected)| {
                let mut w = w.clone();
                (w.hired_at, w.updated_at) = (Default::default(), Default::default());
                (w, *expected)
            })
            .collect();
        let fingerprint = canonical_hash(
            &serde_json::to_value((&shown, &settings.departments)).map_err(|e| Error::Storage(e.to_string()))?,
        );
        let preview = OrgPreview { changes: writes.len(), rows, new_departments, problem, fingerprint };
        Ok(Plan { preview, settings, writes })
    }

    /// What reading a file would do, without writing anything.
    pub async fn preview_org(&self, text: &str) -> Result<OrgPreview> {
        Ok(self.plan_org(text).await?.preview)
    }

    /// Apply the file that was previewed: every change or none, and only while the plan is still the one with `fingerprint`.
    pub async fn import_org(&self, text: &str, fingerprint: &str, by: &str) -> Result<OrgPreview> {
        let _lock = self.gate.lock().await;
        let Plan { preview, settings, writes } = self.plan_org(text).await?;
        if preview.fingerprint != fingerprint {
            return Err(invalid("The organisation or the file changed since you looked. Look again before applying."));
        }
        if !preview.valid() {
            return Err(invalid("Fix every row before applying."));
        }
        let events: Vec<_> = writes
            .iter()
            .map(|(w, expected)| {
                let (kind, text) = match expected {
                    None => (OrgEventKind::Hired, format!("{} was hired from a file, at {}", w.agent, w.autonomy)),
                    Some(_) => (OrgEventKind::Edited, format!("{} was changed from a file", w.agent)),
                };
                self.draft(kind, Some(&w.agent), text, by, None)
            })
            .collect();
        if !self.org.apply_org(&self.tenant, &settings, &writes, &events).await? {
            return Err(invalid("Somebody changed a worker just now. Look again before applying."));
        }
        Ok(preview)
    }

    /// The organisation as a file.
    pub async fn export_org(&self) -> Result<String> {
        let settings = self.org.settings(&self.tenant).await?;
        let file = OrgFile {
            ranzip: FORMAT.into(),
            departments: settings.departments.into_iter().map(|d| Department { lead: None, ..d }).collect(),
            workers: self
                .org
                .workers(&self.tenant)
                .await?
                .into_iter()
                .map(|w| FileWorker {
                    agent: w.agent.to_string(),
                    kind: w.kind,
                    role: w.role,
                    department: w.department,
                    reports_to: w.reports_to.map(|b| b.to_string()),
                    manager: Some(w.manager),
                    autonomy: Some(w.autonomy),
                    weekly_budget_micros: w.weekly_budget_micros,
                    task_time_ms: Some(w.task_time_ms),
                    still_ask: Some(w.still_ask),
                    rank: w.rank,
                    class: w.class,
                    model: w.model,
                })
                .collect(),
        };
        let mut text = serde_json::to_string_pretty(&file).map_err(|e| Error::Storage(e.to_string()))?;
        text.push('\n');
        Ok(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_csv_reads_quotes_and_line_breaks_and_refuses_what_is_open() {
        let rows = parse_csv("a,b\r\n\"x, y\",\"say \"\"hi\"\"\nthere\"\n\n").unwrap();
        assert_eq!(rows, vec![vec!["a".to_string(), "b".into()], vec!["x, y".into(), "say \"hi\"\nthere".into()]]);
        assert!(parse_csv("a,\"b").is_err());
        assert!(parse("name,role\nx,y\n").unwrap_err().to_string().contains("first line"));
    }
}
