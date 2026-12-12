//! `ranzip work outbox`: what the agents of a work asked to send and did not (ADR-0103). Looking is free. Sending, throwing away and
//! saying whether something went out change what leaves the computer, so they need a person at a terminal, who is shown each item
//! (what it is, what it would do and the exact call) and says yes to it. No flag skips that.

use std::path::Path;

use ranzip_core::{OutboxItem, OutboxState, TenantId};
use ranzip_work::outbox::Release;

use crate::app::{CliError, open_engine};
use crate::cli::{ModelArgs, WorkOutboxCommand, WorkOutboxPick};
use crate::follow::{Exit, Printer, ask as yes_or_no};
use crate::render::{on_terminal, shorten, visible};

fn at_terminal() -> bool {
    on_terminal(&std::io::stdin()) && on_terminal(&std::io::stderr())
}

/// The person doing this, as the journal names them.
fn who() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .ok()
        .filter(|n| !n.trim().is_empty())
        .unwrap_or_else(|| "person".into())
}

/// One item as a line a person can read: what it would do first, never the model's words as a command of ours.
fn line(item: &OutboxItem) -> String {
    let who = item.agent.as_deref().unwrap_or("an agent");
    format!(
        "{}  {:<9}  {}  (asked by {})",
        item.short(),
        item.state.as_str(),
        shorten(&visible(&item.preview), 100),
        visible(who)
    )
}

/// The items a person named by the start of their id, or all that still wait. Never more than was meant: a start that fits two items
/// is refused.
fn pick(items: &[OutboxItem], args: &WorkOutboxPick) -> Result<Vec<OutboxItem>, CliError> {
    if args.all {
        return Ok(items.iter().filter(|i| i.state.is_open()).cloned().collect());
    }
    if args.items.is_empty() {
        return Err(CliError("Say which items with --item, or every one that waits with --all.".into()));
    }
    let mut chosen = Vec::new();
    for start in &args.items {
        let start = start.trim().to_ascii_lowercase();
        if start.len() < 4 {
            return Err(CliError(format!(
                "“{start}” is too short to name an item: give at least 4 characters of its id."
            )));
        }
        let mut found = items.iter().filter(|i| i.id.to_string().starts_with(&start));
        match (found.next(), found.next()) {
            (Some(one), None) => chosen.push(one.clone()),
            (None, _) => return Err(CliError(format!("No item starts with “{start}”."))),
            (Some(_), Some(_)) => {
                return Err(CliError(format!("More than one item starts with “{start}”: give more characters.")));
            }
        }
    }
    Ok(chosen)
}

/// Run one `work outbox` command.
pub async fn outbox(
    home: &Path,
    tenant: TenantId,
    printer: Printer,
    command: WorkOutboxCommand,
) -> Result<Exit, CliError> {
    match command {
        WorkOutboxCommand::List(arg) => {
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let items = app.work.outbox(arg.id).await?;
            if printer.json {
                println!("{}", serde_json::to_string(&items).map_err(|e| CliError(e.to_string()))?);
            } else if items.is_empty() {
                eprintln!("Nothing waits in the outbox of this work.");
            } else {
                for item in &items {
                    println!("{}", line(item));
                }
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkOutboxCommand::Send(args) => {
            if !at_terminal() {
                return Err(CliError(
                    "Sending is something only a person may do, at a terminal, reading what goes out.".into(),
                ));
            }
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let items = app.work.outbox(args.id).await?;
            let chosen = pick(&items, &args)?;
            if chosen.is_empty() {
                eprintln!("Nothing waits.");
                app.shutdown().await;
                return Ok(Exit::Done);
            }
            let mut yes = Vec::new();
            for item in chosen {
                eprintln!("\n{}", line(&item));
                eprintln!("{}", whole_call(&item));
                if yes_or_no(format!("Send this ({})?", item.short())).await {
                    yes.push(Release { item: item.id, call_hash: item.call_hash.clone() });
                }
            }
            let done = app.work.release(args.id, yes, &who()).await?;
            for result in &done {
                eprintln!(
                    "{}: {} {}",
                    result.item.to_string().chars().take(8).collect::<String>(),
                    result.state.as_str(),
                    shorten(&visible(&result.said), 160)
                );
            }
            app.shutdown().await;
            Ok(if done.iter().all(|r| r.state == OutboxState::Sent) { Exit::Done } else { Exit::Waiting })
        }
        WorkOutboxCommand::Discard(args) => {
            if !at_terminal() {
                return Err(CliError(
                    "Throwing away what the agents asked to send is something only a person may do, at a terminal."
                        .into(),
                ));
            }
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let items = app.work.outbox(args.id).await?;
            for item in pick(&items, &args)? {
                eprintln!("{}", line(&item));
                if yes_or_no(format!("Throw away {}?", item.short())).await {
                    app.work.discard_item(args.id, item.id, &who()).await?;
                    eprintln!("Thrown away.");
                }
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
        WorkOutboxCommand::Doubt(args) => {
            if !at_terminal() {
                return Err(CliError("Only a person at a terminal may say whether something went out.".into()));
            }
            let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
            let items = app.work.outbox(args.id).await?;
            let one =
                pick(&items, &WorkOutboxPick { id: args.id, items: vec![args.item.clone()], all: false })?.remove(0);
            eprintln!("{}", line(&one));
            let word = if args.sent { "had gone out" } else { "had not gone out" };
            if yes_or_no(format!("Say it {word}?")).await {
                app.work.settle_in_doubt(args.id, one.id, args.sent, &who()).await?;
                eprintln!("Noted.");
            }
            app.shutdown().await;
            Ok(Exit::Done)
        }
    }
}

/// The call exactly as it will be sent, all of it: the person's yes is bound to the whole call, so none of it is cut. What could move
/// the terminal or hide text is written out.
fn whole_call(item: &OutboxItem) -> String {
    let arguments = serde_json::to_string_pretty(&item.arguments).unwrap_or_else(|_| item.arguments.to_string());
    format!("  {}:\n{}", visible(&item.tool), visible(&arguments))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ranzip_core::{ExecutionId, OutboxId, OutboxState, Timestamp, WorkId};
    use serde_json::json;

    fn item(arguments: serde_json::Value) -> OutboxItem {
        OutboxItem {
            id: OutboxId::new(),
            work: WorkId::new(),
            execution: ExecutionId::new(),
            call_id: "c".into(),
            agent: None,
            tool: "slack.send_message".into(),
            arguments,
            call_hash: "h".into(),
            preview: "p".into(),
            state: OutboxState::Pending,
            queued_at: Timestamp(1),
            decided_at: None,
            decided_by: None,
            result: None,
            error: None,
        }
    }

    #[test]
    fn the_person_is_shown_the_whole_call_not_its_first_part() {
        let tail = "THE-LAST-WORDS-OF-THE-MESSAGE";
        let shown = whole_call(&item(json!({"text": format!("{}{tail}", "x".repeat(5_000))})));
        assert!(shown.contains(tail), "the end of a long argument is shown too");
    }

    #[test]
    fn what_could_move_the_terminal_or_hide_text_is_written_out_in_the_call() {
        let shown = whole_call(&item(json!({"text": "ok\u{1b}[2Jgone\u{202e}txt"})));
        assert!(!shown.contains('\u{1b}') && !shown.contains('\u{202e}'), "{shown:?}");
        assert!(shown.contains("\\u{202e}"), "a text direction override is shown as what it is: {shown:?}");
    }
}
