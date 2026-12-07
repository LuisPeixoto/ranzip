//! `ranzip assistant` and `ranzip plan` (ADR-0090): ask, read the plan it proposes, and answer it. A yes needs a person at
//! a terminal, who is shown what they say yes to. Saying no or stopping needs nothing.

use std::path::Path;

use ranzip_assistant::assistant::Ask;
use ranzip_assistant::executor::started_runs;
use ranzip_assistant::view::behind;
use ranzip_core::plan::{Decision, Operation, Plan, PlanFilter, PlanStatus, PlanStore, Sensitivity, StepStatus};
use ranzip_core::{ExecutionEngine, ExecutionId, PlanId, TenantId, WorkflowStore};
use ranzip_store::{SqlitePlanStore, SqliteWorkflowStore, database_path};
use serde_json::{Value, json};

use crate::app::{App, CliError, open_engine};
use crate::cli::{AssistantArgs, ModelArgs, ModelChoice, PlanCommand, PlanListArgs, PlanStepArgs, PlanStepCommand};
use crate::commands::{attachments_from, follow_each, still_going};
use crate::follow::{Exit, Printer, ask as yes_or_no, decider, default_mode, follow};
use crate::render::{on_terminal, shorten, visible};

/// What stands behind each step of a plan that is not over: a template's definition, or the stored workflow it names.
pub(crate) type Behind = Vec<Option<(&'static str, Value)>>;

/// Whether a person is typing and reading. A script, a pipe or a screen sent elsewhere is not one.
fn at_terminal() -> bool {
    on_terminal(&std::io::stdin()) && on_terminal(&std::io::stderr())
}

/// `ranzip assistant`: ask, follow the answer, and show the plans it led to.
pub async fn ask(home: &Path, tenant: TenantId, printer: Printer, args: AssistantArgs) -> Result<Exit, CliError> {
    let app = open_engine(home, &tenant, &args.model)?;
    let attachments = attachments_from(home, &app, &args.attach).await?;
    let question = Ask {
        prompt: args.prompt,
        conversation: args.conversation,
        model: args.model.model.as_ref().map(ModelChoice::label),
        screen: None,
        attachments,
        idempotency_key: args.idempotency_key,
        from_person: at_terminal(),
        client: None,
    };
    let run = app.assistant.ask(question).await?;
    let stream = app.engine.subscribe(&tenant, run.id, 0).await?;
    let exit = follow(&app, &tenant, run.id, stream, default_mode(), printer).await?;
    if let Some(conversation) = run.conversation.clone() {
        let filter = PlanFilter { conversation: Some(conversation.clone()), ..PlanFilter::default() };
        let mut proposed = app.assistant.platform.plans.plans(&tenant, &filter).await?;
        proposed.retain(|plan| plan.proposed_by == run.id && plan.status == PlanStatus::Proposed);
        proposed.reverse();
        for plan in &proposed {
            let seen = seen(plan, &**app.workflows.service.store()).await?;
            if printer.json {
                println!("{}", json!({"type": "plan", "plan": shown(plan, &seen)?}));
            } else {
                eprintln!("\n{}", text(plan, &seen)?);
                eprintln!("To go ahead: ranzip plan approve {}    (or: ranzip plan reject {})", plan.id, plan.id);
            }
        }
        if !printer.json {
            eprintln!("To go on, or ask for changes: ranzip assistant --conversation {conversation} \"…\"");
        }
    }
    app.shutdown().await;
    Ok(exit)
}

/// `ranzip plan …`.
pub async fn plan(home: &Path, tenant: TenantId, printer: Printer, command: PlanCommand) -> Result<Exit, CliError> {
    match command {
        PlanCommand::List(args) => list(home, &tenant, printer, args).await,
        PlanCommand::Show(arg) => {
            let plan = read(home, &tenant, arg.id).await?;
            let flows = SqliteWorkflowStore::open(&database_path(home))?;
            let seen = seen(&plan, &flows).await?;
            // Reading is what this command is for, so the plan is its output: it can be piped to a pager.
            if printer.json {
                println!("{}", shown(&plan, &seen)?);
            } else {
                print!("{}", text(&plan, &seen)?);
            }
            Ok(Exit::Done)
        }
        PlanCommand::Approve(args) => {
            require_person("Approving a plan needs you at a terminal, so that you read it first.")?;
            let app = open_engine(home, &tenant, &args.model)?;
            let plan = app.assistant.executor.plan(args.id).await?;
            if plan.status != PlanStatus::Proposed {
                return Err(CliError(format!(
                    "The plan is {}: only a proposed one can be approved.",
                    plan.status.as_str()
                )));
            }
            let seen = seen(&plan, &**app.workflows.service.store()).await?;
            eprintln!("{}", text(&plan, &seen)?);
            eprintln!("{}", summary(&plan, &seen)?);
            for other in replaced_by_approving(&app, &plan).await? {
                eprint!("{}", replacement(&other));
            }
            if !yes_or_no("Approve this plan? Only what is listed is done, and its sensitive steps ask again.".into())
                .await
            {
                eprintln!("Nothing was approved.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            app.assistant.executor.decide(plan.id, &answer(true, &plan.hash)).await?;
            carry_on(app, tenant, printer, &plan, args.no_wait).await
        }
        PlanCommand::Reject(arg) => {
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let plan = app.assistant.executor.plan(arg.id).await?;
            let plan = app.assistant.executor.decide(plan.id, &answer(false, &plan.hash)).await?;
            ended(app, &plan, printer, "The plan was refused. Nothing was done.").await
        }
        PlanCommand::Stop(arg) => {
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let plan = app.assistant.executor.stop(arg.id, &decider()).await?;
            ended(app, &plan, printer, "The plan was stopped. Nothing more of it is applied.").await
        }
        PlanCommand::Step(PlanStepCommand::Approve(args)) => step(home, tenant, printer, args, true).await,
        PlanCommand::Step(PlanStepCommand::Refuse(args)) => step(home, tenant, printer, args, false).await,
    }
}

async fn step(
    home: &Path,
    tenant: TenantId,
    printer: Printer,
    args: PlanStepArgs,
    approve: bool,
) -> Result<Exit, CliError> {
    if approve {
        require_person("Allowing a step needs you at a terminal, so that you read it first.")?;
    }
    let app = open_engine(home, &tenant, &args.model)?;
    let plan = app.assistant.executor.plan(args.id).await?;
    let number = args.step as usize;
    let index = number - 1;
    let Some(step) = plan.steps.get(index) else {
        return Err(CliError(format!("The plan has no step {number}.")));
    };
    if step.status != StepStatus::Waiting {
        return Err(CliError(format!("Step {number} is not waiting for an answer.")));
    }
    if approve {
        let seen = seen(&plan, &**app.workflows.service.store()).await?;
        eprintln!("{}", step_text(&plan, index, &seen)?);
        eprintln!("{}", index_line(&plan, index, None)?);
        if !yes_or_no("Allow this step?".into()).await {
            eprintln!("It still waits.");
            app.shutdown().await;
            return Ok(Exit::Waiting);
        }
    }
    let hash = step.hash.clone();
    app.assistant.executor.decide_step(plan.id, index, &answer(approve, &hash)).await?;
    carry_on(app, tenant, printer, &plan, args.no_wait).await
}

/// The plans of the same conversation that approving this one ends.
pub(crate) async fn replaced_by_approving(app: &App, plan: &Plan) -> Result<Vec<Plan>, CliError> {
    let filter = PlanFilter { conversation: Some(plan.conversation.clone()), open: true, limit: usize::MAX };
    let mut others = app.assistant.platform.plans.plans(&plan.tenant, &filter).await?;
    others.retain(|other| other.id != plan.id && other.status.is_running());
    Ok(others)
}

/// What a person is told of a running plan that an approval ends. Its title was written by a model, so it stands on a line
/// of its own, after what Ranzip says.
pub(crate) fn replacement(other: &Plan) -> String {
    let mut out = String::new();
    let sentence = format!(
        "Approving it replaces the plan {}, which is being applied: what is left of it is not done. Its title:",
        other.id
    );
    put(&mut out, 0, 2, &sentence);
    put(&mut out, 4, 4, &squeeze(&one_line(&other.title)));
    out
}

/// Apply what may be applied after an answer, say where the plan stands, and follow the runs this answer started. Those
/// started earlier are not this command's: nothing here is working on them.
async fn carry_on(
    app: App,
    tenant: TenantId,
    printer: Printer,
    before: &Plan,
    no_wait: bool,
) -> Result<Exit, CliError> {
    if let Err(error) = app.hub.manager.start_all().await {
        eprintln!("ranzip: some MCP servers did not start: {error}");
    }
    let plan = match app.assistant.executor.apply(before.id).await {
        Ok(plan) => plan,
        Err(error) => {
            eprintln!("Your answer is kept. `ranzip recover` takes the plan up again.");
            return Err(error.into());
        }
    };
    let seen = seen(&plan, &**app.workflows.service.store()).await?;
    print(&plan, &seen, printer)?;
    let mut exit = match plan.status {
        PlanStatus::Failed => Exit::Failed,
        PlanStatus::Waiting => Exit::Waiting,
        PlanStatus::Stopped => Exit::Cancelled,
        _ => Exit::Done,
    };
    if !printer.json {
        hints(&plan);
    }
    let earlier = started_runs(before);
    let (earlier, new): (Vec<ExecutionId>, Vec<ExecutionId>) =
        started_runs(&plan).into_iter().partition(|id| earlier.contains(id));
    let mut left = still_going(&app, &tenant, earlier).await.len();
    if no_wait {
        left += still_going(&app, &tenant, new).await.len();
    } else {
        // Every run this answer started is followed, one that already ended too: it may have ended before anyone looked, and
        // its answer is what the person came for.
        exit = exit.worse(follow_each(&app, &tenant, new, default_mode(), printer).await?);
    }
    if left > 0 && !printer.json {
        eprintln!(
            "Runs the plan started are not over. `ranzip list` shows them; `ranzip recover`, `ranzip approve` or `ranzip resume` takes each on."
        );
    }
    app.shutdown().await;
    Ok(exit)
}

async fn ended(app: App, plan: &Plan, printer: Printer, sentence: &str) -> Result<Exit, CliError> {
    if printer.json {
        print(plan, &Vec::new(), printer)?;
    } else {
        eprintln!("{sentence}");
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

fn require_person(otherwise: &str) -> Result<(), CliError> {
    if at_terminal() { Ok(()) } else { Err(CliError(otherwise.to_string())) }
}

/// A person's answer about exactly what has this fingerprint.
fn answer(approve: bool, hash: &str) -> Decision {
    Decision { approve, hash: hash.to_string(), by: decider(), automatic: false }
}

/// Reading takes no lock, so a plan can be read while the app is open.
async fn read(home: &Path, tenant: &TenantId, id: PlanId) -> Result<Plan, CliError> {
    let store = SqlitePlanStore::open(&database_path(home))?;
    store.plan(tenant, id).await?.ok_or_else(|| CliError("There is no plan with that id.".to_string()))
}

async fn list(home: &Path, tenant: &TenantId, printer: Printer, args: PlanListArgs) -> Result<Exit, CliError> {
    let store = SqlitePlanStore::open(&database_path(home))?;
    let filter = PlanFilter { conversation: args.conversation, open: args.open, ..PlanFilter::default() };
    let plans = store.plans(tenant, &filter).await?;
    if printer.json {
        println!("{}", serde_json::to_string(&plans)?);
    } else if plans.is_empty() {
        eprintln!("There are no plans. Ask the assistant for one: ranzip assistant \"…\"");
    } else {
        for plan in &plans {
            let over = plan.steps.iter().filter(|s| s.status.is_over()).count();
            println!(
                "{}  {:<9}  {over}/{}  {}",
                plan.id,
                plan.status.as_str(),
                plan.steps.len(),
                shorten(&one_line(&plan.title), 80)
            );
        }
    }
    Ok(Exit::Done)
}

pub(crate) async fn seen(plan: &Plan, flows: &dyn WorkflowStore) -> Result<Behind, CliError> {
    let mut out = Vec::with_capacity(plan.steps.len());
    for (index, step) in plan.steps.iter().enumerate() {
        // What a step that is over named may have changed since: only a template still says what it brought.
        let stored = !step.status.is_over();
        let found = behind(plan, index, flows).await?;
        out.push(found.filter(|(label, _)| stored || *label == "brings"));
    }
    Ok(out)
}

/// A plan as `--json` prints it: what is stored, and with each step what stands behind it.
fn shown(plan: &Plan, seen: &Behind) -> Result<Value, CliError> {
    let mut out = serde_json::to_value(plan)?;
    if let Some(steps) = out["steps"].as_array_mut() {
        for (row, found) in steps.iter_mut().zip(seen) {
            if let Some((label, value)) = found {
                row[*label] = value.clone();
            }
        }
    }
    Ok(out)
}

fn print(plan: &Plan, seen: &Behind, printer: Printer) -> Result<(), CliError> {
    if printer.json {
        println!("{}", shown(plan, seen)?);
    } else {
        eprintln!("{}", text(plan, seen)?);
    }
    Ok(())
}

fn one_line(text: &str) -> String {
    visible(&text.replace('\n', " "))
}

/// The widest line written: Ranzip breaks lines itself, so that a terminal never carries text over to the first column.
const WIDTH: usize = 78;
/// The longest run of blanks written as it is.
const BLANKS: usize = 24;

/// How many columns a character may take. Everything from the East Asian blocks up counts twice, symbols and emoji
/// included: counting too much only breaks a line earlier.
fn columns(c: char) -> usize {
    if c < '\u{1100}' { 1 } else { 2 }
}

/// One line, broken where it is too long and indented further where it goes on.
fn put(out: &mut String, first: usize, rest: usize, line: &str) {
    let chars: Vec<char> = line.chars().collect();
    let (mut start, mut pad) = (0, first);
    loop {
        let room = WIDTH.saturating_sub(pad).max(20);
        let (mut end, mut used, mut word) = (start, 0, None);
        while end < chars.len() && used + columns(chars[end]) <= room {
            // A line may be broken after a space, or before a character that was written out.
            if chars[end] == ' ' {
                word = Some(end + 1);
            } else if chars[end] == '\\' {
                word = Some(end);
            }
            used += columns(chars[end]);
            end += 1;
        }
        if end < chars.len()
            && let Some(at) = word.filter(|at| *at > start)
        {
            end = at;
        }
        let piece: String = chars[start..end].iter().collect();
        out.push_str(&" ".repeat(pad));
        out.push_str(piece.trim_end());
        out.push('\n');
        if end >= chars.len() {
            return;
        }
        (start, pad) = (end, rest.min(WIDTH / 2));
    }
}

/// A long run of blanks, said instead of written: it would push what follows out of sight.
fn squeeze(line: &str) -> String {
    let mut out = String::new();
    let mut run = String::new();
    for c in line.chars().map(Some).chain([None]) {
        if let Some(c) = c.filter(|c| c.is_whitespace()) {
            run.push(c);
            continue;
        }
        let length = run.chars().count();
        if length > BLANKS {
            out.push_str(&format!("[{length} spaces]"));
        } else {
            out.push_str(&run);
        }
        run.clear();
        out.extend(c);
    }
    out
}

/// The lines of a text as they are written, with rows of empty ones, and of one repeated, counted.
fn lines(text: &str) -> Vec<String> {
    once_each(spaced(text))
}

/// A line that follows itself twice or more is written once, with how often it came again.
fn once_each(lines: Vec<String>) -> Vec<String> {
    let mut out = Vec::new();
    let mut lines = lines.into_iter().peekable();
    while let Some(line) = lines.next() {
        let mut again = 0;
        while lines.next_if(|next| *next == line).is_some() {
            again += 1;
        }
        out.push(line.clone());
        match again {
            0 => {}
            1 => out.push(line),
            more => out.push(format!("[the line above {more} more times]")),
        }
    }
    out
}

fn spaced(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let mut empty = 0;
    for line in visible(text).split('\n').map(Some).chain([None]) {
        if line.is_some_and(|l| l.trim().is_empty()) {
            empty += 1;
            continue;
        }
        match empty {
            0 => {}
            1 => out.push(String::new()),
            more => out.push(format!("[{more} empty lines]")),
        }
        empty = 0;
        out.extend(line.map(squeeze));
    }
    out
}

/// Text under a label, every line indented, so that nothing in it can pass for a line of Ranzip's own.
fn block(out: &mut String, indent: usize, label: &str, text: &str) {
    let label = one_line(label);
    let lines = lines(text);
    match lines.as_slice() {
        [] => put(out, indent, indent + 2, &format!("{label}: (empty)")),
        [only] if only.is_empty() => put(out, indent, indent + 2, &format!("{label}: (empty)")),
        [only] => put(out, indent, indent + 2, &format!("{label}: {only}")),
        _ => {
            put(out, indent, indent + 2, &format!("{label}:"));
            for line in &lines {
                put(out, indent + 2, indent + 4, line);
            }
        }
    }
}

/// Every field of a value, in full: what a person approves is what they could read.
fn fields(out: &mut String, indent: usize, value: &Value) -> Result<(), CliError> {
    let Value::Object(map) = value else { return Ok(()) };
    for (name, value) in map {
        match value {
            Value::Null => {}
            _ if name == "op" => {}
            Value::String(text) => block(out, indent, name, text),
            Value::Object(_) => block(out, indent, name, &serde_json::to_string_pretty(value)?),
            Value::Array(items) if items.iter().any(Value::is_object) => {
                block(out, indent, name, &serde_json::to_string_pretty(value)?)
            }
            _ => block(out, indent, name, &value.to_string()),
        }
    }
    Ok(())
}

/// A task as the person can find it. A plan counts the step that makes it from 0, and the screen counts from 1.
fn task_named(plan: &Plan, reference: &Value) -> String {
    let Some(index) = reference.get("step").and_then(Value::as_u64) else {
        return reference.as_str().map_or_else(|| reference.to_string(), str::to_string);
    };
    let index = usize::try_from(index).unwrap_or(usize::MAX);
    let mut out = format!("the task made by step {}", index.saturating_add(1));
    if let Some(step) = plan.steps.get(index) {
        if let Operation::CreateTask { title, .. } = &step.operation {
            out.push_str(&format!(" “{title}”"));
        }
        if let Some(key) = &step.result {
            out.push_str(&format!(" ({key})"));
        }
    }
    out
}

/// A step's operation as it is written, with the tasks it points at named.
fn operation_of(plan: &Plan, index: usize) -> Result<Value, CliError> {
    let Some(step) = plan.steps.get(index) else { return Ok(Value::Null) };
    let mut operation = serde_json::to_value(&step.operation)?;
    if let Some(task) = operation.get("task").filter(|t| !t.is_null()) {
        operation["task"] = Value::String(task_named(plan, task));
    }
    if let Some(waits) = operation.get("depends_on").and_then(Value::as_array).filter(|w| !w.is_empty()) {
        let named: Vec<String> = waits.iter().map(|task| task_named(plan, task)).collect();
        operation["depends_on"] = Value::String(named.join("; "));
    }
    Ok(operation)
}

fn op_name(operation: &Value) -> String {
    operation["op"].as_str().unwrap_or_default().replace('_', " ")
}

/// The longest plan that is likely still on the screen when the question comes.
const SCREENFUL: usize = 60;

/// One step in a line: its number, what it does, to what, and how much there is to read about it.
fn index_line(plan: &Plan, index: usize, written: Option<usize>) -> Result<String, CliError> {
    const NAMES: [&str; 11] =
        ["slug", "key", "task", "title", "agent", "team", "workflow", "project", "template", "catalogue", "what"];
    let operation = operation_of(plan, index)?;
    let target = NAMES.iter().find_map(|name| operation[*name].as_str()).unwrap_or_default();
    let asks = plan.steps.get(index).is_some_and(|step| !step.sensitivity.is_empty());
    let asks = if asks { "  (asks again)" } else { "" };
    let length = written.map_or_else(String::new, |lines| format!("  · {lines} lines"));
    let line = format!("{}. {} {}{asks}{length}", index + 1, op_name(&operation), shorten(&one_line(target), 40));
    let mut out = String::new();
    put(&mut out, 2, 6, &line);
    Ok(out.trim_end().to_string())
}

/// How much there is to answer, in lines of Ranzip's own: shown next to the question, however long the plan is.
pub(crate) fn summary(plan: &Plan, seen: &Behind) -> Result<String, CliError> {
    let steps = plan.steps.len();
    let plural = if steps == 1 { "step" } else { "steps" };
    let mut out =
        format!("This plan has {steps} {plural}. What you approve is all that is written of it: read it all.\n");
    let mut total = 0;
    for index in 0..steps {
        let written = step_text(plan, index, seen)?.lines().count();
        total += written;
        out.push_str(&index_line(plan, index, Some(written))?);
        out.push('\n');
    }
    if total > SCREENFUL {
        out.push_str(&format!("It is long. To read it at leisure: ranzip plan show {} | less\n", plan.id));
    }
    Ok(out)
}

fn reason(sensitivity: Sensitivity) -> &'static str {
    match sensitivity {
        Sensitivity::Removes => "it archives or deletes something",
        Sensitivity::WidensAccess => "an agent gets more it may reach or change",
        Sensitivity::ElevatesLevel => "an agent may do more without asking",
        Sensitivity::ChangesTrusted => "it rewrites what an agent that acts without asking is told",
        Sensitivity::Connects => "it connects something outside",
        Sensitivity::Spends => "it starts a run, which spends",
        Sensitivity::Unattended => "something will run with nobody watching",
        Sensitivity::GrantsAutonomy => "a worker may act more on its own",
        Sensitivity::SetsBudget => "a worker may spend, or spend more",
    }
}

fn reasons(found: &[Sensitivity]) -> String {
    found.iter().map(|r| reason(*r)).collect::<Vec<_>>().join("; ")
}

/// The word a stored value is written with, spaced for reading.
fn word<T: serde::Serialize>(value: &T) -> Result<String, CliError> {
    Ok(serde_json::to_value(value)?.as_str().unwrap_or_default().replace('_', " "))
}

/// One step with everything about it.
fn step_text(plan: &Plan, index: usize, seen: &Behind) -> Result<String, CliError> {
    let Some(step) = plan.steps.get(index) else { return Ok(String::new()) };
    let operation = operation_of(plan, index)?;
    let mut out = format!("  {}. {}  [{}]\n", index + 1, op_name(&operation), word(&step.status)?);
    fields(&mut out, 7, &operation)?;
    match seen.get(index) {
        Some(Some((label, Value::String(sentence)))) => block(&mut out, 5, label, sentence),
        Some(Some((label, value))) => {
            out.push_str(&format!("     {label}:\n"));
            fields(&mut out, 7, value)?;
        }
        _ => {}
    }
    if !step.why.is_empty() {
        block(&mut out, 5, "why", &step.why);
    }
    if !step.sensitivity.is_empty() {
        block(&mut out, 5, "asks again", &reasons(&step.sensitivity));
    }
    if !step.acts.is_empty() {
        block(&mut out, 5, "will act without asking", &step.acts.join(", "));
    }
    if let Some(result) = &step.result {
        block(&mut out, 5, "result", result);
    }
    if let Some(note) = &step.error {
        block(&mut out, 5, "note", note);
    }
    Ok(out)
}

/// The whole plan.
pub(crate) fn text(plan: &Plan, seen: &Behind) -> Result<String, CliError> {
    let mut out = format!("Plan {} · {}\n", plan.id, plan.status.as_str());
    put(&mut out, 2, 4, &squeeze(&one_line(&plan.title)));
    if !plan.summary.is_empty() {
        block(&mut out, 2, "summary", &plan.summary);
    }
    if !plan.reused.is_empty() {
        out.push_str("Uses what exists:\n");
        for used in &plan.reused {
            let note = if used.note.is_empty() { String::new() } else { format!(": {}", used.note) };
            let line = format!("- {} {}{note}", word(&used.kind)?, used.name);
            put(&mut out, 2, 4, &squeeze(&one_line(&line)));
        }
    }
    if !plan.not_possible.is_empty() {
        out.push_str("Not possible yet:\n");
        for what in &plan.not_possible {
            put(&mut out, 2, 4, &squeeze(&one_line(&format!("- {what}"))));
        }
    }
    out.push_str("Steps:\n");
    for index in 0..plan.steps.len() {
        out.push_str(&step_text(plan, index, seen)?);
    }
    Ok(out)
}

/// What the person can do next with a plan that was just taken further.
fn hints(plan: &Plan) {
    let id = plan.id;
    for (index, step) in plan.steps.iter().enumerate() {
        let number = index + 1;
        match step.status {
            StepStatus::Waiting => eprintln!(
                "Step {number} waits for your own answer: {}.\n  ranzip plan step approve {id} {number}\n  ranzip plan step refuse {id} {number}",
                reasons(&step.sensitivity)
            ),
            StepStatus::NeedsYou => eprintln!("Step {number} is left for you to do."),
            _ => {}
        }
    }
    match plan.status {
        PlanStatus::Done => eprintln!("The plan is done."),
        PlanStatus::Failed => eprintln!("The plan failed. Ask the assistant to propose a correction."),
        _ => {}
    }
}
