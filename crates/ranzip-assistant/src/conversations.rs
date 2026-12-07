//! Naming and deleting the conversations of the assistant (ADR-0086, ADR-0090). A conversation is only the runs that share its name,
//! so these look at the runs: only a conversation whose every top run is the assistant's is touched, and one with a plan being
//! applied is not deleted from under it.

use ranzip_core::AgentStore;
use ranzip_core::agent::conversation_title;
use ranzip_core::plan::{PlanFilter, PlanStatus};
use ranzip_core::{ConversationId, Error, ExecutionId, ListFilter, Result};
use ranzip_store::SqliteRetention;

use crate::assistant::{CONVERSATION, ConversationSummary, LABEL, is_its_run};
use crate::tools::Platform;

/// The most conversations the list shows.
pub const MOST: usize = 500;

/// The conversations of the assistant, newest first, read from the store's own grouping.
pub async fn list(platform: &Platform, retention: &SqliteRetention) -> Result<Vec<ConversationSummary>> {
    let found = retention.labelled_conversations(&platform.tenant, CONVERSATION, LABEL, MOST).await?;
    Ok(found
        .into_iter()
        .map(|c| ConversationSummary {
            conversation: c.conversation,
            title: c.title,
            going: c.going,
            runs: c.runs,
            last_at: c.last_at,
        })
        .collect())
}

/// The id as a conversation of the assistant, or why it is not one.
fn assistant_conversation(text: &str) -> Result<ConversationId> {
    let id = ConversationId::new(text).map_err(|e| Error::InvalidInput(e.to_string()))?;
    if !id.as_str().starts_with(CONVERSATION) {
        return Err(Error::InvalidInput("That is not a conversation with the assistant.".into()));
    }
    Ok(id)
}

/// The top runs of a conversation, once every one of them is the assistant's: a conversation of an agent that was given a name
/// like these is not the assistant's to rename or delete.
async fn own_runs(platform: &Platform, conversation: &ConversationId) -> Result<Vec<ranzip_core::Execution>> {
    let filter = ListFilter {
        conversation: Some(conversation.clone()),
        roots_only: true,
        limit: usize::from(u16::MAX),
        ..ListFilter::default()
    };
    let runs = platform.executions.list(&platform.tenant, &filter).await?;
    if runs.is_empty() {
        return Err(Error::InvalidInput(format!("There is no conversation {conversation}.")));
    }
    if !runs.iter().all(is_its_run) {
        return Err(Error::InvalidInput("That is not a conversation with the assistant.".into()));
    }
    Ok(runs)
}

/// Give a conversation a name, or with an empty one go back to its first question.
pub async fn rename(platform: &Platform, conversation: &str, title: &str) -> Result<()> {
    let id = assistant_conversation(conversation)?;
    let title = conversation_title(title)?;
    own_runs(platform, &id).await?;
    platform.hub.agents.rename_conversation(&platform.tenant, &id, title.as_deref()).await
}

/// The runs that deleting a conversation deletes, or why it cannot be done now: a plan of it is being applied, and its
/// steps would go on in a conversation that no longer shows them.
pub async fn deletable(platform: &Platform, conversation: &str) -> Result<Vec<ExecutionId>> {
    let id = assistant_conversation(conversation)?;
    let runs = own_runs(platform, &id).await?;
    let filter = PlanFilter { conversation: Some(id), open: false, limit: usize::MAX };
    let plans = platform.plans.plans(&platform.tenant, &filter).await?;
    if plans.iter().any(|p| matches!(p.status, PlanStatus::Applying | PlanStatus::Approved)) {
        return Err(Error::InvalidInput(
            "A plan of this conversation is being applied. Wait until it is done, or stop it, and delete the conversation then."
                .into(),
        ));
    }
    let mut ids: Vec<(ranzip_core::Timestamp, ExecutionId)> = runs.iter().map(|r| (r.created_at, r.id)).collect();
    ids.sort();
    Ok(ids.into_iter().map(|(_, id)| id).collect())
}
