//! `ranzip work` (ADR-0092): the work agents do in rounds, inside an envelope a person approved. Reading is free. What only a person
//! may do (answering a question, widening the envelope, taking the branch, throwing the copy away) needs a terminal, where the
//! person is shown what they are saying yes to; no flag skips it.

use std::path::Path;
use std::time::Duration;

use ranzip_core::{Envelope, ExecutionEngine, TenantId, Work, WorkFilter, WorkId, WorkStatus};
use serde_json::json;

use crate::app::{App, CliError, open_engine};
use crate::cli::{ModelArgs, WorkCommand, WorkExtendArgs, WorkListArgs, WorkModeArgs};
use crate::follow::{Exit, Printer, ask as yes_or_no, decider};
use crate::render::{on_terminal, shorten, visible};

mod plan;

/// Text a model or a person wrote, on one line: a line break in it must not start a line of ours, such as a question that is not there.
fn one_line(text: &str) -> String {
    visible(text).split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Whether a person is typing and reading. A script, a pipe or a screen sent elsewhere is not one.
fn at_terminal() -> bool {
    on_terminal(&std::io::stdin()) && on_terminal(&std::io::stderr())
}

pub(crate) fn require_person(otherwise: &str) -> Result<(), CliError> {
    if at_terminal() { Ok(()) } else { Err(CliError(otherwise.to_string())) }
}

/// `ranzip work …`.
pub async fn work(home: &Path, tenant: TenantId, printer: Printer, command: WorkCommand) -> Result<Exit, CliError> {
    match command {
        WorkCommand::List(args) => list(home, &tenant, printer, args).await,
        WorkCommand::Show(arg) => {
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let work = app.work.get(arg.id).await?;
            if printer.json {
                println!("{}", serde_json::to_string(&work).map_err(|e| CliError(e.to_string()))?);
            } else {
                print!("{}", text(&work));
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Calls(args) => calls_of(home, &tenant, printer, args).await,
        WorkCommand::Report(args) => report_of(home, &tenant, args).await,
        WorkCommand::Mode(args) => mode_of(home, tenant, printer, args).await,
        WorkCommand::Problem(args) => problem_of(home, &tenant, printer, args).await,
        WorkCommand::Continue(args) => {
            let app = open_engine(home, &tenant, &args.model)?;
            if let Err(error) = app.hub.manager.start_all().await {
                eprintln!("ranzip: some MCP servers did not start: {error}");
            }
            // Work that is running already (a round was left in its checkpoint when the program that started it ended) is not started again:
            // its round is taken up, and with `--wait` followed.
            let current = app.work.get(args.id).await?;
            let work = if current.status == WorkStatus::Running {
                // The program that started the round may be gone; a run it left in the middle of a step is put back in the queue.
                app.engine.recover().await?;
                current
            } else {
                app.work.resume(args.id).await?
            };
            say(printer, &work, "Going on.");
            if args.wait {
                let exit = wait(&app, args.id, printer).await?;
                app.shutdown().await;
                return Ok(exit);
            }
            eprintln!(
                "A round is running. `ranzip work continue {} --wait` or `ranzip serve` keeps the rounds moving.",
                args.id
            );
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Pause(arg) => {
            control(home, &tenant, printer, arg.id, "Paused.", |app, id| {
                Box::pin(async move { app.work.pause(id).await })
            })
            .await
        }
        WorkCommand::Stop(arg) => {
            control(home, &tenant, printer, arg.id, "Stopped. Its copy is kept.", |app, id| {
                Box::pin(async move { app.work.stop(id).await })
            })
            .await
        }
        WorkCommand::Extend(args) => extend(home, tenant, printer, args).await,
        WorkCommand::Answer(args) => {
            require_person("Answering a question of the work needs you at a terminal, so that you read it first.")?;
            let app = open_engine(home, &tenant, &args.model)?;
            let work = app.work.get(args.id).await?;
            let Some(question) = work.decisions.iter().find(|d| d.id == args.question) else {
                return Err(CliError(format!("The work has no question {}.", args.question)));
            };
            if question.answer.is_some() {
                return Err(CliError(format!("Question {} was answered already.", question.id)));
            }
            eprintln!("Question {} of “{}”:", question.id, one_line(&work.title));
            eprintln!("  {}", one_line(&question.question));
            if !question.options.is_empty() {
                eprintln!(
                    "  Options: {}",
                    question.options.iter().map(|o| one_line(o)).collect::<Vec<_>>().join(" | ")
                );
            }
            eprintln!("Your answer: {}", one_line(&args.text));
            if !yes_or_no("Give this answer? The work goes on with it.".into()).await {
                eprintln!("Nothing was answered.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            let hash = question.hash.clone();
            let work = app.work.answer(args.id, args.question, &hash, &args.text, &decider(), false).await?;
            say(printer, &work, "Answered.");
            carry_on(&work);
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Review(arg) => {
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let review = app.work.review(arg.id).await?;
            if printer.json {
                println!("{}", serde_json::to_string(&review).map_err(|e| CliError(e.to_string()))?);
            } else {
                print!("{}", review_text(&review));
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Start(args) => {
            require_person("Starting a build needs you at a terminal, so that you read what you approve first.")?;
            let app = open_engine(home, &tenant, &args.model)?;
            let review = app.work.review(args.id).await?;
            if review.hash.as_deref() != Some(args.hash.as_str()) || !review.current {
                app.shutdown().await;
                return Err(CliError(
                    "That is not the review of what the documents say now. Run `ranzip work review` again and read it."
                        .into(),
                ));
            }
            eprint!("{}", review_text(&review));
            if let Some(build) = &review.build {
                eprintln!("The build will run on this envelope:");
                eprint!("{}", envelope_text(build));
            }
            if !yes_or_no("Start the build? Agents then write the code inside this envelope.".into()).await {
                eprintln!("Nothing was started.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            let work = app.work.start_build(args.id, &args.hash, &decider(), false).await?;
            say(printer, &work, "The build started.");
            carry_on(&work);
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Plan(arg) => plan::plan(home, &tenant, printer, arg.id).await,
        WorkCommand::Replan(args) => plan::replan(home, &tenant, printer, args).await,
        WorkCommand::ReplanApprove(args) => plan::approve(home, &tenant, printer, args).await,
        WorkCommand::ReplanDrop(arg) => plan::drop_change(home, &tenant, printer, arg.id).await,
        WorkCommand::Revise(args) => {
            require_person("Asking for a change needs you at a terminal.")?;
            let app = open_engine(home, &tenant, &args.model)?;
            let work = app.work.get(args.id).await?;
            eprintln!("Change to ask of “{}”: {}", one_line(&work.title), one_line(&args.text));
            if !yes_or_no("Ask for it? The team changes the documents and you review them again.".into()).await {
                eprintln!("Nothing was asked.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            let work = if args.plan {
                app.work.revise_plan(args.id, &args.text, &decider()).await?
            } else {
                app.work.revise(args.id, &args.text, &decider()).await?
            };
            say(printer, &work, "Asked. A round changes the documents.");
            carry_on(&work);
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Diff(args) => {
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            if let Some(file) = &args.file {
                let (patch, truncated) = app.work.patch(args.id, Some(file)).await?;
                print!("{patch}");
                if truncated {
                    eprintln!("(the patch was cut: it is larger than what is shown)");
                }
            } else {
                let summary = app.work.changes(args.id).await?;
                if printer.json {
                    let files: Vec<_> = summary
                        .files
                        .iter()
                        .map(|f| json!({"path": f.path, "added": f.added, "removed": f.removed}))
                        .collect();
                    println!(
                        "{}",
                        json!({"files": files, "total_files": summary.total_files, "added": summary.added,
                            "removed": summary.removed, "truncated": summary.truncated})
                    );
                } else {
                    for f in &summary.files {
                        let figure = |n: Option<u64>| n.map_or("-".to_string(), |n| n.to_string());
                        println!("+{:<5} -{:<5} {}", figure(f.added), figure(f.removed), one_line(&f.path));
                    }
                    println!(
                        "{} file{} changed, {} added, {} removed{}",
                        summary.total_files,
                        if summary.total_files == 1 { "" } else { "s" },
                        summary.added,
                        summary.removed,
                        if summary.truncated { " (the list is cut)" } else { "" }
                    );
                }
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Proofs(args) => proofs_of(home, &tenant, printer, args).await,
        WorkCommand::Deliver(arg) => {
            require_person("Taking the branch changes your repository, so it needs you at a terminal.")?;
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let work = app.work.get(arg.id).await?;
            let (Some(space), Some(delivered)) = (&work.workspace, &work.deliverable) else {
                return Err(CliError("Nothing was handed over yet, or the copy is gone.".into()));
            };
            eprintln!(
                "“{}” handed over {} file(s): +{} -{}.",
                one_line(&work.title),
                delivered.files_changed,
                delivered.added,
                delivered.removed
            );
            for e in &delivered.evidence {
                eprintln!("  proof: {} exited {}", one_line(&e.command.join(" ")), e.exit_code);
            }
            let (branch, repository) = (one_line(&space.branch), one_line(&space.repository));
            let question = if work.delivered.is_some() {
                eprintln!(
                    "This moves the branch {branch} of {repository} on to the new work. Nothing is merged or pushed."
                );
                "Move the branch on?"
            } else {
                eprintln!("This adds the branch {branch} to {repository}. Nothing is merged or pushed.");
                "Add the branch?"
            };
            if !yes_or_no(question.into()).await {
                eprintln!("Nothing was added.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            let branch = app.work.deliver_branch(arg.id).await?;
            if printer.json {
                println!("{}", json!({"branch": branch}));
            } else {
                eprintln!("The branch {branch} is in your repository. Review it, then merge it yourself.");
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Undo(arg) => {
            require_person("Taking the branch back changes your repository, so it needs you at a terminal.")?;
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let work = app.work.get(arg.id).await?;
            let Some(space) = &work.workspace else {
                return Err(CliError("This work has no copy of a repository.".into()));
            };
            eprintln!(
                "This removes the branch {} from {}, only if it is still what was delivered and you are not on it. Nothing else changes.",
                one_line(&space.branch),
                one_line(&space.repository)
            );
            if !yes_or_no("Take the branch back?".into()).await {
                eprintln!("Nothing was removed.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            let by = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "person".into());
            let branch = app.work.undo_delivery(arg.id, &by).await?;
            let work = app.work.get(arg.id).await?;
            say(printer, &work, &format!("The branch {} is out of the repository.", one_line(&branch)));
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkCommand::Outbox(command) => crate::outbox::outbox(home, tenant, printer, command).await,
        WorkCommand::Discard(arg) => {
            require_person("Discarding the copy deletes files, so it needs you at a terminal.")?;
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let work = app.work.get(arg.id).await?;
            eprintln!(
                "This stops “{}” if it runs and deletes its copy of the repository. The record stays.",
                one_line(&work.title)
            );
            if !yes_or_no("Delete the copy?".into()).await {
                eprintln!("Nothing was deleted.");
                app.shutdown().await;
                return Ok(Exit::Waiting);
            }
            let work = app.work.discard(arg.id).await?;
            say(printer, &work, "The copy was removed.");
            app.shutdown().await;
            Ok(Exit::Done)
        }
    }
}

type Controlled<'a> = std::pin::Pin<Box<dyn std::future::Future<Output = ranzip_core::Result<Work>> + Send + 'a>>;

async fn control(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    id: WorkId,
    done: &str,
    act: impl for<'a> FnOnce(&'a App, WorkId) -> Controlled<'a>,
) -> Result<Exit, CliError> {
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let work = act(&app, id).await?;
    say(printer, &work, done);
    app.shutdown().await;
    Ok(Exit::Done)
}

fn say(printer: Printer, work: &Work, sentence: &str) {
    if printer.json {
        println!("{}", json!({"work": work.id.to_string(), "status": work.status.as_str()}));
    } else {
        eprintln!("{sentence} “{}” is {}.", one_line(&work.title), work.status.as_str());
        if let Some(note) = &work.note {
            eprintln!("  {}", one_line(note));
        }
    }
}

/// A command that starts a round ends before the round does: say how it is carried on.
fn carry_on(work: &Work) {
    if work.status == WorkStatus::Running {
        eprintln!(
            "This command does not wait. `ranzip work continue {} --wait` or `ranzip serve` carries the round to its end.",
            work.id
        );
    }
}

async fn list(home: &Path, tenant: &TenantId, printer: Printer, args: WorkListArgs) -> Result<Exit, CliError> {
    use WorkStatus::*;
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let filter = WorkFilter {
        status: args.open.then(|| vec![Planned, Running, WaitingYou, Paused]),
        conversation: args.conversation,
        limit: Some(200),
    };
    let works = app.work.list(&filter).await?;
    if printer.json {
        println!("{}", serde_json::to_string(&works).map_err(|e| CliError(e.to_string()))?);
    } else if works.is_empty() {
        eprintln!("No work yet. Ask the assistant for something that is worth a few rounds.");
    } else {
        for w in &works {
            let (cost, _, rounds) = w.spent();
            println!(
                "{}  {:<11} {} round{}  {}  {}",
                w.id,
                w.status.as_str(),
                rounds,
                if rounds == 1 { " " } else { "s" },
                money(cost),
                shorten(&one_line(&w.title), 60)
            );
        }
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

async fn extend(home: &Path, tenant: TenantId, printer: Printer, args: WorkExtendArgs) -> Result<Exit, CliError> {
    require_person("Widening the envelope spends more and needs you at a terminal, so that you read it first.")?;
    let raw = std::fs::read_to_string(&args.envelope)
        .map_err(|e| CliError(format!("Cannot read {}: {e}", args.envelope.display())))?;
    let envelope: Envelope = serde_json::from_str(&raw)
        .map_err(|e| CliError(format!("{} is not an envelope: {e}", args.envelope.display())))?;
    envelope.validate().map_err(|e| CliError(e.to_string()))?;
    let app = open_engine(home, &tenant, &args.model)?;
    let work = app.work.get(args.id).await?;
    eprintln!("“{}” has now:", one_line(&work.title));
    eprint!("{}", envelope_text(&work.envelope));
    eprintln!("It would have:");
    eprint!("{}", envelope_text(&envelope));
    if !yes_or_no("Widen the envelope? From the next round the work may use all of it without asking.".into()).await {
        eprintln!("Nothing was changed.");
        app.shutdown().await;
        return Ok(Exit::Waiting);
    }
    let work = app.work.extend(args.id, envelope, &decider()).await?;
    say(printer, &work, "The envelope was widened.");
    if args.wait {
        let exit = wait(&app, args.id, printer).await?;
        app.shutdown().await;
        return Ok(exit);
    }
    carry_on(&work);
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work mode`: change only what happens to a call the envelope does not allow. The person reads the change and says yes.
async fn mode_of(home: &Path, tenant: TenantId, printer: Printer, args: WorkModeArgs) -> Result<Exit, CliError> {
    require_person("Changing who decides the calls of a work needs you at a terminal, so that you read it first.")?;
    let app = open_engine(home, &tenant, &args.model)?;
    let work = app.work.get(args.id).await?;
    let mut envelope = work.envelope.clone();
    envelope.permissions = args.mode;
    eprintln!("“{}” has now: {}.", one_line(&work.title), work.envelope.permissions.as_str());
    eprintln!("It would have: {}. {}", args.mode.as_str(), mode_meaning(args.mode));
    if !yes_or_no("Change it? It applies from the next round.".into()).await {
        eprintln!("Nothing was changed.");
        app.shutdown().await;
        return Ok(Exit::Waiting);
    }
    let work = app.work.extend(args.id, envelope, &decider()).await?;
    say(printer, &work, &format!("The work now runs in {} mode.", args.mode.as_str()));
    if args.wait {
        let exit = wait(&app, args.id, printer).await?;
        app.shutdown().await;
        return Ok(exit);
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

fn mode_meaning(mode: ranzip_core::PermissionMode) -> &'static str {
    use ranzip_core::PermissionMode::*;
    match mode {
        Manual => "Every call that needs a yes waits for you.",
        Automatic => "The coordinator decides those calls and hands you only what it must.",
        Bypass => "Nobody is asked: every agent may use everything the envelope grants.",
        Contained => {
            "Any command runs inside the copy and the sandbox; what leaves the computer waits in the outbox for you."
        }
    }
}

/// Keep the rounds moving until the work needs somebody or is over.
async fn wait(app: &App, id: WorkId, printer: Printer) -> Result<Exit, CliError> {
    let mut seen = (0usize, String::new());
    loop {
        app.work.tick().await;
        let work = app.work.get(id).await?;
        let now = (work.rounds.len(), work.status.as_str().to_string());
        if now != seen {
            if !printer.json {
                eprintln!("round {} · {}", work.rounds.len(), work.status.as_str());
            }
            seen = now;
        }
        if work.status != WorkStatus::Running {
            return Ok(report(&work, printer));
        }
        // A round that waits for a person's approval cannot go on by itself, and this program holds the data folder the answer needs:
        // say what to answer and let go. In automatic mode only what the coordinator handed to a person counts.
        let pending = app.work.approvals_for_person(id).await?;
        if !pending.is_empty() {
            return Ok(report_approvals(&work, &pending, printer));
        }
        tokio::select! {
            _ = tokio::time::sleep(Duration::from_secs(1)) => {}
            _ = tokio::signal::ctrl_c() => {
                eprintln!("Not waiting any more. `ranzip work continue {id} --wait` or `ranzip serve` takes it up again.");
                return Ok(Exit::Paused);
            }
        }
    }
}

/// Tell a person which approvals a round is waiting for, and how to answer them. Exits as waiting for a person.
fn report_approvals(work: &Work, pending: &[ranzip_core::TreeApproval], printer: Printer) -> Exit {
    if printer.json {
        let items: Vec<_> = pending
            .iter()
            .map(|p| {
                json!({
                    "execution": p.execution.to_string(),
                    "approval": p.approval.id.to_string(),
                    "tool": p.approval.tool,
                    "agent": p.agent,
                })
            })
            .collect();
        println!("{}", json!({"work": work.id.to_string(), "status": "waiting_approval", "approvals": items}));
    } else {
        eprintln!("“{}” waits for you to answer {} approval(s):", one_line(&work.title), pending.len());
        for p in pending {
            eprintln!(
                "  {} asks for {} with {}",
                p.agent.as_deref().unwrap_or("the coordinator"),
                p.approval.tool,
                one_line(&p.approval.arguments.to_string())
            );
            eprintln!("  Answer it with: ranzip approve {} {}   (or ranzip deny …)", p.execution, p.approval.id);
        }
        eprintln!("  Then go on with: ranzip work continue {} --wait", work.id);
    }
    Exit::Waiting
}

fn report(work: &Work, printer: Printer) -> Exit {
    if printer.json {
        println!("{}", json!({"work": work.id.to_string(), "status": work.status.as_str(), "note": work.note}));
    } else {
        eprintln!("“{}” is {}.", one_line(&work.title), work.status.as_str());
        if let Some(note) = &work.note {
            eprintln!("  {}", one_line(note));
        }
        for d in work.open_decisions() {
            eprintln!("  Question {}: {}", d.id, one_line(&d.question));
            eprintln!("  Answer it with: ranzip work answer {} {} \"…\"", work.id, d.id);
        }
        if work.status == WorkStatus::Done {
            eprintln!("  See what it changed: ranzip work diff {}", work.id);
        }
    }
    match work.status {
        WorkStatus::Done => Exit::Done,
        WorkStatus::Failed => Exit::Failed,
        WorkStatus::WaitingYou | WorkStatus::Planned | WorkStatus::Running => Exit::Waiting,
        WorkStatus::Paused => Exit::Paused,
        WorkStatus::Stopped => Exit::Cancelled,
    }
}

fn money(micros: u64) -> String {
    format!("${:.2}", micros as f64 / 1_000_000.0)
}

fn envelope_text(e: &Envelope) -> String {
    let list = |items: &[String]| if items.is_empty() { "none".to_string() } else { items.join(", ") };
    let contained = e.permissions == ranzip_core::PermissionMode::Contained;
    let commands: Vec<String> = e.commands.iter().map(|c| c.join(" ")).collect();
    // Where commands are not asked about the card says so: "none" reads as "every command asks", which is the opposite.
    // An envelope without exec access runs no command at all, whatever its mode: the stages before a build are one.
    let runs = e.access.iter().any(|a| a.starts_with("exec:"));
    let commands = if !runs {
        "none (no exec access)".to_string()
    } else if contained {
        "any, inside the copy (isolated, no network)".to_string()
    } else {
        list(&commands)
    };
    let mut out = format!(
        "  money {} · {} min · {} rounds · {} agents at once · {} MB\n  permissions: {}\n  agents: {}\n  access: {}\n  commands: {}\n  web hosts: {}\n",
        money(e.max_cost_micros),
        e.max_active_minutes,
        e.max_rounds,
        e.max_agents,
        e.disk_mb,
        e.permissions.as_str(),
        list(&e.agents),
        list(&e.access),
        commands,
        list(&e.hosts)
    );
    if contained {
        out.push_str(&format!("  outbox (waits for you): {}\n", list(&e.outbox)));
    }
    out
}

/// What a person reads before Start: the stage, the hash, the requirements and the screens that show them, the plan and the cost.
fn review_text(review: &ranzip_work::ReviewView) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "stage: {}", review.stage.as_str());
    match (&review.hash, review.current) {
        (Some(hash), true) => {
            let _ = writeln!(out, "hash: {hash}");
        }
        (Some(_), false) => {
            let _ = writeln!(out, "hash: the documents changed since they were reviewed; they are checked again first");
        }
        (None, _) => {
            let _ = writeln!(out, "hash: none yet; the team is still writing");
        }
    }
    let _ = writeln!(
        out,
        "design spent {} of {}",
        money(review.design_cost_micros),
        if review.design_limit_micros > 0 { money(review.design_limit_micros) } else { "its limit".into() }
    );
    for problem in &review.problems {
        let _ = writeln!(out, "problem: {}", one_line(problem));
    }
    if !review.index.is_empty() {
        let _ = writeln!(out, "requirements and their screens:");
        for row in &review.index {
            let screens = if row.screens.is_empty() {
                format!("no screen: {}", one_line(row.reason.as_deref().unwrap_or("")))
            } else {
                row.screens.iter().map(|s| one_line(s)).collect::<Vec<_>>().join(", ")
            };
            let _ = writeln!(out, "  {} -> {}", one_line(&row.requirement), screens);
        }
    }
    if !review.screens.is_empty() {
        let _ = writeln!(out, "screens: {}", review.screens.iter().map(|s| one_line(s)).collect::<Vec<_>>().join(", "));
    }
    if let Some(requirements) = &review.requirements {
        let _ = writeln!(out, "--- docs/requirements.md");
        out.push_str(&visible(requirements));
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    if let Some(plan) = &review.plan {
        let _ = writeln!(out, "--- docs/plan.md");
        out.push_str(&visible(plan));
        if !out.ends_with('\n') {
            out.push('\n');
        }
    }
    plan::review_plan(&mut out, review);
    for revision in &review.revisions {
        let _ = writeln!(out, "asked by {}: {}", one_line(&revision.by), one_line(&revision.request));
    }
    out
}

/// A piece of work, to read. What models and people wrote is shown on one line each, without control characters.
fn text(work: &Work) -> String {
    use std::fmt::Write;
    let (cost, active_ms, rounds) = work.spent();
    let left = work.remaining();
    let mut out = String::new();
    let _ = writeln!(out, "{}  {}", work.id, one_line(&work.title));
    let _ = writeln!(
        out,
        "  {} · {} · {} of {} rounds",
        work.status.as_str(),
        kind(work),
        rounds,
        work.envelope.max_rounds
    );
    if work.stage.is_design() {
        let _ = writeln!(
            out,
            "  stage: {} (no code until you start the build: `ranzip work review {}`)",
            work.stage.as_str(),
            work.id
        );
    }
    if let Some(note) = &work.note {
        let _ = writeln!(out, "  {}", one_line(note));
    }
    let _ = writeln!(out, "  goal: {}", shorten(&one_line(&work.goal), 400));
    let _ = writeln!(
        out,
        "  spent {} of {} · {} of {} min · left: {} and {} rounds",
        money(cost),
        money(work.envelope.max_cost_micros),
        active_ms / 60_000,
        work.envelope.max_active_minutes,
        money(left.cost_micros),
        left.rounds
    );
    let _ = write!(out, "{}", envelope_text(&work.envelope));
    if let Some(space) = &work.workspace {
        let _ = writeln!(out, "  branch {} (from {})", one_line(&space.branch), shorten(&one_line(&space.base), 12));
    }
    if let Some(structure) = &work.structure {
        let _ = writeln!(
            out,
            "  organisation ({}):",
            if structure.derived { "from your organisation" } else { "arranged" }
        );
        for m in &structure.members {
            let class = structure.class_of(m.agent.as_str()).map(|c| c.to_string()).unwrap_or_default();
            let boss = m.reports_to.as_ref().map(|b| format!(", reports to {b}")).unwrap_or_default();
            let what = if m.responsibility.is_empty() {
                String::new()
            } else {
                format!(": {}", shorten(&one_line(&m.responsibility), 120))
            };
            let _ = writeln!(out, "    {} ({}, {class} models{boss}){what}", m.agent, m.rank);
        }
    }
    for r in &work.rounds {
        let how = r.summary.as_deref().or(r.failure.as_deref()).unwrap_or("");
        let _ = writeln!(out, "  round {} {:?}: {}", r.number, r.state, shorten(&one_line(how), 160));
    }
    for a in &work.activities {
        let _ = writeln!(out, "  [{:?}] {}", a.status, shorten(&one_line(&a.title), 120));
    }
    for p in &work.problems {
        let who = p.owner.as_deref().map(|o| format!(" · {o}")).unwrap_or_default();
        let proof = p.retest.as_ref().map(|e| format!(" · retest exit {}", e.exit_code)).unwrap_or_default();
        let _ = writeln!(
            out,
            "  problem #{} [{} · {}{who}{proof}] (round {}): {}",
            p.id,
            p.severity.as_str(),
            p.status.as_str(),
            p.round,
            shorten(&one_line(&p.text), 160)
        );
    }
    for d in work.open_decisions() {
        let _ = writeln!(out, "  QUESTION {}: {}", d.id, shorten(&one_line(&d.question), 200));
    }
    if let Some(d) = &work.deliverable {
        let _ = writeln!(out, "  handed over: {}", shorten(&one_line(&d.summary), 300));
        for e in &d.evidence {
            let _ = writeln!(out, "    proof: {} exited {}", one_line(&e.command.join(" ")), e.exit_code);
        }
    }
    out
}

fn kind(work: &Work) -> String {
    serde_json::to_value(work.kind).ok().and_then(|v| v.as_str().map(str::to_string)).unwrap_or_default()
}

/// `ranzip work report`: the report of a piece of work, from its record and the ledger.
async fn report_of(home: &Path, tenant: &TenantId, args: crate::cli::WorkReportArgs) -> Result<Exit, CliError> {
    use ranzip_core::UsageBy;
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let work = app.work.get(args.id).await?;
    let events = app.work.events(args.id, 0, 10_000).await?;
    let reports = ranzip_workforce::runtime::reports(home, tenant.clone())?;
    let id = work.id.to_string();
    // The ledger is asked from before the work was approved, so nothing it spent is left out.
    let since = ranzip_core::Timestamp(work.approved_at.millis().saturating_sub(60_000));
    let by_agent = reports.usage_of_work(&id, UsageBy::Agent, since).await?;
    let by_model = reports.usage_of_work(&id, UsageBy::Model, since).await?;
    let by_provider = reports.usage_of_work(&id, UsageBy::Provider, since).await?;
    let mut assignments = Vec::new();
    for round in &work.rounds {
        if let Some(root) = round.execution {
            assignments.extend(reports.assignments_of(root).await?);
        }
    }
    let text = ranzip_work::report::render(&ranzip_work::report::ReportData {
        work: &work,
        by_agent,
        by_model,
        by_provider,
        assignments,
        events,
    });
    match args.out {
        Some(path) => {
            std::fs::write(&path, &text)
                .map_err(|e| CliError(format!("The report could not be written to {}: {e}", path.display())))?;
            println!("Report written to {}.", path.display());
        }
        None => print!("{text}"),
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work calls`: what the models were asked and answered, from the events of the runs of every round.
async fn calls_of(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: crate::cli::WorkCallsArgs,
) -> Result<Exit, CliError> {
    use ranzip_work::calls::{CallKind, describe, lines_of};
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let work = app.work.get(args.id).await?;
    let mut lines = Vec::new();
    for round in &work.rounds {
        let Some(root) = round.execution else { continue };
        for run in app.engine.tree(tenant, root).await? {
            let events = app.engine.events(tenant, run.id, 0).await?;
            lines.extend(lines_of(&run, &events));
        }
    }
    lines.sort_by_key(|l| l.at);
    if args.failed {
        lines.retain(|l| l.kind != CallKind::Answer);
    }
    if printer.json {
        println!("{}", serde_json::to_string(&lines).map_err(|e| CliError(e.to_string()))?);
    } else {
        for line in &lines {
            println!("{}", describe(line));
        }
        if lines.is_empty() {
            println!("No calls.");
        }
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work problem`: a finding from outside the work becomes an open problem the next round has to fix and prove.
async fn problem_of(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: crate::cli::WorkProblemArgs,
) -> Result<Exit, CliError> {
    if let Some(problem) = args.set_aside {
        require_person("Leaving a reported problem as it is needs you at a terminal.")?;
        let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
        eprintln!("Leave problem {problem} as it is, because: {}", one_line(&args.text));
        if !yes_or_no("Leave it? The work can then be handed over with it.".into()).await {
            eprintln!("Nothing was changed.");
            app.shutdown().await;
            return Ok(Exit::Waiting);
        }
        app.work.set_problem_aside(args.id, problem, &args.text, &decider()).await?;
        if printer.json {
            println!("{}", serde_json::json!({"set_aside": problem}));
        } else {
            println!("Problem {problem} is left as it is.");
        }
        app.shutdown().await;
        return Ok(Exit::Done);
    }
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let number = app
        .work
        .report_problem(
            args.id,
            ranzip_core::NewProblem { text: args.text, severity: args.severity, owner: args.owner, cause: args.cause },
        )
        .await?;
    if printer.json {
        println!("{}", serde_json::json!({"problem": number}));
    } else {
        println!("Problem {number} is open. Go on with: ranzip work continue {} --wait", args.id);
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work proofs`: how the criteria and approved screens stand, optionally after running every proof or accepting a criterion.
async fn proofs_of(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: crate::cli::WorkProofsArgs,
) -> Result<Exit, CliError> {
    if !args.accept.is_empty() {
        require_person("Accepting a criterion is your decision, so it needs you at a terminal.")?;
    }
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    for named in &args.accept {
        let held = app.work.get(args.id).await?.held_back.into_iter().find(|f| &f.path == named);
        let asked = match &held {
            Some(file) => {
                eprintln!(
                    "{} is held back: {}. This accepts it by your name, as it is now, and it is handed over with the work.",
                    one_line(&file.path),
                    file.why.said()
                );
                format!("Hand over {}?", one_line(&file.path))
            }
            None => {
                eprintln!(
                    "This accepts {named} by your name: no proof will be asked of it before the work is handed over."
                );
                format!("Accept {named}?")
            }
        };
        if !yes_or_no(asked).await {
            eprintln!("Nothing was accepted.");
            app.shutdown().await;
            return Ok(Exit::Waiting);
        }
        match held {
            Some(_) => app.work.accept_held_file(args.id, named, &decider()).await?,
            None => app.work.accept_criterion(args.id, named, &decider()).await?,
        }
    }
    let view = if args.run { app.work.run_proofs(args.id).await? } else { app.work.proofs_view(args.id).await? };
    let held = app.work.get(args.id).await?.held_back;
    if printer.json {
        println!("{}", serde_json::to_string(&view).map_err(|e| CliError(e.to_string()))?);
    } else if !view.required {
        println!("This work was not built from approved requirements, so no proof is asked of it.");
    } else {
        for c in &view.criteria {
            let by = c.accepted_by.as_deref().map(|b| format!(" (by {})", one_line(b))).unwrap_or_default();
            println!("{:<8} {}{}", c.criterion, c.status, by);
            if let Some(d) = c.detail.as_deref().filter(|_| c.status == "failed") {
                println!("         {}", one_line(d));
            }
        }
        for s in &view.screens {
            println!("{:<8} {} {}", "screen", one_line(&s.screen), s.status);
            if let Some(d) = s.detail.as_deref().filter(|_| s.status == "failed") {
                println!("         {}", one_line(d));
            }
        }
        if !view.browser {
            println!("(no browser can be run here, so the approved screens are not compared)");
        }
    }
    if !printer.json {
        for file in &held {
            let state = match &file.accepted_by {
                Some(by) => format!("accepted by {}", one_line(by)),
                None => "held back".to_string(),
            };
            println!("{:<8} {} {state}: {}", "file", one_line(&file.path), file.why.said());
        }
    }
    app.shutdown().await;
    let kept_out = held.iter().any(|f| f.accepted_by.is_none());
    Ok(if view.all_hold() && !kept_out { Exit::Done } else { Exit::Waiting })
}
