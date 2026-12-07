//! The commands behind the memory screens. Like every command, they return plain text errors and decide nothing the
//! engine or the store does not decide.

use ranzip_core::{
    AgentId, AgentStore, Clock, ConversationId, ExecutionId, MemoryFilter, MemoryId, MemoryItem, MemoryKind,
    MemoryOrigin, MemoryPatch, MemoryStatus, MemoryStore, NewMemory, Remembered, Scope, SystemClock, Timestamp,
    memory_key, redact_text,
};
use ranzip_memory::graph::{Graph, gather};
use ranzip_memory::tools::end_of_day;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use tauri::State;

use crate::state::AppState;
use crate::ui_error::{UiError, ui};

const STALE_DAYS: i64 = 180;

fn now() -> Timestamp {
    SystemClock.now()
}

/// `global`, `project:<folder>` or `conversation:<id>`.
fn parse_scope(text: &str) -> Result<Scope, UiError> {
    match text.split_once(':') {
        None if text == "global" => Ok(Scope::Global),
        Some(("project", path)) if !path.is_empty() => Ok(Scope::Project(path.to_string())),
        Some(("conversation", id)) => ConversationId::new(id).map(Scope::Conversation).map_err(ui),
        Some(("agent", id)) => id.parse().map(Scope::Agent).map_err(ui),
        _ => Err("The scope is global, project:<folder>, conversation:<id> or agent:<id>.".into()),
    }
}

fn scope_text(scope: &Scope) -> String {
    match scope {
        Scope::Global => "global".into(),
        Scope::Project(path) => format!("project:{path}"),
        Scope::Conversation(id) => format!("conversation:{id}"),
        Scope::Agent(id) => format!("agent:{id}"),
    }
}

fn parse_id(text: &str) -> Result<MemoryId, UiError> {
    text.trim().trim_start_matches("m:").parse().map_err(|_| UiError::message(format!("“{text}” is not a memory id.")))
}

fn day(text: &str) -> Result<Timestamp, UiError> {
    let at =
        end_of_day(text).ok_or_else(|| UiError::message(format!("“{text}” is not a date: write it as YYYY-MM-DD.")))?;
    if at.millis() <= now().millis() {
        return Err(UiError::message(format!("{text} is already in the past.")));
    }
    Ok(at)
}

/// One memory as the screen shows it.
#[derive(Serialize)]
pub struct MemoryRow {
    id: String,
    kind: String,
    scope: String,
    scope_label: String,
    subject: Option<String>,
    content: String,
    /// `active`, `waiting`, `replaced` or `expired`.
    status: String,
    replaced_by: Option<String>,
    by: String,
    proposed_in: Option<String>,
    /// For something learned: the words of the person it comes from.
    quote: Option<String>,
    /// The agent learned it on its own.
    learned: bool,
    /// A person approved it after it waited.
    approved: bool,
    /// What it replaced, or will once approved.
    replaces: Vec<String>,
    created_at: i64,
    confirmed_at: i64,
    valid_until: Option<i64>,
    stale_days: Option<i64>,
    use_count: u32,
}

fn row(item: &MemoryItem) -> MemoryRow {
    let at = now();
    let expired = item.valid_until.is_some_and(|u| u.millis() <= at.millis());
    let age = (at.millis() - item.confirmed_at.millis()) / 86_400_000;
    let (by, proposed_in) = match &item.origin {
        MemoryOrigin::User { .. } => ("You".to_string(), None),
        MemoryOrigin::Model { execution_id, approved_by, .. } => {
            (format!("Proposed by a run, approved by {approved_by}"), Some(execution_id.to_string()))
        }
        MemoryOrigin::Learned { execution_id, approved_by, .. } => {
            let by = match approved_by {
                Some(who) => format!("Learned from a run, approved by {who}"),
                None => "Learned from a run".to_string(),
            };
            (by, Some(execution_id.to_string()))
        }
    };
    let (learned, quote, approved, replaces) = match &item.origin {
        MemoryOrigin::Learned { quote, approved_by, replaces, .. } => (
            true,
            quote.clone(),
            approved_by.is_some(),
            replaces.iter().map(|id| format!("m:{id}")).collect::<Vec<_>>(),
        ),
        _ => (false, None, false, Vec::new()),
    };
    MemoryRow {
        id: format!("m:{}", item.id),
        kind: item.kind.as_str().into(),
        scope: scope_text(&item.scope),
        scope_label: item.scope.label(),
        subject: item.subject.clone(),
        content: item.content.clone(),
        status: match (item.status, expired) {
            (MemoryStatus::Superseded, _) => "replaced",
            (MemoryStatus::Waiting, _) => "waiting",
            (_, true) => "expired",
            _ => "active",
        }
        .into(),
        replaced_by: item.superseded_by.map(|id| format!("m:{id}")),
        by,
        proposed_in,
        quote,
        learned,
        approved,
        replaces,
        created_at: item.created_at.millis(),
        confirmed_at: item.confirmed_at.millis(),
        valid_until: item.valid_until.map(|t| t.millis()),
        stale_days: (age >= STALE_DAYS && item.status == MemoryStatus::Active).then_some(age),
        use_count: item.use_count,
    }
}

#[tauri::command]
pub async fn list_memory(state: State<'_, AppState>, include_inactive: bool) -> Result<Vec<MemoryRow>, UiError> {
    let services = state.services()?;
    let items = services
        .memory_store
        .all_memory(&services.tenant, &MemoryFilter { include_inactive, ..MemoryFilter::default() }, now())
        .await
        .map_err(ui)?;
    Ok(items.iter().map(row).collect())
}

#[derive(Deserialize)]
pub struct NewFact {
    content: String,
    kind: String,
    scope: String,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    valid_until: Option<String>,
}

#[tauri::command]
pub async fn add_memory(state: State<'_, AppState>, fact: NewFact) -> Result<String, UiError> {
    let services = state.services()?;
    let content = fact.content.trim().to_string();
    if redact_text(&content) != content {
        return Err(
            "That looks like a credential or a key, so it was not remembered. Memory is not for secrets.".into()
        );
    }
    let new = NewMemory {
        scope: parse_scope(&fact.scope)?,
        kind: MemoryKind::parse(&fact.kind).ok_or("The kind is fact, preference or learning.")?,
        subject: fact.subject.map(|s| s.trim().to_string()).filter(|s| !s.is_empty()),
        content,
        valid_until: fact.valid_until.as_deref().filter(|d| !d.trim().is_empty()).map(day).transpose()?,
        origin: MemoryOrigin::User { name: "desktop".into() },
        replaces: vec![],
    };
    let outcome = services.memory_store.remember(&services.tenant, new, now()).await.map_err(ui)?;
    let _ = services.memory.embed_missing(&services.tenant, &tokio_util::sync::CancellationToken::new()).await;
    Ok(match outcome {
        Remembered::Added(_) => "Remembered.".into(),
        Remembered::Duplicate(_) => "That was already remembered.".into(),
        Remembered::Replaced { .. } => "Remembered, replacing an older memory about the same subject.".into(),
    })
}

#[derive(Deserialize)]
pub struct MemoryChange {
    id: String,
    #[serde(default)]
    content: Option<String>,
    #[serde(default)]
    subject: Option<String>,
    #[serde(default)]
    clear_subject: bool,
    #[serde(default)]
    valid_until: Option<String>,
    #[serde(default)]
    clear_valid_until: bool,
    #[serde(default)]
    scope: Option<String>,
    #[serde(default)]
    confirm: bool,
}

#[tauri::command]
pub async fn update_memory(state: State<'_, AppState>, change: MemoryChange) -> Result<MemoryRow, UiError> {
    let services = state.services()?;
    if change.content.as_ref().is_some_and(|c| redact_text(c) != *c) {
        return Err("That looks like a credential or a key, so it was not saved. Memory is not for secrets.".into());
    }
    let patch = MemoryPatch {
        content: change.content,
        subject: if change.clear_subject { Some(None) } else { change.subject.map(Some) },
        valid_until: if change.clear_valid_until {
            Some(None)
        } else {
            change.valid_until.as_deref().filter(|d| !d.trim().is_empty()).map(day).transpose()?.map(Some)
        },
        scope: change.scope.as_deref().map(parse_scope).transpose()?,
        confirm: change.confirm,
    };
    let item =
        services.memory_store.update_memory(&services.tenant, parse_id(&change.id)?, patch, now()).await.map_err(ui)?;
    let _ = services.memory.embed_missing(&services.tenant, &tokio_util::sync::CancellationToken::new()).await;
    Ok(row(&item))
}

/// The runs that used a memory, for the delete confirmation.
#[tauri::command]
pub async fn memory_usage(state: State<'_, AppState>, id: String) -> Result<Vec<String>, UiError> {
    let services = state.services()?;
    let used =
        services.memory_store.snapshots_using(&services.tenant, &memory_key(parse_id(&id)?)).await.map_err(ui)?;
    Ok(used.iter().map(ExecutionId::to_string).collect())
}

#[tauri::command]
pub async fn forget_memory(state: State<'_, AppState>, id: String) -> Result<bool, UiError> {
    let services = state.services()?;
    let removed = services.memory_store.forget(&services.tenant, parse_id(&id)?).await.map_err(ui)?;
    services.memory.recall().invalidate_all();
    Ok(removed)
}

/// Delete the record of past work a run left; later runs no longer recall it. The run itself stays.
#[tauri::command]
pub async fn forget_work(state: State<'_, AppState>, execution: String) -> Result<bool, UiError> {
    let services = state.services()?;
    let id: ExecutionId = execution.parse().map_err(|e: ranzip_core::IdError| e.to_string())?;
    let removed = services.memory_store.forget_operation(&services.tenant, id).await.map_err(ui)?;
    services.memory.recall().invalidate_all();
    Ok(removed)
}

/// Something learned that waits for a person, with whose it is.
#[derive(Serialize)]
pub struct WaitingMemory {
    #[serde(flatten)]
    row: MemoryRow,
    agent: Option<String>,
    agent_name: Option<String>,
    /// The words of what it would replace.
    replaced: Vec<String>,
}

/// How memories hang together: everything that is remembered, or what one agent remembers for itself.
#[tauri::command]
pub async fn memory_graph(state: State<'_, AppState>, agent: Option<String>) -> Result<Graph, UiError> {
    let services = state.services()?;
    let only = agent.map(|id| id.parse::<AgentId>().map_err(ui)).transpose()?;
    let cards = services.hub.agent_cards(true).await.map_err(|e| UiError::message(e.to_string()))?;
    let agents = services.hub.agents.agents(&services.tenant, true).await.map_err(ui)?;
    let names = agents
        .iter()
        .filter_map(|a| cards.iter().find(|c| c.slug == a.slug.to_string()).map(|c| (a.id, c.name.clone())))
        .collect();
    gather(&*services.memory_store, &*services.runs, &*services.hub.agents, &services.tenant, only, names, now())
        .await
        .map_err(ui)
}

#[tauri::command]
pub async fn waiting_memory(state: State<'_, AppState>) -> Result<Vec<WaitingMemory>, UiError> {
    let services = state.services()?;
    let waiting = services.memory_store.waiting_memory(&services.tenant).await.map_err(ui)?;
    if waiting.is_empty() {
        return Ok(Vec::new());
    }
    let cards = services.hub.agent_cards(true).await.map_err(|e| UiError::message(e.to_string()))?;
    let agents = services.hub.agents.agents(&services.tenant, true).await.map_err(ui)?;
    let mut out = Vec::new();
    for item in waiting {
        let slug = match &item.scope {
            Scope::Agent(id) => agents.iter().find(|a| a.id == *id).map(|a| a.slug.to_string()),
            _ => None,
        };
        let agent_name = cards.iter().find(|c| Some(&c.slug) == slug.as_ref()).map(|c| c.name.clone());
        let mut replaced = Vec::new();
        if let MemoryOrigin::Learned { replaces, .. } = &item.origin {
            for id in replaces {
                if let Some(old) = services.memory_store.memory(&services.tenant, *id).await.map_err(ui)? {
                    replaced.push(old.content);
                }
            }
        }
        out.push(WaitingMemory { row: row(&item), agent: slug, agent_name, replaced });
    }
    Ok(out)
}

/// Keep or refuse what waits. Says how many were answered; what no longer waits is passed over.
#[tauri::command]
pub async fn review_memory(state: State<'_, AppState>, ids: Vec<String>, approve: bool) -> Result<u32, UiError> {
    let services = state.services()?;
    let ids = ids.iter().map(|id| parse_id(id)).collect::<Result<Vec<_>, _>>()?;
    let mut count = 0;
    for id in ids {
        let done =
            services.memory_store.review_memory(&services.tenant, id, approve, "desktop", now()).await.map_err(ui)?;
        count += u32::from(done.is_some());
    }
    services.memory.recall().invalidate_all();
    if approve {
        let _ = services.memory.embed_missing(&services.tenant, &tokio_util::sync::CancellationToken::new()).await;
    }
    Ok(count)
}

#[tauri::command]
pub async fn undo_learned(state: State<'_, AppState>, id: String) -> Result<bool, UiError> {
    let services = state.services()?;
    let done = services.memory_store.undo_learned(&services.tenant, parse_id(&id)?, now()).await.map_err(ui)?;
    services.memory.recall().invalidate_all();
    Ok(done)
}

fn agent_id(text: &str) -> Result<AgentId, UiError> {
    text.parse().map_err(|e: ranzip_core::IdError| UiError::message(e.to_string()))
}

/// Take back everything an agent learned since a moment.
#[tauri::command]
pub async fn forget_learned(state: State<'_, AppState>, agent: String, since: i64) -> Result<u64, UiError> {
    let services = state.services()?;
    let agent = agent_id(&agent)?;
    let gone = services
        .memory_store
        .forget_learned_since(&services.tenant, agent, Timestamp(since), now())
        .await
        .map_err(ui)?;
    services.memory.recall().invalidate_all();
    Ok(gone)
}

/// What an agent's learning did and cost since a moment.
#[derive(Serialize, Default)]
pub struct LearningSummary {
    runs: u64,
    added: u64,
    corrected: u64,
    reinforced: u64,
    waiting: u64,
    cost_micros: u64,
    /// Why the newest pass that failed did.
    problem: Option<String>,
}

#[tauri::command]
pub async fn learning_summary(
    state: State<'_, AppState>,
    agent: String,
    since: i64,
) -> Result<LearningSummary, UiError> {
    let services = state.services()?;
    let runs = services
        .memory_store
        .learning_runs(&services.tenant, Some(agent_id(&agent)?), Timestamp(since))
        .await
        .map_err(ui)?;
    // Newest first: a problem is worth showing only while nothing worked after it.
    let mut summary = LearningSummary { problem: runs.first().and_then(|r| r.error.clone()), ..Default::default() };
    for run in runs {
        summary.runs += 1;
        summary.added += u64::from(run.added);
        summary.corrected += u64::from(run.corrected);
        summary.reinforced += u64::from(run.reinforced);
        summary.waiting += u64::from(run.waiting);
        summary.cost_micros += run.cost_micros;
    }
    Ok(summary)
}

/// What memory put into a run's context: the frozen recall and what each part cost.
#[tauri::command]
pub async fn run_context(state: State<'_, AppState>, id: String) -> Result<Value, UiError> {
    let services = state.services()?;
    let id: ExecutionId = id.parse().map_err(|e: ranzip_core::IdError| e.to_string())?;
    let events = ranzip_core::ExecutionEngine::events(&services.engine, &services.tenant, id, 0).await.map_err(ui)?;
    let snapshot = services.memory_store.snapshot(id).await.map_err(ui)?;
    let requested = events.iter().find(|e| e.kind.name() == "execution.model.requested");
    Ok(json!({
        "recall": snapshot.map(|s| s.doc),
        "segments": requested.map(|e| e.payload["segments"].clone()),
        "token_factor": requested.map(|e| e.payload["token_factor"].clone()),
    }))
}
