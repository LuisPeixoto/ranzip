//! The tools the assistant reads the platform with (ADR-0090). None changes anything. Each needs the right to read the
//! platform, which only the assistant's run is given and no access entry can ask for, so naming one of these tools in
//! another agent gives it nothing. What comes back is bounded before it is serialized and has secrets taken out. The
//! runtime hands every tool result to the model as untrusted data; free text written by people, models or other programs
//! is also marked field by field. Nothing here reads a run into a task, so reading never changes or starts anything.

use std::collections::BTreeMap;
use std::sync::{Arc, Weak};

use async_trait::async_trait;
use ranzip_agents::ModelResolver;
use ranzip_core::plan::{Plan, PlanFilter, PlanStore};
use ranzip_core::untrusted::wrap_data;
use ranzip_core::{
    Action, AgentSlug, ApprovalStatus, Clock, Execution, ExecutionEngine, ExecutionId, ExecutionState, Grants,
    ListFilter, Permission, PlanId, ProjectKey, TaskKey, TaskState, TenantId, Timestamp, Tool, ToolAnnotations,
    ToolContext, ToolError, ToolSource, ToolSpec, redact,
};
use ranzip_hub::Hub;
use ranzip_projects::{ProjectService, TaskView};
use ranzip_providers::{KeyStatus, ProviderStatus};
use ranzip_workflows::WorkflowService;
use ranzip_workforce::WorkforceService;
use serde::Serialize;
use serde_json::{Map, Value, json};

use crate::catalogue;

/// The resource a run must be allowed to read to use these tools. Only the assistant's run is given it.
pub const PLATFORM: &str = "platform:ranzip";

/// The most rows one list returns.
const MOST_ROWS: usize = 100;
/// The most bytes of rows one list returns.
const ROWS_BYTES: usize = 20 * 1024;
/// The most bytes of rows each part of a reply with several lists returns.
const PART_BYTES: usize = 6 * 1024;
/// The most bytes of a short text: a description, a title, a note.
const SHORT: usize = 200;
/// The most bytes of one entry of a list the model may send back, such as an access entry.
const ENTRY: usize = 400;
/// The most bytes of a long text: instructions, a prompt, a result.
const LONG: usize = 6_000;
/// The most runs counted or searched at once.
const MANY_RUNS: usize = 1_000;
/// The longest period a report covers, in days.
const REPORT_DAYS: u64 = 90;
const DAY: i64 = 86_400_000;

/// The model providers as they are configured now.
pub type ProviderList = Arc<dyn Fn() -> Result<Vec<ProviderStatus>, String> + Send + Sync>;

/// What the read tools look at.
pub struct Platform {
    /// The owner.
    pub tenant: TenantId,
    /// Agents, teams, servers and connections.
    pub hub: Arc<Hub>,
    /// Projects and tasks.
    pub projects: Arc<ProjectService>,
    /// Workflows.
    pub workflows: WorkflowService,
    /// Workers.
    pub workforce: Arc<WorkforceService>,
    /// The work agents do in rounds, inside an envelope.
    pub work: Arc<ranzip_work::WorkService>,
    /// Runs.
    pub executions: Arc<dyn ExecutionEngine>,
    /// Plans.
    pub plans: Arc<dyn PlanStore>,
    /// Model providers.
    pub providers: ProviderList,
    /// Which models can answer.
    pub resolver: Arc<dyn ModelResolver>,
    /// The time.
    pub clock: Arc<dyn Clock>,
    /// What the ledger says: spend, quality, savings and estimates.
    pub reports: Arc<ranzip_workforce::Reports>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Describe,
    AgentsList,
    AgentsGet,
    TeamsList,
    TeamsGet,
    WorkflowsList,
    WorkflowsGet,
    ProjectsList,
    ProjectsBoard,
    ProjectsTask,
    WorkersList,
    IntegrationsList,
    ProvidersList,
    RunsActive,
    RunsGet,
    RunsTree,
    InboxList,
    Report,
    PlansList,
    PlansGet,
    WorksList,
    WorksGet,
    UsageReport,
    OrgStructure,
}

impl Op {
    const ALL: [Op; 24] = [
        Op::Describe,
        Op::AgentsList,
        Op::AgentsGet,
        Op::TeamsList,
        Op::TeamsGet,
        Op::WorkflowsList,
        Op::WorkflowsGet,
        Op::ProjectsList,
        Op::ProjectsBoard,
        Op::ProjectsTask,
        Op::WorkersList,
        Op::IntegrationsList,
        Op::ProvidersList,
        Op::RunsActive,
        Op::RunsGet,
        Op::RunsTree,
        Op::InboxList,
        Op::Report,
        Op::PlansList,
        Op::PlansGet,
        Op::WorksList,
        Op::WorksGet,
        Op::UsageReport,
        Op::OrgStructure,
    ];

    fn id(self) -> &'static str {
        match self {
            Op::Describe => "platform.describe",
            Op::AgentsList => "agents.list",
            Op::AgentsGet => "agents.get",
            Op::TeamsList => "teams.list",
            Op::TeamsGet => "teams.get",
            Op::WorkflowsList => "workflows.list",
            Op::WorkflowsGet => "workflows.get",
            Op::ProjectsList => "projects.list",
            Op::ProjectsBoard => "projects.board",
            Op::ProjectsTask => "projects.task",
            Op::WorkersList => "workers.list",
            Op::IntegrationsList => "integrations.list",
            Op::ProvidersList => "providers.list",
            Op::RunsActive => "runs.active",
            Op::RunsGet => "runs.get",
            Op::RunsTree => "runs.tree",
            Op::InboxList => "inbox.list",
            Op::Report => "report",
            Op::PlansList => "plans.list",
            Op::PlansGet => "plans.get",
            Op::WorksList => "works.list",
            Op::WorksGet => "works.get",
            Op::UsageReport => "usage.report",
            Op::OrgStructure => "org.structure",
        }
    }

    /// What it does, as the catalogue says it.
    fn about(self) -> &'static str {
        catalogue::read_tools().find(|(id, _)| *id == self.id()).map_or("", |(_, what)| what)
    }

    /// Its arguments, and which of them are needed.
    fn arguments(self) -> (Value, &'static [&'static str]) {
        let one = |name: &str, what: &str| {
            let mut properties = Map::new();
            properties.insert(name.into(), json!({"type": "string", "description": what}));
            Value::Object(properties)
        };
        match self {
            Op::AgentsList => (json!({"archived": {"type": "boolean", "description": "Also the archived ones."}}), &[]),
            Op::AgentsGet => (one("agent", "The agent's slug."), &["agent"]),
            Op::TeamsGet => (one("team", "The team's slug."), &["team"]),
            Op::WorkflowsGet => (one("workflow", "The workflow's slug."), &["workflow"]),
            Op::ProjectsBoard => (one("project", "The project's key."), &["project"]),
            Op::ProjectsTask => (one("task", "The task's key, such as SITE-3."), &["task"]),
            Op::RunsGet | Op::RunsTree => (one("run", "The run's id."), &["run"]),
            Op::UsageReport => (
                json!({
                    "view": {"type": "string", "enum": ["spend", "quality", "savings", "estimate"],
                             "description": "What to read: spend (default), how each model did, where a cheaper class did as well, or what a kind of task costs."},
                    "by": {"type": "string", "enum": ["agent", "team", "project", "work", "activity", "model", "provider"],
                           "description": "For spend: what to group by. model when left out."},
                    "days": {"type": "integer", "minimum": 1, "maximum": REPORT_DAYS, "description": "How many days back. 7 for spend and 30 for the rest when left out."},
                    "kind": {"type": "string", "enum": ["plan", "research", "code", "review", "write", "operate", "other"],
                             "description": "For an estimate: the kind of activity."},
                    "complexity": {"type": "string", "enum": ["low", "medium", "high"], "description": "For an estimate: how hard. Any when left out."}
                }),
                &[],
            ),
            Op::Report => {
                let days = json!({
                    "type": "integer", "minimum": 1, "maximum": REPORT_DAYS,
                    "description": "How many days back. 7 when left out.",
                });
                (json!({ "days": days }), &[])
            }
            Op::PlansList => (
                json!({
                    "all": {"type": "boolean", "description": "Plans of every conversation, not only this one."},
                    "open": {"type": "boolean", "description": "Only the plans that still want something."},
                }),
                &[],
            ),
            Op::PlansGet => (one("plan", "The plan's id."), &["plan"]),
            Op::WorksList => (
                json!({
                    "all": {"type": "boolean", "description": "Work of every conversation, not only this one."},
                    "open": {"type": "boolean", "description": "Only the work that is not over."},
                }),
                &[],
            ),
            Op::WorksGet => (one("work", "The work's id."), &["work"]),
            _ => (json!({}), &[]),
        }
    }
}

/// Whether the id is one of the read tools, which only the assistant can use.
pub(crate) fn is_read_tool(id: &str) -> bool {
    Op::ALL.iter().any(|op| op.id() == id)
}

/// What the assistant's run is allowed: these tools, and reading the platform.
pub fn platform_grants() -> Grants {
    Op::ALL.into_iter().fold(Grants::none().with(Permission::new(Action::Read, PLATFORM)), |grants, op| {
        grants.with(Permission::new(Action::UseTool, op.id()))
    })
}

/// The read tools. They hold the platform weakly, so registering them does not keep it alive.
pub fn platform_tools(platform: Weak<Platform>) -> Vec<Arc<dyn Tool>> {
    Op::ALL
        .into_iter()
        .map(|op| {
            let (properties, required) = op.arguments();
            let mut spec = ToolSpec::new(
                op.id(),
                op.id().replace('.', " "),
                op.about(),
                json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false}),
            );
            spec.source = ToolSource::Builtin;
            // Stated on the tool as well as checked in the call, so the policy refuses a run without it.
            spec.required_permissions = vec![Permission::new(Action::Read, PLATFORM)];
            // No other run is shown it.
            spec.reserved = true;
            spec.timeout_ms = 30_000;
            spec.annotations = ToolAnnotations::safe_read();
            Arc::new(ReadTool { platform: platform.clone(), op, spec }) as Arc<dyn Tool>
        })
        .collect()
}

struct ReadTool {
    platform: Weak<Platform>,
    op: Op,
    spec: ToolSpec,
}

#[async_trait]
impl Tool for ReadTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        if !ctx.grants.allows(&Permission::new(Action::Read, PLATFORM)) {
            return Err(failed("Only the assistant may read the platform."));
        }
        let platform = self.platform.upgrade().ok_or_else(|| failed("Ranzip is closing."))?;
        if ctx.tenant != platform.tenant {
            return Err(failed("This run belongs to someone else."));
        }
        platform.read(self.op, ctx, &args).await.map(scrub)
    }
}

/// A refusal or a failure, with secrets taken out of what it quotes.
pub(crate) fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(clean(&message.into(), LONG / 3))
}

/// A failure of one of the services, in its own sentence.
pub(crate) fn because(error: impl std::fmt::Display) -> ToolError {
    failed(error.to_string())
}

fn word<'a>(args: &'a Value, name: &str) -> Result<&'a str, ToolError> {
    args.get(name).and_then(Value::as_str).ok_or_else(|| failed(format!("{name} is missing.")))
}

fn flag(args: &Value, name: &str) -> bool {
    args.get(name).and_then(Value::as_bool).unwrap_or(false)
}

fn run_id(text: &str) -> Result<ExecutionId, ToolError> {
    text.parse().map_err(|_| failed(format!("“{}” is not a run id.", clean(text, SHORT))))
}

/// Text with secrets and control characters taken out, cut to `most` bytes. Secrets go first, so a cut never leaves half
/// of one.
pub(crate) fn clean(text: &str, most: usize) -> String {
    let text = match redact(Value::String(text.to_string())) {
        Value::String(text) => text,
        other => other.to_string(),
    };
    let mut text: String =
        text.chars().map(|c| if c.is_control() && !matches!(c, '\n' | '\t') { ' ' } else { c }).collect();
    if text.len() > most {
        let mut end = most;
        while !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
        text.push_str("… (cut)");
    }
    text
}

fn cleaned(texts: &[String]) -> Vec<String> {
    texts.iter().map(|text| clean(text, ENTRY)).collect()
}

/// A last pass over every string that was not marked as data. The marked ones were cleaned before the tag went around
/// them, and cleaning them again could eat the closing tag.
fn scrub(value: Value) -> Value {
    match value {
        Value::String(text) if text.starts_with("<data ") => Value::String(text),
        text @ Value::String(_) => redact(text),
        Value::Array(items) => Value::Array(items.into_iter().map(scrub).collect()),
        Value::Object(fields) => Value::Object(fields.into_iter().map(|(name, v)| (name, scrub(v))).collect()),
        other => other,
    }
}

/// A definition as one marked string. Secrets are taken out while it still has its fields, where they can be recognized.
fn definition<T: Serialize>(source: &str, value: &T, most: usize) -> String {
    data(source, &redact(plain(value)).to_string(), most)
}

/// What the runs cost. As on the Workforce screen, only runs nobody else started are added: a parent's usage takes in
/// what its children used once they ended.
fn spent(runs: &[Execution]) -> u64 {
    runs.iter().filter(|r| r.parent.is_none()).fold(0, |sum, r| sum.saturating_add(r.usage.cost_micros))
}

/// Text somebody else wrote, marked as data.
fn data(source: &str, text: &str, most: usize) -> String {
    wrap_data(source, &clean(text, most))
}

/// As many rows as fit in `budget` bytes of JSON, and how many were left out.
fn fit(rows: Vec<Value>, budget: usize) -> (Vec<Value>, usize) {
    let total = rows.len();
    let mut used = 0;
    let kept: Vec<Value> = rows
        .into_iter()
        .take(MOST_ROWS)
        .filter(|row| {
            let size = row.to_string().len() + 1;
            let fits = used + size <= budget;
            if fits {
                used += size;
            }
            fits
        })
        .collect();
    let omitted = total - kept.len();
    (kept, omitted)
}

/// One list under `name`, with how many rows were left out. Only the rows that may be shown are built.
fn listing<T>(name: &str, items: &[T], row: impl Fn(&T) -> Value) -> Value {
    let (rows, _) = fit(items.iter().take(MOST_ROWS).map(row).collect(), ROWS_BYTES);
    let mut out = Map::new();
    out.insert("omitted".into(), (items.len() - rows.len()).into());
    out.insert(name.to_string(), Value::Array(rows));
    Value::Object(out)
}

fn plain<T: Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn when(at: Timestamp) -> String {
    at.to_rfc3339()
}

fn slugs(slugs: &[AgentSlug]) -> Vec<String> {
    slugs.iter().map(AgentSlug::to_string).collect()
}

fn task_row(view: &TaskView) -> Value {
    let task = &view.task;
    json!({
        "key": task.key.to_string(),
        "title": data("task.title", &task.title, SHORT),
        "state": plain(&task.state),
        "priority": plain(&task.priority),
        "assignee": plain(&task.assignee),
        "due": plain(&task.due),
        "blocked_by": view.blocked_by.iter().map(ToString::to_string).collect::<Vec<_>>(),
        "needs_you": plain(&view.needs_you),
        "working": view.working,
    })
}

fn run_row(run: &Execution) -> Value {
    json!({
        "id": run.id.to_string(),
        "agent": run.agent.as_ref().map(|a| a.slug.to_string()),
        "state": plain(&run.state),
        "prompt": data("run.prompt", &run.request.prompt, SHORT),
        "created_at": when(run.created_at),
        "parent": run.parent.map(|p| p.to_string()),
        "cost_micros": run.usage.cost_micros,
    })
}

fn plan_row(plan: &Plan) -> Value {
    json!({
        "id": plan.id.to_string(),
        "title": data("plan.title", &plan.title, SHORT),
        "status": plan.status.as_str(),
        "conversation": plan.conversation.to_string(),
        "step_count": plan.steps.len(),
        "steps_over": plan.steps.iter().filter(|s| s.status.is_over()).count(),
        "created_at": when(plan.created_at),
    })
}

fn work_row(work: &ranzip_core::Work) -> Value {
    let (cost, time, rounds) = work.spent();
    json!({
        "id": work.id.to_string(),
        "title": data("work.title", &work.title, SHORT),
        "kind": plain(&work.kind),
        "status": work.status.as_str(),
        "note": work.note.as_ref().map(|n| data("work.note", n, SHORT)),
        "conversation": work.conversation.as_ref().map(ToString::to_string),
        "rounds": rounds,
        "cost_micros": cost,
        "active_ms": time,
        "open_questions": work.open_decisions().len(),
        "updated_at": when(work.updated_at),
    })
}

impl Platform {
    async fn read(&self, op: Op, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        match op {
            Op::Describe => self.describe(ctx).await,
            Op::AgentsList => self.agent_list(flag(args, "archived")).await,
            Op::AgentsGet => self.agent(word(args, "agent")?).await,
            Op::TeamsList => self.team_list().await,
            Op::TeamsGet => self.team(word(args, "team")?).await,
            Op::WorkflowsList => self.workflow_list().await,
            Op::WorkflowsGet => self.workflow(word(args, "workflow")?).await,
            Op::ProjectsList => self.project_list().await,
            Op::ProjectsBoard => self.board(word(args, "project")?).await,
            Op::ProjectsTask => self.task(word(args, "task")?).await,
            Op::WorkersList => self.worker_list().await,
            Op::IntegrationsList => self.integrations().await,
            Op::ProvidersList => self.provider_list(),
            Op::RunsActive => Ok(listing("runs", &self.active(ctx).await?, run_row)),
            Op::RunsGet => self.run(run_id(word(args, "run")?)?).await,
            Op::RunsTree => self.tree(run_id(word(args, "run")?)?).await,
            Op::InboxList => self.inbox(ctx).await,
            Op::Report => self.report(args).await,
            Op::PlansList => self.plan_list(ctx, args).await,
            Op::PlansGet => self.plan(word(args, "plan")?).await,
            Op::WorksList => self.work_list(ctx, args).await,
            Op::WorksGet => self.work(word(args, "work")?).await,
            Op::UsageReport => self.usage_report(args).await,
            Op::OrgStructure => self.org_structure().await,
        }
    }

    async fn describe(&self, ctx: &ToolContext) -> Result<Value, ToolError> {
        let open = PlanFilter { open: true, limit: usize::MAX, ..PlanFilter::default() };
        let mut out = catalogue::describe();
        out["now"] = json!({
            "agents": self.hub.agent_cards(false).await.map_err(because)?.len(),
            "teams": self.hub.teams().await.map_err(because)?.len(),
            "workflows": self.workflows.cards().await.map_err(because)?.len(),
            "projects": self.projects.stored_projects(false).await.map_err(because)?.len(),
            "workers": self.workforce.workers().await.map_err(because)?.len(),
            "servers": self.hub.servers().await.map_err(because)?.len(),
            "connections": self.hub.connections().await.map_err(because)?.len(),
            "active_runs": self.active(ctx).await?.len(),
            "open_plans": self.plans.plans(&self.tenant, &open).await.map_err(because)?.len(),
        });
        Ok(out)
    }

    async fn agent_list(&self, archived: bool) -> Result<Value, ToolError> {
        let cards = self.hub.agent_cards(archived).await.map_err(because)?;
        Ok(listing("agents", &cards, |card| {
            json!({
                "slug": card.slug,
                "name": clean(&card.name, SHORT),
                "description": data("agent.description", &card.description, SHORT),
                "model": clean(&card.default_model, SHORT),
                "version": card.version,
                "archived": card.archived,
            })
        }))
    }

    async fn agent(&self, slug: &str) -> Result<Value, ToolError> {
        let (agent, version) = self.hub.agent(slug).await.map_err(because)?;
        let spec = version.spec;
        let level = spec.permissions.as_ref().map_or_else(|| json!("careful"), |p| plain(&p.level));
        Ok(json!({
            "slug": agent.slug.to_string(),
            "name": clean(&spec.name, SHORT),
            "description": data("agent.description", &spec.description, SHORT * 4),
            "instructions": data("agent.instructions", &spec.instructions, LONG),
            "model": clean(&spec.models.default, ENTRY),
            "allowed_models": cleaned(&spec.models.allowed),
            "tools": cleaned(&spec.tools),
            "access": cleaned(&spec.access),
            "level": level,
            "skills": spec.skills.iter().map(|s| s.name.clone()).collect::<Vec<_>>(),
            "version": agent.current_version,
            "archived": agent.archived,
        }))
    }

    async fn team_list(&self) -> Result<Value, ToolError> {
        let teams = self.hub.teams().await.map_err(because)?;
        Ok(listing("teams", &teams, |card| {
            json!({
                "slug": card.team.slug.to_string(),
                "name": clean(&card.team.name, SHORT),
                "lead": card.team.lead.to_string(),
                "members": slugs(&card.team.members),
                "missing": cleaned(&card.missing),
            })
        }))
    }

    async fn team(&self, slug: &str) -> Result<Value, ToolError> {
        let card = self.hub.team(slug).await.map_err(because)?;
        Ok(json!({
            "slug": card.team.slug.to_string(),
            "name": clean(&card.team.name, SHORT),
            "description": data("team.description", &card.team.description, SHORT * 4),
            "lead": card.team.lead.to_string(),
            "members": slugs(&card.team.members),
            "missing": cleaned(&card.missing),
        }))
    }

    async fn workflow_list(&self) -> Result<Value, ToolError> {
        let cards = self.workflows.cards().await.map_err(because)?;
        Ok(listing("workflows", &cards, |card| {
            json!({
                "slug": card.workflow.slug.to_string(),
                "name": clean(&card.workflow.draft.name, SHORT),
                "enabled": card.workflow.enabled,
                "published_version": card.workflow.live_version,
                "unpublished_changes": card.unpublished_changes,
                "triggers": card.triggers.iter().take(10).map(|t| clean(&t.label, SHORT)).collect::<Vec<_>>(),
            })
        }))
    }

    async fn workflow(&self, slug: &str) -> Result<Value, ToolError> {
        let found = self.workflows.find(slug).await.map_err(because)?;
        let published = match found.live_version {
            Some(number) => self.workflows.store().version(&self.tenant, found.id, number).await.map_err(because)?,
            None => None,
        };
        Ok(json!({
            "slug": found.slug.to_string(),
            "enabled": found.enabled,
            "published_version": found.live_version,
            "draft": definition("workflow.draft", &found.draft, LONG),
            "published": published.map(|v| definition("workflow.published", &v.spec, LONG)),
        }))
    }

    async fn project_list(&self) -> Result<Value, ToolError> {
        let cards = self.projects.stored_projects(false).await.map_err(because)?;
        Ok(listing("projects", &cards, |card| {
            json!({
                "key": card.project.key.to_string(),
                "name": clean(&card.project.name, SHORT),
                "manager": card.project.manager.as_ref().map(AgentSlug::to_string),
                "due": plain(&card.project.due),
                "tasks": plain(&card.counts),
                "needs_you": card.needs_you,
            })
        }))
    }

    async fn board(&self, key: &str) -> Result<Value, ToolError> {
        let key = ProjectKey::new(key).map_err(failed)?;
        let (project, tasks) = self.projects.stored_tasks(&key).await.map_err(because)?;
        let mut out = listing("tasks", &tasks, |task| task_row(&TaskView::of(task.clone(), &tasks)));
        out["key"] = json!(project.key.to_string());
        out["name"] = json!(clean(&project.name, SHORT));
        out["description"] = json!(data("project.description", &project.description, SHORT * 4));
        Ok(out)
    }

    /// One task as it is stored. Reading it moves nothing: the runs of tasks are read when a screen or a plan asks.
    async fn task(&self, key: &str) -> Result<Value, ToolError> {
        let key: TaskKey = key.parse().map_err(failed)?;
        let detail = self.projects.stored_task(&key).await.map_err(because)?;
        let task = &detail.task.task;
        let mut out = task_row(&detail.task);
        out["description"] = json!(data("task.description", &task.description, LONG));
        out["progress"] = json!(task.progress);
        out["start"] = plain(&task.start);
        out["depends_on"] = json!(task.depends_on.iter().map(ToString::to_string).collect::<Vec<_>>());
        let links: Vec<Value> = task.links.iter().map(|l| json!(data("task.link", &l.url, ENTRY))).collect();
        let (links, links_over) = fit(links, PART_BYTES);
        // The newest of each come first, so what is left out is the oldest.
        let runs = task.runs.iter().rev().map(|run| {
            json!({
                "execution": run.execution.to_string(),
                "outcome": plain(&run.outcome),
                "started_at": when(run.started_at),
                "ended_at": run.ended_at.map(when),
                "note": run.note.as_ref().map(|n| data("task.note", n, SHORT)),
                "reason": run.reason.as_ref().map(|r| data("run.failure", r, SHORT)),
                "cost_micros": run.cost_micros,
            })
        });
        let (runs, runs_over) = fit(runs.collect(), PART_BYTES);
        let delivered = task.deliverables.iter().rev().map(|d| {
            json!({
                "kind": plain(&d.kind),
                "title": data("task.deliverable", &d.title, SHORT),
                "body": data("task.deliverable", &d.body, SHORT * 4),
                "at": when(d.at),
                "execution": d.execution.map(|e| e.to_string()),
            })
        });
        let (delivered, delivered_over) = fit(delivered.collect(), PART_BYTES);
        let history = detail
            .events
            .iter()
            .map(|event| json!({"at": when(event.at), "what": definition("task.history", &event.kind, SHORT * 2)}));
        let (history, history_over) = fit(history.collect(), PART_BYTES);
        out["links"] = Value::Array(links);
        out["runs"] = Value::Array(runs);
        out["deliverables"] = Value::Array(delivered);
        out["history"] = Value::Array(history);
        out["omitted"] = json!(links_over + runs_over + delivered_over + history_over);
        Ok(out)
    }

    async fn worker_list(&self) -> Result<Value, ToolError> {
        let overview = self.workforce.overview().await.map_err(because)?;
        let mut out = listing("workers", &overview.workers, |view| {
            let worker = &view.worker;
            json!({
                "agent": worker.agent.to_string(),
                "kind": plain(&worker.kind),
                "role": clean(&worker.role, SHORT),
                "department": worker.department,
                "reports_to": worker.reports_to.as_ref().map(AgentSlug::to_string),
                "manager": worker.manager,
                "autonomy": plain(&worker.autonomy),
                "weekly_budget_micros": worker.weekly_budget_micros,
                "rank": worker.rank.map(|r| r.as_str()),
                "class": worker.class.map(|c| c.as_str()),
                "model": worker.model.as_deref().map(|m| clean(m, SHORT)),
                "status": view.status,
            })
        });
        let departments: Vec<Value> = overview
            .settings
            .departments
            .iter()
            .take(MOST_ROWS)
            .map(|d| json!({"slug": d.slug, "name": clean(&d.name, SHORT)}))
            .collect();
        out["departments"] = Value::Array(departments);
        out["spent_this_week_micros"] = json!(overview.week_micros);
        out["weekly_budget_micros"] = json!(overview.budget_micros);
        Ok(out)
    }

    /// What the ledger says. Numbers and the names of things only: no run, prompt or answer is read.
    async fn usage_report(&self, args: &Value) -> Result<Value, ToolError> {
        let view = args.get("view").and_then(Value::as_str).unwrap_or("spend");
        let days = match args.get("days") {
            None => {
                if view == "spend" {
                    7
                } else {
                    30
                }
            }
            Some(days) => days
                .as_u64()
                .filter(|d| (1..=REPORT_DAYS).contains(d))
                .and_then(|d| u32::try_from(d).ok())
                .ok_or_else(|| failed(format!("days is a number from 1 to {REPORT_DAYS}.")))?,
        };
        let reports = &self.reports;
        match view {
            "spend" => {
                let by = args
                    .get("by")
                    .and_then(Value::as_str)
                    .unwrap_or("model")
                    .parse::<ranzip_core::UsageBy>()
                    .map_err(|e| failed(e.to_string()))?;
                let report = reports.usage(by, days).await.map_err(because)?;
                let mut out = listing("rows", &report.rows, |row| {
                    json!({"key": clean(&row.key, SHORT), "calls": row.calls, "input_tokens": row.input_tokens,
                           "output_tokens": row.output_tokens, "cost_micros": row.cost_micros,
                           "share": (row.share * 1000.0).round() / 1000.0, "approximate": row.approximate})
                });
                out["by"] = json!(report.by.as_str());
                out["days"] = json!(days);
                out["total"] = json!({"calls": report.total.calls, "cost_micros": report.total.cost_micros,
                                      "approximate": report.total.approximate});
                Ok(out)
            }
            "quality" => {
                let rows = reports.quality(days).await.map_err(because)?;
                let mut out = listing("rows", &rows, |row| {
                    json!({"model": clean(&row.model, SHORT), "kind": row.kind.as_str(), "tasks": row.tasks,
                           "first_try_ok": row.first_try_ok, "retried": row.escalated, "avg_cost_micros": row.avg_cost_micros})
                });
                out["days"] = json!(days);
                Ok(out)
            }
            "savings" => {
                let report = reports.savings(days).await.map_err(because)?;
                let mut out = listing("savings", &report.savings, |s| {
                    json!({"kind": s.kind.as_str(), "complexity": s.complexity.as_str(), "from": s.from.as_str(),
                           "to": s.to.as_str(), "tasks": s.tasks, "measured": s.measured,
                           "rate": (s.rate * 1000.0).round() / 1000.0, "saved_micros": s.saved_micros})
                });
                out["days"] = json!(days);
                out["saved_micros"] = json!(report.saved_micros);
                Ok(out)
            }
            "estimate" => {
                let kind =
                    word(args, "kind")?.parse::<ranzip_core::ActivityKind>().map_err(|e| failed(e.to_string()))?;
                let complexity = args
                    .get("complexity")
                    .and_then(Value::as_str)
                    .map(str::parse::<ranzip_core::Degree>)
                    .transpose()
                    .map_err(|e| failed(e.to_string()))?;
                let rows = reports.estimate(kind, complexity, days).await.map_err(because)?;
                let mut out = listing("classes", &rows, |e| {
                    json!({"class": e.class.as_str(), "samples": e.samples, "median_micros": e.median_micros,
                           "rate": (e.rate * 1000.0).round() / 1000.0})
                });
                out["days"] = json!(days);
                Ok(out)
            }
            other => Err(failed(format!("“{other}” is not a view. Use spend, quality, savings or estimate."))),
        }
    }

    /// The organisation as the allocation reads it: each worker's rank and class as they stand, and the policy.
    async fn org_structure(&self) -> Result<Value, ToolError> {
        let overview = self.workforce.overview().await.map_err(because)?;
        let workers: Vec<_> = overview.workers.iter().map(|v| &v.worker).collect();
        let mut out = listing("members", &workers, |worker| {
            let has_reports = workers.iter().any(|w| w.reports_to.as_ref() == Some(&worker.agent));
            let rank = worker.effective_rank(has_reports);
            json!({
                "agent": worker.agent.to_string(),
                "role": clean(&worker.role, SHORT),
                "rank": rank.as_str(),
                "rank_set": worker.rank.is_some(),
                "class": worker.class.unwrap_or_else(|| rank.class()).as_str(),
                "class_set": worker.class.is_some(),
                "model": worker.model.as_deref().map(|m| clean(m, SHORT)),
                "reports_to": worker.reports_to.as_ref().map(AgentSlug::to_string),
            })
        });
        let policy = &overview.settings.allocation;
        out["policy"] = json!({
            "enabled": policy.enabled,
            "max_class": policy.max_class.as_str(),
            "advanced_weekly_cap_micros": policy.advanced_weekly_cap_micros,
            "escalation": policy.escalation,
            "max_escalations": policy.max_escalations,
            "class_models": policy.class_models.iter()
                .map(|(class, models)| (class.as_str().to_string(), cleaned(models)))
                .collect::<BTreeMap<_, _>>(),
        });
        Ok(out)
    }

    /// Servers and connections by name and state. Their commands, addresses and settings stay out, and so does why a server
    /// failed: that sentence may quote any of them.
    async fn integrations(&self) -> Result<Value, ToolError> {
        let servers = self.hub.servers().await.map_err(because)?;
        let statuses = self.hub.manager.statuses().await.map_err(because)?;
        let rows = servers
            .iter()
            .map(|server| {
                let status = statuses.iter().find(|s| s.id == server.id);
                json!({
                    "name": server.name,
                    "enabled": server.enabled,
                    "state": status.map(|s| state_name(&s.state)),
                    "tools_listed": status.map(|s| s.tools_listed),
                })
            })
            .collect();
        let (servers, omitted_servers) = fit(rows, ROWS_BYTES / 2);
        let connections = self.hub.connections().await.map_err(because)?;
        let rows = connections
            .iter()
            .map(|c| {
                json!({
                    "name": c.name,
                    "kind": plain(&c.kind),
                    "signed_in": c.has_secret,
                    "last_test_ok": c.last_test.as_ref().map(|t| t.ok),
                })
            })
            .collect();
        let (connections, omitted_connections) = fit(rows, ROWS_BYTES / 2);
        Ok(json!({
            "servers": servers,
            "connections": connections,
            "omitted": omitted_servers + omitted_connections,
        }))
    }

    /// Providers by name and whether they can be used. Never a key or an address.
    fn provider_list(&self) -> Result<Value, ToolError> {
        let statuses = (self.providers)().map_err(failed)?;
        Ok(listing("providers", &statuses, |p| {
            let access = match &p.key {
                KeyStatus::NotNeeded => "not_needed",
                KeyStatus::Present => "ready",
                KeyStatus::Missing => "missing",
                KeyStatus::Unavailable(_) => "unavailable",
            };
            json!({
                "name": clean(&p.name, SHORT),
                "kind": p.kind.as_str(),
                "local": p.local,
                "enabled": p.enabled,
                "access": access,
            })
        }))
    }

    /// The runs that are not over, other than the one asking.
    async fn active(&self, ctx: &ToolContext) -> Result<Vec<Execution>, ToolError> {
        let states: Vec<ExecutionState> = ExecutionState::ALL.into_iter().filter(|s| !s.is_terminal()).collect();
        let filter = ListFilter { states, limit: MANY_RUNS, ..ListFilter::default() };
        let mut runs = self.executions.list(&self.tenant, &filter).await.map_err(because)?;
        runs.retain(|r| r.id != ctx.execution_id);
        Ok(runs)
    }

    async fn run(&self, id: ExecutionId) -> Result<Value, ToolError> {
        let detail = self.executions.detail(&self.tenant, id).await.map_err(because)?;
        let run = &detail.execution;
        let pending = detail.approvals.iter().filter(|a| a.status == ApprovalStatus::Pending).count();
        let waiting: Vec<Value> = detail
            .approvals
            .iter()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .take(20)
            .map(|a| json!({"tool": a.tool, "reason": data("approval.reason", &a.reason, SHORT)}))
            .collect();
        let children = ListFilter { parent: Some(id), limit: MANY_RUNS, ..ListFilter::default() };
        let children = self.executions.list(&self.tenant, &children).await.map_err(because)?;
        let mut out = run_row(run);
        out["prompt"] = json!(data("run.prompt", &run.request.prompt, LONG / 3));
        out["model"] = json!(run.request.model);
        out["result"] = json!(run.result.as_ref().map(|r| data("run.result", &r.text, LONG)));
        out["failure"] = match &run.failure {
            Some(f) => json!({"kind": plain(&f.kind), "message": data("run.failure", &f.message, LONG / 3)}),
            None => Value::Null,
        };
        out["cancel_reason"] = json!(run.cancel_reason.as_ref().map(|r| data("run.cancelled", r, SHORT)));
        out["waiting_omitted"] = json!(pending - waiting.len());
        out["waiting_for_you"] = Value::Array(waiting);
        out["tool_calls"] = json!(detail.tool_calls.len());
        out["children"] = json!(children.len());
        out["finished_at"] = json!(run.finished_at.map(when));
        Ok(out)
    }

    async fn tree(&self, id: ExecutionId) -> Result<Value, ToolError> {
        let runs = self.executions.tree(&self.tenant, id).await.map_err(because)?;
        Ok(listing("runs", &runs, |run| {
            let mut row = run_row(run);
            row["depth"] = json!(run.depth);
            row["failure"] = json!(run.failure.as_ref().map(|f| data("run.failure", &f.message, SHORT)));
            row
        }))
    }

    async fn inbox(&self, ctx: &ToolContext) -> Result<Value, ToolError> {
        let mut approvals = Vec::new();
        for run in self.active(ctx).await? {
            if run.state != ExecutionState::WaitingForApproval {
                continue;
            }
            let detail = self.executions.detail(&self.tenant, run.id).await.map_err(because)?;
            for approval in detail.approvals.iter().filter(|a| a.status == ApprovalStatus::Pending) {
                approvals.push(json!({
                    "run": run.id.to_string(),
                    "agent": run.agent.as_ref().map(|a| a.slug.to_string()),
                    "tool": approval.tool,
                    "reason": data("approval.reason", &approval.reason, SHORT),
                }));
            }
        }
        let waits = self.workflows.store().pending_waits(&self.tenant).await.map_err(because)?;
        let waits = waits
            .iter()
            .map(|wait| {
                json!({
                    "workflow_run": wait.run.to_string(),
                    "step": wait.step,
                    "title": data("wait.title", &wait.title, SHORT),
                    "message": data("wait.message", &wait.message, SHORT),
                })
            })
            .collect();
        let tasks = self.projects.needing_you().await.map_err(because)?;
        let tasks = tasks
            .iter()
            .map(|need| {
                json!({
                    "task": need.key.to_string(),
                    "title": data("task.title", &need.title, SHORT),
                    "needs": plain(&need.needs),
                })
            })
            .collect();
        let open = PlanFilter { open: true, limit: usize::MAX, ..PlanFilter::default() };
        let plans = self.plans.plans(&self.tenant, &open).await.map_err(because)?;
        let parts = [
            ("approvals", approvals),
            ("workflow_waits", waits),
            ("tasks", tasks),
            ("plans", plans.iter().map(plan_row).collect()),
        ];
        let mut out = Map::new();
        let mut omitted = 0;
        for (name, rows) in parts {
            let (rows, cut) = fit(rows, PART_BYTES);
            out.insert(name.into(), Value::Array(rows));
            omitted += cut;
        }
        out.insert("omitted".into(), omitted.into());
        Ok(Value::Object(out))
    }

    /// What ran and what was finished in the last days.
    async fn report(&self, args: &Value) -> Result<Value, ToolError> {
        let days = match args.get("days") {
            None => 7,
            Some(days) => days
                .as_u64()
                .filter(|d| (1..=REPORT_DAYS).contains(d))
                .ok_or_else(|| failed(format!("days is a number from 1 to {REPORT_DAYS}.")))?,
        };
        let since = Timestamp(self.clock.now().millis() - DAY * i64::try_from(days).unwrap_or(1));
        // Every run of the period, deleted ones included: a cap or a deletion would leave money out.
        let every = self.executions.list(&self.tenant, &ListFilter::all_since(since)).await.map_err(because)?;
        let cost = spent(&every);
        let runs: Vec<&Execution> = every.iter().filter(|r| !r.erased).collect();
        let mut states: BTreeMap<&str, usize> = BTreeMap::from([("completed", 0), ("failed", 0), ("cancelled", 0)]);
        for run in &runs {
            let name = match run.state {
                ExecutionState::Completed => "completed",
                ExecutionState::Failed => "failed",
                ExecutionState::Cancelled => "cancelled",
                _ => "still_going",
            };
            *states.entry(name).or_default() += 1;
        }
        let failures: Vec<Value> = runs
            .iter()
            .filter_map(|run| {
                let failure = run.failure.as_ref()?;
                Some(json!({
                    "run": run.id.to_string(),
                    "agent": run.agent.as_ref().map(|a| a.slug.to_string()),
                    "message": data("run.failure", &failure.message, SHORT),
                }))
            })
            .take(10)
            .collect();
        let mut finished = Vec::new();
        for card in self.projects.stored_projects(false).await.map_err(because)? {
            let (_, tasks) = self.projects.stored_tasks(&card.project.key).await.map_err(because)?;
            finished.extend(tasks.into_iter().filter(|t| t.state == TaskState::Done && t.updated_at >= since));
        }
        finished.sort_by_key(|t| std::cmp::Reverse(t.updated_at));
        let rows = finished
            .iter()
            .take(MOST_ROWS)
            .map(|t| json!({"task": t.key.to_string(), "title": data("task.title", &t.title, SHORT)}))
            .collect();
        let (done, _) = fit(rows, PART_BYTES);
        let omitted = finished.len() - done.len();
        let mut counted = plain(&states);
        counted["total"] = json!(runs.len());
        Ok(json!({
            "days": days,
            "since": when(since),
            "runs": counted,
            "cost_micros": cost,
            "failures": failures,
            "tasks_done": done,
            "omitted": omitted,
        }))
    }

    async fn plan_list(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let conversation = if flag(args, "all") { None } else { ctx.conversation.clone() };
        let filter = PlanFilter { conversation, open: flag(args, "open"), limit: usize::MAX };
        let plans = self.plans.plans(&self.tenant, &filter).await.map_err(because)?;
        Ok(listing("plans", &plans, plan_row))
    }

    async fn work_list(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        use ranzip_core::WorkStatus::*;
        let filter = ranzip_core::WorkFilter {
            status: flag(args, "open").then(|| vec![Planned, Running, WaitingYou, Paused]),
            conversation: if flag(args, "all") { None } else { ctx.conversation.clone() },
            limit: Some(200),
        };
        let works = self.work.list(&filter).await.map_err(because)?;
        Ok(listing("works", &works, work_row))
    }

    async fn work(&self, id: &str) -> Result<Value, ToolError> {
        let id: ranzip_core::WorkId =
            id.parse().map_err(|_| failed(format!("“{}” is not a work id.", clean(id, SHORT))))?;
        let work = self.work.get(id).await.map_err(|_| failed(format!("There is no work {id}.")))?;
        let left = work.remaining();
        let rounds: Vec<Value> = work
            .rounds
            .iter()
            .map(|r| {
                json!({
                    "number": r.number,
                    "state": plain(&r.state),
                    "cost_micros": r.cost_micros,
                    "active_ms": r.active_ms,
                    "summary": r.summary.as_ref().map(|s| data("work.round", s, SHORT * 2)),
                    "failure": r.failure.as_ref().map(|s| data("work.failure", s, SHORT)),
                })
            })
            .collect();
        let activities: Vec<Value> = work
            .activities
            .iter()
            .map(|a| {
                json!({
                    "id": a.id, "title": data("work.activity", &a.title, SHORT), "owner": a.owner,
                    "status": plain(&a.status), "depends_on": a.depends_on,
                })
            })
            .collect();
        let questions: Vec<Value> = work
            .decisions
            .iter()
            .map(|d| {
                json!({
                    "id": d.id, "question": data("work.question", &d.question, SHORT),
                    "answered": d.answer.is_some(),
                })
            })
            .collect();
        let (rounds, omitted_rounds) = fit(rounds, ROWS_BYTES);
        let (activities, omitted_activities) = fit(activities, ROWS_BYTES);
        let mut out = work_row(&work);
        out["goal"] = json!(data("work.goal", &work.goal, SHORT * 4));
        out["criteria"] = work.criteria.iter().map(|c| json!(data("work.criterion", c, SHORT))).collect();
        out["envelope"] = json!({
            "hash": work.envelope_hash,
            "approved_by": work.approved_by,
            "limits": {
                "max_cost_micros": work.envelope.max_cost_micros,
                "max_active_minutes": work.envelope.max_active_minutes,
                "max_rounds": work.envelope.max_rounds,
                "max_agents": work.envelope.max_agents,
                "disk_mb": work.envelope.disk_mb,
            },
            "permissions": work.envelope.permissions.as_str(),
            "agents": work.envelope.agents,
            "access": work.envelope.access,
            "commands": work.envelope.commands,
            "hosts": work.envelope.hosts,
            "extensions": work.extensions.len(),
        });
        out["left"] = json!({"cost_micros": left.cost_micros, "active_ms": left.active_ms, "rounds": left.rounds});
        out["workspace"] = json!(work.workspace.as_ref().map(|w| json!({"branch": w.branch, "base": w.base})));
        out["rounds_list"] = Value::Array(rounds);
        out["activities"] = Value::Array(activities);
        out["questions"] = Value::Array(questions);
        out["problems"] = work
            .problems
            .iter()
            .map(|p| {
                json!({
                    "id": p.id, "round": p.round, "severity": p.severity.as_str(), "status": p.status.as_str(),
                    "owner": p.owner, "text": data("work.problem", &p.text, SHORT),
                    "cause": p.cause.as_ref().map(|c| data("work.problem.cause", c, SHORT)),
                    "fix": p.fix.as_ref().map(|f| data("work.problem.fix", f, SHORT)),
                    "retest": p.retest.as_ref().map(|e| json!({"command": e.command, "exit_code": e.exit_code})),
                })
            })
            .collect();
        out["omitted"] = json!(omitted_rounds + omitted_activities);
        out["deliverable"] = json!(work.deliverable.as_ref().map(|d| json!({
            "summary": data("work.deliverable", &d.summary, SHORT * 4),
            "files_changed": d.files_changed, "added": d.added, "removed": d.removed,
            "proof": d.evidence.iter().map(|e| json!({"command": e.command, "exit_code": e.exit_code})).collect::<Vec<_>>(),
            "delivered": d.delivered_at.is_some(),
        })));
        Ok(out)
    }

    async fn plan(&self, id: &str) -> Result<Value, ToolError> {
        let id: PlanId = id.parse().map_err(|_| failed(format!("“{}” is not a plan id.", clean(id, SHORT))))?;
        let plan = self.plans.plan(&self.tenant, id).await.map_err(because)?;
        let plan = plan.ok_or_else(|| failed(format!("There is no plan {id}.")))?;
        let steps: Vec<Value> = plan
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| {
                let operation = plain(&step.operation);
                json!({
                    "step": index,
                    "op": operation["op"],
                    "operation": definition("plan.operation", &step.operation, SHORT),
                    "why": data("plan.why", &step.why, SHORT),
                    "status": plain(&step.status),
                    "asks_again": plain(&step.sensitivity),
                    "made": step.result.as_ref().map(|r| clean(r, SHORT)),
                    "error": step.error.as_ref().map(|e| data("plan.error", e, SHORT)),
                })
            })
            .collect();
        let (steps, omitted) = fit(steps, ROWS_BYTES);
        let mut out = plan_row(&plan);
        out["steps"] = Value::Array(steps);
        out["omitted"] = json!(omitted);
        out["summary"] = json!(data("plan.summary", &plan.summary, SHORT * 4));
        out["not_possible"] =
            plan.not_possible.iter().map(|line| json!(data("plan.not_possible", line, SHORT))).collect();
        out["replaced_by"] = json!(plan.replaced_by.map(|p| p.to_string()));
        Ok(out)
    }
}

/// Only where a server stands, never why: see [`Platform::integrations`].
fn state_name<T: Serialize>(state: &T) -> Value {
    plain(state)["state"].clone()
}

#[cfg(test)]
mod tests {
    use ranzip_mcp::ServerState;

    use super::*;

    #[test]
    fn a_server_that_failed_says_only_that() {
        let reason = "could not reach https://me:hunter2@host/mcp?key=abc".to_string();
        for state in [ServerState::Failed { reason: reason.clone() }, ServerState::NeedsLogin { reason }] {
            let said = state_name(&state).to_string();
            assert!(said == "\"failed\"" || said == "\"needs_login\"", "{said}");
        }
        assert_eq!(state_name(&ServerState::Restarting { attempt: 2 }), "restarting");
    }
}
