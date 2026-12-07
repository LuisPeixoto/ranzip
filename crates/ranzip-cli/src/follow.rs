//! Following an execution on the terminal: printing its events, answering approvals, and pausing on Ctrl-C.

use std::io::{IsTerminal, Write};

use std::collections::HashMap;

use futures_util::StreamExt;
use futures_util::stream::{BoxStream, SelectAll};
use ranzip_core::{
    ApprovalDecision, ApprovalId, EventKind, ExecutionEngine, ExecutionEvent, ExecutionId, ExecutionState, TenantId,
};
use ranzip_runtime::Engine;
use serde_json::Value;

use crate::app::{App, CliError};
use crate::cli::ApproveMode;
use crate::render::{event_line, for_stream, shorten, visible};

/// What the process exits with.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Exit {
    /// Completed.
    Done = 0,
    /// Failed.
    Failed = 1,
    /// Waiting for a person's approval.
    Waiting = 3,
    /// Cancelled.
    Cancelled = 4,
    /// Paused.
    Paused = 5,
}

impl Exit {
    /// Of two ways things ended, the one a script should hear about.
    pub fn worse(self, other: Exit) -> Exit {
        let rank = |exit: Exit| match exit {
            Exit::Done => 0,
            Exit::Paused => 1,
            Exit::Waiting => 2,
            Exit::Cancelled => 3,
            Exit::Failed => 4,
        };
        if rank(other) > rank(self) { other } else { self }
    }
}

/// Where output goes. Progress goes to stderr and the result to stdout, so `ranzip run … | next-command` gets the answer.
#[derive(Clone, Copy, Debug)]
pub struct Printer {
    /// Print JSON lines to stdout instead of text.
    pub json: bool,
}

impl Printer {
    fn event(&self, event: &ExecutionEvent) {
        if self.json {
            if let Ok(text) = serde_json::to_string(event) {
                println!("{text}");
            }
        } else {
            eprintln!("{}", event_line(event));
        }
    }
}

/// The mode to use when none was given: ask on a terminal, otherwise leave the execution waiting.
pub fn default_mode() -> ApproveMode {
    if std::io::stdin().is_terminal() { ApproveMode::Ask } else { ApproveMode::Never }
}

/// The user name recorded with a decision.
pub fn decider() -> String {
    let user = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "unknown".into());
    format!("cli:{user}")
}

pub async fn ask(question: String) -> bool {
    says_yes(&read_answer(format!("{question} [y/N]")).await)
}

fn says_yes(answer: &str) -> bool {
    matches!(answer, "y" | "yes" | "s" | "sim")
}

fn says_always(answer: &str) -> bool {
    matches!(answer, "a" | "always")
}

/// One line from the person, trimmed and in lower case; nothing at all when there is nobody there.
async fn read_answer(prompt: String) -> String {
    tokio::task::spawn_blocking(move || {
        eprint!("{prompt} ");
        let _ = std::io::stderr().flush();
        let mut line = String::new();
        match std::io::stdin().read_line(&mut line) {
            Ok(0) | Err(_) => {
                eprintln!("(no answer: treating it as no)");
                String::new()
            }
            Ok(_) => line.trim().to_lowercase(),
        }
    })
    .await
    .unwrap_or_default()
}

/// Give an answer to the run, and say what became of a request not to be asked again.
pub async fn answer(
    app: &App,
    tenant: &TenantId,
    id: ExecutionId,
    approval: ApprovalId,
    decision: ApprovalDecision,
) -> Result<(), CliError> {
    if !decision.remember {
        app.engine.decide(tenant, id, approval, decision).await?;
        return Ok(());
    }
    let answered = app.hub.answer_approval(&app.engine, id, approval, decision).await?;
    if let Some(saved) = answered.saved {
        eprintln!("It will not ask again: {} is now at v{}.", saved.agent.slug.as_str(), saved.version.version);
    }
    if let Some(error) = answered.not_saved {
        eprintln!("This run will not ask again, but the agent could not be saved: {}", error.message());
    }
    Ok(())
}

fn describe_approval(payload: &Value) -> String {
    visible(&format!(
        "\n  Approval needed to run {}\n  with {}\n  why: {}\n",
        payload["tool"].as_str().unwrap_or("?"),
        shorten(&payload["arguments"].to_string(), 300),
        payload["reason"].as_str().unwrap_or("")
    ))
}

/// Tell a person how to answer later.
pub fn hint_for_pending(id: ExecutionId, payload: &Value) {
    let approval = payload["approval_id"].as_str().unwrap_or("");
    eprintln!(
        "{}\n  It is waiting. Answer with:\n    ranzip approve {id} {approval}\n    ranzip deny {id} {approval}",
        describe_approval(payload).trim_end()
    );
    if payload["rememberable"].as_bool().unwrap_or(false) {
        eprintln!("    ranzip approve {id} {approval} --remember    (and stop asking this agent about this tool)");
    }
}

/// A short name for a sub-run in the output: the agent it belongs to, or its id.
fn label_of(payload: &Value) -> String {
    payload["agent"].as_str().map(str::to_string).unwrap_or_else(|| "sub-run".into())
}

/// Follow `stream` until the execution finishes, pauses or has to wait for a person. Returns how it ended.
///
/// When the execution delegates, the sub-runs are followed too: their events are shown, indented under the agent's name, and an
/// approval asked anywhere in the tree is answered here (or left waiting) just like one of the root's own.
pub async fn follow(
    app: &App,
    tenant: &TenantId,
    id: ExecutionId,
    stream: BoxStream<'static, ExecutionEvent>,
    mode: ApproveMode,
    printer: Printer,
) -> Result<Exit, CliError> {
    let engine = &app.engine;
    let mut pause_requested = false;
    let mut streams: SelectAll<BoxStream<'static, ExecutionEvent>> = SelectAll::new();
    streams.push(stream);
    let mut labels: HashMap<ExecutionId, String> = HashMap::new();
    // Watching says that somebody can answer a server's requests (ADR-0051); without it they are refused at once.
    let mut asks = (mode == ApproveMode::Ask).then(|| engine.asks().watch());
    loop {
        tokio::select! {
            Some(_) = async { Some(asks.as_mut()?.recv().await) } => {
                crate::asks::answer_waiting(engine, tenant, |ask| ask.execution_id == id || labels.contains_key(&ask.execution_id)).await;
            }
            next = streams.next() => {
                let Some(event) = next else { break };
                let at = event.execution_id;
                match labels.get(&at) {
                    Some(label) if !printer.json => eprintln!("  ↳ {label}  {}", event_line(&event)),
                    _ => printer.event(&event),
                }
                match event.kind {
                    EventKind::Paused if at == id => return finish(engine, tenant, id, printer).await,
                    EventKind::ChildStarted => {
                        // Follow the sub-run too, from its beginning.
                        let child: Option<ExecutionId> = event.payload["child"].as_str().and_then(|t| t.parse().ok());
                        if let Some(child) = child {
                            labels.insert(child, label_of(&event.payload));
                            if let Ok(sub) = engine.subscribe(tenant, child, 0).await {
                                streams.push(sub);
                            }
                        }
                    }
                    EventKind::WaitingApproval => {
                        let payload = &event.payload;
                        let approval: Option<ApprovalId> = payload["approval_id"].as_str().and_then(|t| t.parse().ok());
                        let Some(approval) = approval else { continue };
                        // A call that changes what Ranzip remembers is never answered by an automatic mode.
                        let person_only = payload["person_only"].as_bool().unwrap_or(false);
                        let mut remember = false;
                        let approve = match mode {
                            ApproveMode::Yes if person_only => {
                                eprintln!("This call must be approved by a person, so --approve yes leaves it waiting.");
                                hint_for_pending(at, payload);
                                return finish(engine, tenant, id, printer).await;
                            }
                            ApproveMode::Never => {
                                hint_for_pending(at, payload);
                                return finish(engine, tenant, id, printer).await;
                            }
                            ApproveMode::Yes => true,
                            ApproveMode::No => false,
                            ApproveMode::Ask => {
                                if let Some(label) = labels.get(&at) {
                                    eprintln!("\n  Asked by {label}");
                                }
                                eprintln!("{}", describe_approval(payload));
                                if payload["rememberable"].as_bool().unwrap_or(false) {
                                    let prompt = "  Allow this? [y/N/a = yes, and stop asking this agent about this tool]";
                                    let said = read_answer(prompt.to_string()).await;
                                    remember = says_always(&said);
                                    remember || says_yes(&said)
                                } else {
                                    ask("  Allow this?".to_string()).await
                                }
                            }
                        };
                        let decision = ApprovalDecision {
                            approve,
                            decided_by: if mode == ApproveMode::Ask { decider() } else { "cli:auto".into() },
                            note: None,
                            call_hash: payload["call_hash"].as_str().map(str::to_string),
                            automatic: mode != ApproveMode::Ask,
                            remember,
                        };
                        answer(app, tenant, at, approval, decision).await?;
                    }
                    _ => {}
                }
            }
            _ = tokio::signal::ctrl_c() => {
                if pause_requested {
                    eprintln!("\nStopping now. Continue later with: ranzip recover");
                    std::process::exit(130);
                }
                pause_requested = true;
                eprintln!("\nPausing at the next step (press Ctrl-C again to stop at once)…");
                let _ = engine.pause(tenant, id).await;
            }
        }
    }
    finish(engine, tenant, id, printer).await
}

/// Print how the execution ended and choose the exit code.
pub async fn finish(engine: &Engine, tenant: &TenantId, id: ExecutionId, printer: Printer) -> Result<Exit, CliError> {
    let execution = engine.get(tenant, id).await?;
    if printer.json {
        println!("{}", serde_json::json!({ "type": "result", "execution": execution }));
    }
    Ok(match execution.state {
        ExecutionState::Completed => {
            if !printer.json {
                if let Some(result) = &execution.result {
                    println!("{}", for_stream(&result.text, &std::io::stdout()));
                }
                eprintln!("\n{}", crate::render::footer(&execution));
            }
            Exit::Done
        }
        ExecutionState::Failed => {
            let why = execution.failure.map(|f| f.message).unwrap_or_default();
            eprintln!("\nFailed: {}", for_stream(&why, &std::io::stderr()));
            Exit::Failed
        }
        ExecutionState::Cancelled => {
            let why = execution.cancel_reason.map(|r| format!(": {r}")).unwrap_or_default();
            eprintln!("\nCancelled{}.", for_stream(&why, &std::io::stderr()));
            Exit::Cancelled
        }
        ExecutionState::Paused => {
            eprintln!("\nPaused. Continue with: ranzip resume {id}");
            Exit::Paused
        }
        ExecutionState::WaitingForApproval => Exit::Waiting,
        ExecutionState::WaitingForChildren => {
            // Only reachable while something below waits for a person (or the program was stopped): say which.
            let waiting = engine.pending_in_tree(tenant, id).await.unwrap_or_default();
            if waiting.is_empty() {
                eprintln!("\nStopped while waiting for sub-runs. Continue with: ranzip recover");
                Exit::Failed
            } else {
                for item in &waiting {
                    eprintln!(
                        "\n  {} asks to run {}. Answer with:\n    ranzip approve {id} {}\n    ranzip deny {id} {}",
                        item.agent.as_deref().unwrap_or("A sub-run"),
                        item.approval.tool,
                        item.approval.id,
                        item.approval.id
                    );
                }
                Exit::Waiting
            }
        }
        other => {
            eprintln!("\nStopped while {other}. Continue with: ranzip recover");
            Exit::Failed
        }
    })
}
