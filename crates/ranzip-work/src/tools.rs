//! The coordinator's own tools: `work.progress`, `work.ask`, `work.deliver`, `work.lesson`, `work.organise`, `work.problem` and
//! `work.stage_done`, and the ticker that keeps rounds moving.
//!
//! They change one thing only, the record of the piece of work the run belongs to, found from the run at the top of its tree and never
//! from what the model says. They need a right (`execute work:round`) that no access entry can name, so no agent is given them.

use std::sync::{Arc, Weak};

use async_trait::async_trait;
use ranzip_core::{
    Activity, ActivityStatus, Error, Tool, ToolAnnotations, ToolContext, ToolError, ToolSource, ToolSpec, WorkId,
};
use ranzip_workflows::host::Ticker;
use serde_json::{Value, json};

use crate::coordinator::round_permission;
use crate::service::WorkService;

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

fn refuse(error: Error) -> ToolError {
    match error {
        Error::InvalidInput(text) | Error::Missing(text) => ToolError::Failed(text),
        other => ToolError::Failed(other.to_string()),
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Progress,
    Ask,
    Deliver,
    Lesson,
    Organise,
    Problem,
    StageDone,
    Prove,
    ProveScreen,
}

impl Op {
    const ALL: [Op; 9] = [
        Op::Progress,
        Op::Ask,
        Op::Deliver,
        Op::Lesson,
        Op::Organise,
        Op::Problem,
        Op::StageDone,
        Op::Prove,
        Op::ProveScreen,
    ];

    fn id(self) -> &'static str {
        match self {
            Op::Progress => "work.progress",
            Op::Ask => "work.ask",
            Op::Deliver => "work.deliver",
            Op::Lesson => "work.lesson",
            Op::Organise => "work.organise",
            Op::Problem => "work.problem",
            Op::StageDone => "work.stage_done",
            Op::Prove => "work.prove",
            Op::ProveScreen => "work.prove_screen",
        }
    }
}

/// One of the coordinator's tools.
pub struct WorkTool {
    service: Weak<WorkService>,
    op: Op,
    spec: ToolSpec,
}

/// The coordinator's tools. They hold the service weakly.
pub fn work_tools(service: Weak<WorkService>) -> Vec<Arc<dyn Tool>> {
    Op::ALL
        .into_iter()
        .map(|op| {
            let (what, properties, required) = match op {
                Op::Progress => (
                    "Sets the list of activities of this piece of work: each has a number, a title, the agent that has it, where it stands and the numbers of the ones it waits for. Send the whole list each time.",
                    json!({"activities": {"type": "array", "maxItems": 100, "items": {"type": "object", "properties": {
                        "id": {"type": "integer", "minimum": 1},
                        "title": {"type": "string", "minLength": 1, "maxLength": 200},
                        "owner": {"type": "string", "description": "The agent that has it."},
                        "status": {"type": "string", "enum": ["todo", "doing", "blocked", "done", "failed"]},
                        "depends_on": {"type": "array", "items": {"type": "integer"}},
                        "note": {"type": "string", "maxLength": 2000}
                    }, "required": ["id", "title", "status"], "additionalProperties": false}}}),
                    vec!["activities"],
                ),
                Op::Ask => (
                    "Asks the person something only they can decide. The question waits; end your turn with a short summary, and the next round starts with their answer.",
                    json!({"question": {"type": "string", "minLength": 1, "maxLength": 2000},
                           "options": {"type": "array", "maxItems": 8, "items": {"type": "string", "maxLength": 200}, "description": "The answers to choose from. Leave out for free text."}}),
                    vec!["question"],
                ),
                Op::Deliver => (
                    "Hands the work over. Say what was done in plain words, and give the call ids of the commands that prove it (the tests, the build). The platform reads those calls from its own record; for software a deliverable without a passing command is refused.",
                    json!({"summary": {"type": "string", "minLength": 1, "maxLength": 8000},
                           "evidence": {"type": "array", "maxItems": 50, "items": {"type": "string", "maxLength": 200}, "description": "Call ids of exec.run calls of this round."}}),
                    vec!["summary"],
                ),
                Op::Lesson => (
                    "Proposes something learned that would help a later piece of work on this project. It waits for the person to confirm it before anyone trusts it. Say where you saw it.",
                    json!({"text": {"type": "string", "minLength": 1, "maxLength": 500},
                           "scope": {"type": "string", "enum": ["project", "global"], "description": "project (default) or global."}}),
                    vec!["text"],
                ),
                Op::Organise => (
                    "Arranges the agents of this piece of work: each one's rank (strategic, specialist or operational), the class of model it works with when it is not its rank's (economy, standard or advanced), who it reports to and what it is responsible for. Send the whole arrangement each time. Only the agents the envelope names can be in it. It changes which model is chosen for their tasks from the next round on, never what they may do.",
                    json!({"members": {"type": "array", "maxItems": 32, "items": {"type": "object", "properties": {
                        "agent": {"type": "string"},
                        "rank": {"type": "string", "enum": ["strategic", "specialist", "operational"]},
                        "class": {"type": "string", "enum": ["economy", "standard", "advanced"]},
                        "reports_to": {"type": "string", "description": "Another member of the arrangement."},
                        "responsibility": {"type": "string", "maxLength": 200}
                    }, "required": ["agent", "rank"], "additionalProperties": false}}}),
                    vec!["members"],
                ),
                Op::Problem => (
                    "Keeps the problems this piece of work found, each with its life. `record` adds one (what it is, its severity, who has it, its cause if known) and gives its number. `update` changes one: its status (open, investigating, fixed, verified, wont_fix), owner, severity, cause or fix. A problem is `fixed` only with a fix said, and `verified` only when you give `retest_call`, the call id of an exec.run of this round that ran after the fix and exited 0: the platform reads what ran and how it ended from its own record. `wont_fix` needs its reason in the cause or the fix. A problem a person reported cannot be set aside or made less serious: fix it and prove it, or ask the person.",
                    json!({"action": {"type": "string", "enum": ["record", "update"]},
                           "id": {"type": "integer", "minimum": 1, "description": "The problem's number, for update."},
                           "text": {"type": "string", "minLength": 1, "maxLength": 2000, "description": "What the problem is, for record."},
                           "severity": {"type": "string", "enum": ["critical", "high", "medium", "low"]},
                           "owner": {"type": "string", "maxLength": 100, "description": "The agent that has it."},
                           "status": {"type": "string", "enum": ["open", "investigating", "fixed", "verified", "wont_fix"]},
                           "cause": {"type": "string", "maxLength": 2000},
                           "fix": {"type": "string", "maxLength": 2000},
                           "retest_call": {"type": "string", "maxLength": 200, "description": "The call id of the exec.run that proves the fix."}}),
                    vec!["action"],
                ),
                Op::Prove => (
                    "Adds a proof that the built system meets acceptance criteria of docs/requirements.md (R1.1 …) and runs it now. Either `command` (a program and its arguments that must exit 0, run in the sandbox) or `browser` (Ranzip starts the system by `app`, opens `path` in a browser that reaches nothing else, does the `steps` a person would, and looks for the words in `expect`; a page that throws, logs an error, fails a request of its own or is blank fails the proof). Controls in steps are named by the words on them. You cannot write a result: Ranzip runs it, keeps what happened, and runs every proof again on the tree you hand over.",
                    json!({"criteria": {"type": "array", "minItems": 1, "maxItems": 50, "items": {"type": "string", "maxLength": 12}, "description": "The criteria it proves: R1.1 …"},
                           "command": {"type": "object", "properties": {
                               "program": {"type": "string", "minLength": 1, "maxLength": 1000},
                               "args": {"type": "array", "items": {"type": "string", "maxLength": 1000}, "maxItems": 128},
                               "cwd": {"type": "string", "maxLength": 512}}, "required": ["program"], "additionalProperties": false},
                           "browser": {"type": "object", "properties": {
                               "app": {"type": "object", "properties": {
                            "program": {"type": "string", "minLength": 1, "maxLength": 1000},
                            "args": {"type": "array", "items": {"type": "string", "maxLength": 1000}, "maxItems": 128},
                            "cwd": {"type": "string", "maxLength": 512},
                            "ready_seconds": {"type": "integer", "minimum": 1, "maximum": 120}
                        }, "required": ["program"], "additionalProperties": false},
                               "path": {"type": "string", "minLength": 1, "maxLength": 512, "description": "A page of the system, starting with /"},
                               "viewport": {"type": "string", "enum": ["desktop", "mobile"]},
                               "steps": {"type": "array", "maxItems": 30, "items": {"type": "object", "properties": {
                                   "action": {"type": "string", "enum": ["click", "type", "select", "check", "press"]},
                                   "label": {"type": "string", "maxLength": 200, "description": "The words on the control"},
                                   "value": {"type": "string", "maxLength": 2000}}, "required": ["action"], "additionalProperties": false}},
                               "expect": {"type": "array", "maxItems": 20, "items": {"type": "string", "maxLength": 300}, "description": "Words that must be on the page at the end"}},
                               "required": ["app", "path"], "additionalProperties": false}}),
                    vec!["criteria"],
                ),
                Op::ProveScreen => (
                    "Adds the proof that an approved screen (a file of docs/screens/) is in the built system, and runs it now. Ranzip starts the system by `app`, opens `path`, does the `steps` when the approved screen shows a state no address opens (an error a form shows, a confirmation), opens the approved screen in the same browser and compares what a person would find: every heading and four of five controls of the approved screen must be on the built page, and the built page must not be broken. Both pictures are kept for the person and the reviewer. A screen has one proof: proving it again replaces the earlier one, so a proof that was wrong is corrected, never removed. The system starts from the committed copy: the `steps` sign in and make what the screen shows. Never commit accounts or records so that a screen passes: one whose drawing holds sample records is left for the person to accept.",
                    json!({"screen": {"type": "string", "minLength": 1, "maxLength": 200, "description": "The file in docs/screens/, such as login.html"},
                           "app": {"type": "object", "properties": {
                            "program": {"type": "string", "minLength": 1, "maxLength": 1000},
                            "args": {"type": "array", "items": {"type": "string", "maxLength": 1000}, "maxItems": 128},
                            "cwd": {"type": "string", "maxLength": 512},
                            "ready_seconds": {"type": "integer", "minimum": 1, "maximum": 120}
                        }, "required": ["program"], "additionalProperties": false},
                           "path": {"type": "string", "minLength": 1, "maxLength": 512},
                           "viewport": {"type": "string", "enum": ["desktop", "mobile"]},
                           "steps": {"type": "array", "maxItems": 30, "items": {"type": "object", "properties": {
                               "action": {"type": "string", "enum": ["click", "type", "select", "check", "press"]},
                               "label": {"type": "string", "maxLength": 200, "description": "The words on the control"},
                               "value": {"type": "string", "maxLength": 2000}}, "required": ["action"], "additionalProperties": false}}}),
                    vec!["screen", "app", "path"],
                ),
                Op::StageDone => (
                    "Before the build only: says the documents of this stage are done. Ranzip reads docs/requirements.md, docs/plan.md and docs/screens/ from the copy and checks them for the stage (sections, numbered acceptance criteria, an index that links every requirement to its screens, no script and nothing loaded from outside). When they hold the work moves to the next stage; otherwise you get the list of what to fix.",
                    json!({}),
                    vec![],
                ),
            };
            let mut spec = ToolSpec::new(
                op.id(),
                op.id().replace(['.', '_'], " "),
                what,
                json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false}),
            );
            spec.source = ToolSource::Builtin;
            spec.timeout_ms = match op {
                // Starting the system and a browser, and running every proof again at hand-over, take longer than a note.
                Op::Prove | Op::ProveScreen => 300_000,
                Op::Deliver => 1_500_000,
                _ => 120_000,
            };
            // Only the coordinator is shown them: they need a right nothing else names.
            spec.reserved = true;
            spec.required_permissions = vec![round_permission()];
            spec.annotations = ToolAnnotations { read_only: false, destructive: false, idempotent: op != Op::Ask, open_world: false };
            Arc::new(WorkTool { service: service.clone(), op, spec }) as Arc<dyn Tool>
        })
        .collect()
}

fn activities_of(args: &Value) -> Result<Vec<Activity>, ToolError> {
    let list = args.get("activities").and_then(Value::as_array).ok_or_else(|| failed("`activities` is a list."))?;
    list.iter()
        .map(|item| {
            let object = item.as_object().ok_or_else(|| failed("An activity is an object."))?;
            if let Some(unknown) = object
                .keys()
                .find(|k| !matches!(k.as_str(), "id" | "title" | "owner" | "status" | "depends_on" | "note"))
            {
                return Err(failed(format!("`{unknown}` is not part of an activity.")));
            }
            let id = object
                .get("id")
                .and_then(Value::as_u64)
                .and_then(|n| u32::try_from(n).ok())
                .ok_or_else(|| failed("An activity has a number from 1."))?;
            let status = match object.get("status").and_then(Value::as_str) {
                Some("todo") => ActivityStatus::Todo,
                Some("doing") => ActivityStatus::Doing,
                Some("blocked") => ActivityStatus::Blocked,
                Some("done") => ActivityStatus::Done,
                Some("failed") => ActivityStatus::Failed,
                _ => return Err(failed("An activity's status is todo, doing, blocked, done or failed.")),
            };
            let depends_on = match object.get("depends_on") {
                None | Some(Value::Null) => Vec::new(),
                Some(Value::Array(items)) => items
                    .iter()
                    .map(|n| {
                        n.as_u64()
                            .and_then(|n| u32::try_from(n).ok())
                            .ok_or_else(|| failed("`depends_on` lists numbers."))
                    })
                    .collect::<Result<Vec<_>, _>>()?,
                Some(_) => return Err(failed("`depends_on` is a list of numbers.")),
            };
            Ok(Activity {
                id,
                title: object.get("title").and_then(Value::as_str).unwrap_or_default().to_string(),
                owner: object.get("owner").and_then(Value::as_str).map(str::to_string),
                status,
                depends_on,
                note: object.get("note").and_then(Value::as_str).map(str::to_string),
            })
        })
        .collect()
}

fn structure_of(args: &Value) -> Result<ranzip_core::Structure, ToolError> {
    use ranzip_core::{AgentSlug, Member, ModelClass, Rank};
    let list = args.get("members").and_then(Value::as_array).ok_or_else(|| failed("`members` is a list."))?;
    let slug = |text: &str| AgentSlug::new(text).map_err(|_| failed(format!("“{text}” is not an agent's name.")));
    let members = list
        .iter()
        .map(|item| {
            let object = item.as_object().ok_or_else(|| failed("A member is an object."))?;
            if let Some(unknown) = object
                .keys()
                .find(|k| !matches!(k.as_str(), "agent" | "rank" | "class" | "reports_to" | "responsibility"))
            {
                return Err(failed(format!("`{unknown}` is not part of a member.")));
            }
            let get = |key: &str| object.get(key).and_then(Value::as_str);
            Ok(Member {
                agent: slug(get("agent").ok_or_else(|| failed("A member has an agent."))?)?,
                rank: get("rank")
                    .ok_or_else(|| failed("A member has a rank."))?
                    .parse::<Rank>()
                    .map_err(|e| failed(e.to_string()))?,
                class: get("class").map(|c| c.parse::<ModelClass>()).transpose().map_err(|e| failed(e.to_string()))?,
                reports_to: get("reports_to").map(slug).transpose()?,
                responsibility: get("responsibility").unwrap_or_default().to_string(),
            })
        })
        .collect::<Result<Vec<_>, ToolError>>()?;
    Ok(ranzip_core::Structure { members, derived: false })
}

fn strings(args: &Value, key: &str) -> Result<Vec<String>, ToolError> {
    match args.get(key) {
        None | Some(Value::Null) => Ok(Vec::new()),
        Some(Value::Array(items)) => items
            .iter()
            .map(|v| v.as_str().map(str::to_string).ok_or_else(|| failed(format!("`{key}` lists text."))))
            .collect(),
        Some(_) => Err(failed(format!("`{key}` is a list of text."))),
    }
}

#[async_trait]
impl Tool for WorkTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        match self.op {
            Op::Ask => Some(format!("Ask the person: {}", ranzip_core::redact_text(args.get("question")?.as_str()?))),
            _ => None,
        }
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let service = self.service.upgrade().ok_or_else(|| failed("The work service is not running."))?;
        let allowed: &[&str] = match self.op {
            Op::Progress => &["activities"],
            Op::Ask => &["question", "options"],
            Op::Deliver => &["summary", "evidence"],
            Op::Lesson => &["text", "scope"],
            Op::Organise => &["members"],
            Op::Problem => &["action", "id", "text", "severity", "owner", "status", "cause", "fix", "retest_call"],
            Op::StageDone => &[],
            Op::Prove => &["criteria", "command", "browser"],
            Op::ProveScreen => &["screen", "app", "path", "viewport", "steps"],
        };
        if let Some(unknown) = args.as_object().and_then(|o| o.keys().find(|k| !allowed.contains(&k.as_str()))) {
            return Err(failed(format!("`{unknown}` is not something {} takes.", self.op.id())));
        }
        if !ctx.grants.allows(&round_permission()) {
            return Err(failed("Only the coordinator of a piece of work uses this tool."));
        }
        let id: WorkId = service.work_of_run(ctx.execution_id, ctx.root).await.map_err(refuse)?;
        let text = |key: &str| args.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
        match self.op {
            Op::Progress => {
                let count = service.record_activities(id, activities_of(&args)?).await.map_err(refuse)?;
                Ok(json!({"activities": count}))
            }
            Op::Ask => {
                let asked =
                    service.ask_person(id, &text("question"), &strings(&args, "options")?).await.map_err(refuse)?;
                Ok(
                    json!({"question": asked, "next": "The question is with the person. End your turn now with a short summary; the next round starts with their answer."}),
                )
            }
            Op::Deliver => {
                let proof = strings(&args, "evidence")?;
                let kept = service.hand_over(id, &text("summary"), &proof).await.map_err(refuse)?;
                Ok(
                    json!({"handed_over": true, "proofs": kept.evidence.len(), "next": "End your turn with a short summary. The platform takes what the work changed from the copy itself."}),
                )
            }
            Op::Organise => {
                let count = service.organise(id, structure_of(&args)?).await.map_err(refuse)?;
                Ok(json!({"members": count, "next": "It takes effect when the next round starts."}))
            }
            Op::Problem => {
                let said = |key: &str| args.get(key).and_then(Value::as_str);
                let parse = |key: &str| -> Result<Option<String>, ToolError> { Ok(said(key).map(str::to_string)) };
                let severity =
                    parse("severity")?.map(|v| v.parse::<ranzip_core::Severity>()).transpose().map_err(refuse)?;
                match said("action") {
                    Some("record") => {
                        let number = service
                            .record_problem(
                                id,
                                ranzip_core::NewProblem {
                                    text: text("text"),
                                    severity: severity.unwrap_or_default(),
                                    owner: parse("owner")?,
                                    cause: parse("cause")?,
                                },
                            )
                            .await
                            .map_err(refuse)?;
                        Ok(json!({"problem": number, "status": "open"}))
                    }
                    Some("update") => {
                        let number = args
                            .get("id")
                            .and_then(Value::as_u64)
                            .and_then(|n| u32::try_from(n).ok())
                            .ok_or_else(|| failed("`id` is the problem's number."))?;
                        let status = parse("status")?
                            .map(|v| v.parse::<ranzip_core::ProblemStatus>())
                            .transpose()
                            .map_err(refuse)?;
                        let change = ranzip_core::ProblemChange {
                            id: number,
                            status,
                            severity,
                            owner: parse("owner")?,
                            cause: parse("cause")?,
                            fix: parse("fix")?,
                            retest: None,
                        };
                        let now = service.change_problem(id, change, said("retest_call")).await.map_err(refuse)?;
                        Ok(json!({"problem": number, "status": now.as_str()}))
                    }
                    _ => Err(failed("`action` is record or update.")),
                }
            }
            Op::StageDone => {
                let stage = service.stage_done(id).await.map_err(refuse)?;
                let next = match stage {
                    ranzip_core::WorkStage::Screens => {
                        "The requirements hold. Go on with the screens in this round if you have room, then call work.stage_done again."
                    }
                    ranzip_core::WorkStage::Architecture => {
                        "The documents hold. The architects close the design next, in a round of their own: end your turn with a short summary of what you wrote."
                    }
                    ranzip_core::WorkStage::Building => {
                        "The change to the plan is kept. End your turn with a short summary: the person approves it, unless it only splits a task and is in force already."
                    }
                    _ => {
                        "The documents hold, and the person reviews them now. Do not change them any more: end your turn with a short summary of what is in them."
                    }
                };
                Ok(json!({"stage": stage.as_str(), "next": next}))
            }
            Op::Prove => {
                let criteria = strings(&args, "criteria")?;
                let kind = match (args.get("command"), args.get("browser")) {
                    (Some(c), None) => {
                        let mut value = c.clone();
                        value["kind"] = json!("command");
                        serde_json::from_value::<ranzip_core::ProofKind>(value)
                            .map_err(|e| failed(format!("`command` is not a command: {e}")))?
                    }
                    (None, Some(b)) => {
                        let mut value = b.clone();
                        value["kind"] = json!("browser");
                        serde_json::from_value::<ranzip_core::ProofKind>(value)
                            .map_err(|e| failed(format!("`browser` is not a walk: {e}")))?
                    }
                    _ => return Err(failed("Give either `command` or `browser`, one of them.")),
                };
                service.prove(id, criteria, kind).await.map_err(refuse)
            }
            Op::ProveScreen => {
                let app =
                    serde_json::from_value::<ranzip_core::AppSpec>(args.get("app").cloned().unwrap_or(Value::Null))
                        .map_err(|e| failed(format!("`app` says how to start the system: {e}")))?;
                let viewport = args.get("viewport").and_then(Value::as_str).map(str::to_string);
                let steps: Vec<ranzip_core::ProofStep> = match args.get("steps") {
                    None | Some(Value::Null) => Vec::new(),
                    Some(list) => serde_json::from_value(list.clone())
                        .map_err(|e| failed(format!("`steps` is a list of steps: {e}")))?,
                };
                service.prove_screen(id, text("screen"), app, text("path"), viewport, steps).await.map_err(refuse)
            }
            Op::Lesson => {
                let global = args.get("scope").and_then(Value::as_str) == Some("global");
                service.propose_lesson(id, &text("text"), global).await.map_err(refuse)?;
                Ok(json!({"proposed": true, "next": "It waits for the person to confirm it."}))
            }
        }
    }
}

/// Keeps the pieces of work that are running moving, for the workflow host.
pub struct WorkTicker {
    service: Arc<WorkService>,
}

impl WorkTicker {
    /// A ticker for a service.
    pub fn new(service: Arc<WorkService>) -> Self {
        Self { service }
    }
}

#[async_trait]
impl Ticker for WorkTicker {
    async fn tick(&self) {
        self.service.tick().await;
    }
}
