//! `ranzip conversation`: the conversations of agents, listed, named and deleted (ADR-0086).

use std::path::Path;

use ranzip_core::{AgentId, AgentStore, TenantId, conversation_title};
use ranzip_store::{EraseOptions, SqliteRetention, database_path};

use crate::agents::open_hub;
use crate::app::CliError;
use crate::cli::{ConversationCommand, ConversationDeleteArgs};
use crate::follow::{Exit, Printer};
use crate::render::shorten;

pub async fn conversation(
    home: &Path,
    tenant: TenantId,
    printer: Printer,
    command: ConversationCommand,
) -> Result<Exit, CliError> {
    match command {
        ConversationCommand::List(args) => {
            let hub = open_hub(home, &tenant)?;
            let (agent, _) = hub.agent(&args.agent).await?;
            let found = hub.agents.conversations(&tenant, agent.id, args.limit as usize).await?;
            if printer.json {
                println!("{}", serde_json::to_string(&found)?);
            } else if found.is_empty() {
                eprintln!("No conversations with {} yet.", agent.slug);
            } else {
                for c in &found {
                    let going = if c.going { "  (going)" } else { "" };
                    println!(
                        "{}  {:>3} run{}  {}{going}",
                        c.conversation,
                        c.runs,
                        if c.runs == 1 { " " } else { "s" },
                        shorten(&c.title, 60)
                    );
                }
            }
            Ok(Exit::Done)
        }
        ConversationCommand::Rename(args) => {
            let title = match &args.name {
                Some(name) => conversation_title(name)?,
                None => None,
            };
            let hub = open_hub(home, &tenant)?;
            hub.agents.rename_conversation(&tenant, &args.id, title.as_deref()).await?;
            if !printer.json {
                match title {
                    Some(title) => eprintln!("Conversation {} is now “{title}”.", args.id),
                    None => eprintln!("Conversation {} shows its first message again.", args.id),
                }
            }
            Ok(Exit::Done)
        }
        ConversationCommand::Delete(args) => delete(home, tenant, printer, args).await,
    }
}

async fn delete(
    home: &Path,
    tenant: TenantId,
    printer: Printer,
    args: ConversationDeleteArgs,
) -> Result<Exit, CliError> {
    let agent: Option<AgentId> = match &args.agent {
        Some(slug) => Some(open_hub(home, &tenant)?.agent(slug).await?.0.id),
        None => None,
    };
    let retention = SqliteRetention::open(&database_path(home))?;
    let mut ids = Vec::new();
    if args.all {
        ids = retention.conversation_roots(&tenant, None, agent).await?;
    }
    for conversation in &args.ids {
        let found = retention.conversation_roots(&tenant, Some(conversation), agent).await?;
        if found.is_empty() {
            return Err(CliError(format!("There is no conversation {conversation} to delete.")));
        }
        ids.extend(found);
    }
    let options = EraseOptions { forget_learned: args.forget_learned };
    crate::commands::delete_runs(home, tenant, printer, ids, args.stop, options).await
}
