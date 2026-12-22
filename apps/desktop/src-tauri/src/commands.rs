//! The commands the interface can call. They return `Result<T, UiError>`: the text is shown to the person as it is.
//! The interface decides nothing about permissions or state; it asks, and the engine answers.

use futures_util::StreamExt;
use ranzip_core::MemoryStore;
use ranzip_core::{
    Action, Approval, ApprovalDecision, ApprovalId, EraseReport, Execution, ExecutionDetail, ExecutionEngine,
    ExecutionEvent, ExecutionId, ExecutionState, Grants, Limits, ListFilter, NewExecution, TaskRequest, Timestamp,
    ToolCallRecord, ToolSpec, tool_grant, workspace_grant,
};
use ranzip_runtime::{ExecutionSummary, summarize};
use ranzip_store::EraseOptions;
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;

use crate::state::{AppState, Services};
use crate::ui_error::{UiError, ui};

fn id_of(text: &str) -> Result<ExecutionId, UiError> {
    text.parse::<ExecutionId>().map_err(ui)
}

fn services(state: &AppState) -> Result<&Services, UiError> {
    state.services()
}

/// What the interface shows in its footer and when something is wrong.
#[derive(Serialize)]
pub struct AppInfo {
    version: String,
    data_dir: String,
    /// Set when the engine could not start.
    error: Option<String>,
    /// For screenshots and reviews: a screen to open straight away (`RANZIP_START_VIEW`). Only debug builds honour it.
    start_view: Option<String>,
}

/// The interface has loaded. With `RANZIP_SMOKE` set (a check that an installed app starts, in the installer and end-to-end jobs) the
/// app says so on its standard output and closes, so a script can wait for one line instead of looking at a window.
#[tauri::command]
pub fn app_ready(app: tauri::AppHandle) {
    if std::env::var_os("RANZIP_SMOKE").is_some() {
        println!("Ranzip ready {}", env!("CARGO_PKG_VERSION"));
        app.exit(0);
    }
}

#[tauri::command]
pub fn app_info(state: State<'_, AppState>) -> AppInfo {
    AppInfo {
        version: env!("CARGO_PKG_VERSION").to_string(),
        data_dir: state.home.display().to_string(),
        error: state.services.as_ref().err().map(|error| error.message.clone()),
        start_view: if cfg!(debug_assertions) { std::env::var("RANZIP_START_VIEW").ok() } else { None },
    }
}

#[tauri::command]
pub fn list_tools(state: State<'_, AppState>) -> Result<Vec<ToolSpec>, UiError> {
    Ok(offered(services(&state)?.engine.tools().list()))
}

/// The tools a person may give to an agent or a run: all but those only the assistant can use.
fn offered(mut tools: Vec<ToolSpec>) -> Vec<ToolSpec> {
    tools.retain(|tool| !ranzip_assistant::assistant::is_assistant_tool(&tool.id));
    tools
}

#[tauri::command]
pub async fn list_runs(state: State<'_, AppState>, limit: Option<u32>) -> Result<Vec<Execution>, UiError> {
    let services = services(&state)?;
    // The runs somebody asked for. What agents started for them belongs to them and is shown under them.
    let filter =
        ListFilter { limit: limit.unwrap_or(50).clamp(1, 500) as usize, roots_only: true, ..ListFilter::default() };
    services.engine.list(&services.tenant, &filter).await.map_err(ui)
}

/// A task as the search lists it.
#[derive(Serialize)]
pub struct RunName {
    id: String,
    title: String,
    state: ExecutionState,
}

/// Every task somebody asked for, newest first, by name only: what the search looks through.
#[tauri::command]
pub async fn run_index(state: State<'_, AppState>) -> Result<Vec<RunName>, UiError> {
    let services = services(&state)?;
    // The largest count every store accepts.
    let filter = ListFilter { limit: i32::MAX as usize, roots_only: true, ..ListFilter::default() };
    let runs = services.engine.list(&services.tenant, &filter).await.map_err(ui)?;
    Ok(runs
        .into_iter()
        .map(|run| RunName {
            id: run.id.to_string(),
            title: run.request.prompt.chars().take(300).collect(),
            state: run.state,
        })
        .collect())
}

/// What the trees started since `since` have cost, however many there are, with what learning from them cost: the sidebar's
/// spend today. A root holds what its sub-runs cost, so each tree counts once.
#[tauri::command]
pub async fn spend_since(state: State<'_, AppState>, since: i64) -> Result<u64, UiError> {
    let services = services(&state)?;
    let filter = ListFilter { roots_only: true, ..ListFilter::all_since(Timestamp(since)) };
    let runs = services.engine.list(&services.tenant, &filter).await.map_err(ui)?;
    let learned = services.memory_store.learning_runs(&services.tenant, None, Timestamp(since)).await.map_err(ui)?;
    let ran: u64 = runs.iter().map(|run| run.usage.cost_micros).sum();
    Ok(ran + learned.iter().map(|run| run.cost_micros).sum::<u64>())
}

/// The latest runs asked of a team, newest first, among the last 500 runs somebody asked for.
#[tauri::command]
pub async fn team_runs(state: State<'_, AppState>, slug: String) -> Result<Vec<Execution>, UiError> {
    let services = services(&state)?;
    let filter = ListFilter { limit: 500, roots_only: true, ..ListFilter::default() };
    let mut runs = services.engine.list(&services.tenant, &filter).await.map_err(ui)?;
    runs.retain(|run| run.agent.as_ref().is_some_and(|a| a.team.as_deref() == Some(slug.as_str())));
    runs.truncate(8);
    Ok(runs)
}

/// One execution with everything that belongs to it.
#[derive(Serialize)]
pub struct RunDetail {
    execution: Execution,
    tool_calls: Vec<ToolCallRecord>,
    approvals: Vec<Approval>,
    summary: ExecutionSummary,
}

#[tauri::command]
pub async fn run_detail(state: State<'_, AppState>, id: String) -> Result<RunDetail, UiError> {
    let services = services(&state)?;
    let id = id_of(&id)?;
    let detail: ExecutionDetail = services.engine.detail(&services.tenant, id).await.map_err(ui)?;
    let events = services.engine.events(&services.tenant, id, 0).await.map_err(ui)?;
    let summary = summarize(&detail, &events);
    Ok(RunDetail { execution: detail.execution, tool_calls: detail.tool_calls, approvals: detail.approvals, summary })
}

/// What the "new run" form sends.
#[derive(Deserialize)]
pub struct StartRun {
    prompt: String,
    #[serde(default)]
    instructions: Option<String>,
    /// Tool ids (or patterns) the run may use.
    #[serde(default)]
    allow_tools: Vec<String>,
    #[serde(default)]
    allow_read: Vec<String>,
    #[serde(default)]
    allow_write: Vec<String>,
    #[serde(default)]
    workspace: Option<String>,
    #[serde(default)]
    max_iterations: Option<u32>,
    /// The most the run may spend, in millionths of a dollar.
    #[serde(default)]
    max_cost_micros: Option<u64>,
    /// The most seconds of work.
    #[serde(default)]
    max_seconds: Option<u64>,
    /// `provider/model`, `route:name`, an alias or `demo`. Empty means the default.
    #[serde(default)]
    model: Option<String>,
    /// The conversation this run continues. Left out: a new conversation is started.
    #[serde(default)]
    conversation: Option<String>,
    /// Files the run is given to read (ADR-0049): at most ten, each checked before the run exists.
    #[serde(default)]
    attachments: Vec<String>,
    /// What the run may use from memory. Left out: everything.
    #[serde(default)]
    memory: Option<MemoryChoice>,
    /// The servers and services the run may reach.
    #[serde(default)]
    integrations: IntegrationChoice,
}

/// What the New run form lets a run reach. Each entry has the same meaning as the matching `--allow-…` flag of the command line.
#[derive(Deserialize, Default)]
pub struct IntegrationChoice {
    /// MCP servers, by name: every tool of the server may be used (each still asks first).
    #[serde(default)]
    mcp: Vec<String>,
    #[serde(default)]
    http: Vec<String>,
    #[serde(default)]
    repo: Vec<String>,
    #[serde(default)]
    jira: Vec<String>,
    #[serde(default)]
    chat: Vec<String>,
    #[serde(default)]
    db: Vec<String>,
    #[serde(default)]
    code: Vec<String>,
    /// Branches of the workspace's repository (`--allow-git`).
    #[serde(default)]
    git: Vec<String>,
    /// Where it may push (`--allow-git-push`).
    #[serde(default)]
    git_push: Vec<String>,
}

type Expand = fn(&str) -> Result<Vec<ranzip_core::Permission>, String>;

impl IntegrationChoice {
    fn grants(&self, mut grants: Grants) -> Result<Grants, UiError> {
        use ranzip_hub::grants;
        for name in &self.mcp {
            grants = grants.with(tool_grant(&format!("mcp.{name}.*"))?);
        }
        let groups: [(&Vec<String>, Expand); 8] = [
            (&self.http, grants::http),
            (&self.repo, grants::repo),
            (&self.jira, grants::jira),
            (&self.chat, grants::chat),
            (&self.db, grants::db),
            (&self.code, grants::code),
            (&self.git, grants::git),
            (&self.git_push, grants::git_push),
        ];
        for (items, expand) in groups {
            for item in items {
                for permission in expand(item)? {
                    grants = grants.with(permission);
                }
            }
        }
        Ok(grants)
    }
}

/// The switches of the New run form.
#[derive(Deserialize)]
pub struct MemoryChoice {
    conversation: bool,
    long_term: bool,
    knowledge: bool,
    operations: bool,
}

/// The model reference for a new run: what was chosen, else the default when there is one, else the simulated model.
fn model_for(services: &Services, chosen: Option<&str>) -> Result<String, UiError> {
    use ranzip_core::StepPhase;
    let chosen = chosen.map(str::trim).filter(|m| !m.is_empty());
    let model = match chosen {
        Some(model) => model.to_string(),
        None if services.router.resolve("default", StepPhase::Start).is_ok() => "default".to_string(),
        None => "demo".to_string(),
    };
    // Say now, in words, what a typo or an unknown provider means, instead of failing inside the run.
    services.router.resolve(&model, StepPhase::Start)?;
    Ok(model)
}

#[tauri::command]
pub async fn start_run(state: State<'_, AppState>, request: StartRun) -> Result<Execution, UiError> {
    let services = services(&state)?;
    let mut grants = Grants::none();
    for tool in &request.allow_tools {
        grants = grants.with(tool_grant(tool)?);
    }
    for pattern in &request.allow_read {
        grants = grants.with(workspace_grant(Action::Read, pattern)?);
    }
    for pattern in &request.allow_write {
        grants = grants.with(workspace_grant(Action::Write, pattern)?);
    }
    grants = request.integrations.grants(grants)?;
    let workspace = match request.workspace.as_deref().map(str::trim).filter(|w| !w.is_empty()) {
        Some(path) => Some(
            std::fs::canonicalize(path)
                .map_err(|e| UiError::message(format!("The workspace {path} cannot be used: {e}")))?,
        ),
        None => None,
    };
    let mut limits = Limits::default();
    if let Some(n) = request.max_iterations {
        limits.max_iterations = n;
    }
    limits.max_cost_micros = request.max_cost_micros.filter(|micros| *micros > 0);
    if let Some(seconds) = request.max_seconds.filter(|s| *s > 0) {
        limits.max_active_ms = seconds.saturating_mul(1_000);
    }
    let attachments = crate::attachment_commands::read(services, &request.attachments).await?;
    let new = NewExecution {
        tenant: Some(services.tenant.clone()),
        request: TaskRequest {
            instructions: request.instructions.filter(|text| !text.trim().is_empty()),
            prompt: request.prompt,
            model: model_for(services, request.model.as_deref())?,
            attachments,
            ..TaskRequest::default()
        },
        limits,
        grants,
        workspace,
        // The desktop always has a conversation, so "Continue" can pick it up.
        conversation: Some(match request.conversation.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
            Some(id) => ranzip_core::ConversationId::new(id).map_err(ui)?,
            None => ranzip_core::ConversationId::new(format!("chat-{}", &ExecutionId::new().to_string()[24..]))
                .map_err(ui)?,
        }),
        memory: match request.memory {
            Some(m) => ranzip_core::MemoryOptions {
                conversation: m.conversation,
                long_term: m.long_term,
                knowledge: if m.knowledge { ranzip_core::RecallMode::Auto } else { ranzip_core::RecallMode::Off },
                operations: if m.operations { ranzip_core::RecallMode::Auto } else { ranzip_core::RecallMode::Off },
            },
            None => ranzip_core::MemoryOptions::default(),
        },
        ..NewExecution::default()
    };
    let created = services.engine.create(new).await.map_err(ui)?;
    services.engine.start(&services.tenant, created.id).await.map_err(ui)
}

/// Run a finished execution again on `model`: from its recording (nothing runs) or with its tools live.
#[tauri::command]
pub async fn replay_run(
    state: State<'_, AppState>,
    id: String,
    model: String,
    live: bool,
) -> Result<Execution, UiError> {
    let services = services(&state)?;
    let id = id_of(&id)?;
    let tools = if live { ranzip_core::ReplayTools::Live } else { ranzip_core::ReplayTools::Recorded };
    let new = services.engine.replay_request(&services.tenant, id, model.trim(), tools).await.map_err(ui)?;
    let created = services.engine.create(new).await.map_err(ui)?;
    services.memory.copy_recall(id, created.id).await.map_err(ui)?;
    services.engine.start(&services.tenant, created.id).await.map_err(ui)
}

/// Send the events of an execution to the interface, first the ones already stored (after `after_seq`), then live ones,
/// until the execution finishes or `stop_watch` is called.
#[tauri::command]
pub async fn watch_run(
    state: State<'_, AppState>,
    id: String,
    after_seq: u64,
    on_event: Channel<ExecutionEvent>,
) -> Result<(), UiError> {
    let services = services(&state)?;
    let id = id_of(&id)?;
    let mut stream = services.engine.subscribe(&services.tenant, id, after_seq).await.map_err(ui)?;
    let stop = state.watch(id);
    loop {
        tokio::select! {
            _ = stop.cancelled() => break,
            next = stream.next() => match next {
                Some(event) => {
                    if on_event.send(event).is_err() {
                        break;
                    }
                }
                None => break,
            },
        }
    }
    Ok(())
}

#[tauri::command]
pub fn stop_watch(state: State<'_, AppState>, id: String) -> Result<(), UiError> {
    state.unwatch(id_of(&id)?);
    Ok(())
}

/// What answering did: the run, and what became of a request not to be asked again.
#[derive(Serialize)]
pub struct Decided {
    execution: Execution,
    saved: Option<SavedChoice>,
    not_saved: Option<UiError>,
}

/// The agent version that now holds the choice.
#[derive(Serialize)]
pub struct SavedChoice {
    agent: String,
    version: u32,
}

#[tauri::command]
pub async fn decide_run(
    state: State<'_, AppState>,
    id: String,
    approval_id: String,
    approve: bool,
    note: Option<String>,
    call_hash: Option<String>,
    remember: Option<bool>,
) -> Result<Decided, UiError> {
    let services = services(&state)?;
    let approval = approval_id.parse::<ApprovalId>().map_err(ui)?;
    let decision = ApprovalDecision {
        approve,
        decided_by: "desktop".into(),
        note: note.filter(|n| !n.trim().is_empty()),
        call_hash,
        automatic: false,
        remember: remember.unwrap_or(false),
    };
    let answered = services.hub.answer_approval(&services.engine, id_of(&id)?, approval, decision).await.map_err(ui)?;
    Ok(Decided {
        execution: answered.execution,
        saved: answered.saved.map(|s| SavedChoice { agent: s.agent.slug.to_string(), version: s.version.version }),
        not_saved: answered.not_saved.map(ui),
    })
}

#[tauri::command]
pub async fn cancel_run(state: State<'_, AppState>, id: String, reason: Option<String>) -> Result<Execution, UiError> {
    let services = services(&state)?;
    services.engine.cancel(&services.tenant, id_of(&id)?, reason).await.map_err(ui)
}

/// Delete runs a person chose, each with everything it started (ADR-0086). With `stop`, one that is still going is cancelled first;
/// without it, it is left and the report says why.
#[tauri::command]
pub async fn delete_runs(state: State<'_, AppState>, ids: Vec<String>, stop: bool) -> Result<EraseReport, UiError> {
    let services = services(&state)?;
    let ids = ids.iter().map(|id| id_of(id)).collect::<Result<Vec<_>, _>>()?;
    erase(services, ids, stop, EraseOptions::default()).await
}

/// Delete every run that has finished.
#[tauri::command]
pub async fn delete_finished_runs(state: State<'_, AppState>) -> Result<EraseReport, UiError> {
    let services = services(&state)?;
    let ids = services.retention.finished_roots(&services.tenant).await.map_err(ui)?;
    erase(services, ids, false, EraseOptions::default()).await
}

pub(crate) async fn erase(
    services: &Services,
    ids: Vec<ExecutionId>,
    stop: bool,
    options: EraseOptions,
) -> Result<EraseReport, UiError> {
    if stop {
        ranzip_hub::runs::stop_runs(&services.engine, &services.tenant, &ids).await;
    }
    // Tasks and reports read what their runs answered before the answers go.
    services.projects.reconcile().await.map_err(ui)?;
    services.workforce.reconcile().await.map_err(ui)?;
    services.retention.erase_with(&services.tenant, &ids, options).await.map_err(ui)
}

#[tauri::command]
pub async fn pause_run(state: State<'_, AppState>, id: String) -> Result<Execution, UiError> {
    let services = services(&state)?;
    services.engine.pause(&services.tenant, id_of(&id)?).await.map_err(ui)
}

#[tauri::command]
pub async fn resume_run(state: State<'_, AppState>, id: String) -> Result<Execution, UiError> {
    let services = services(&state)?;
    services.engine.resume(&services.tenant, id_of(&id)?).await.map_err(ui)
}

/// One provider as the settings screen shows it. Never carries a key.
#[derive(Serialize)]
pub struct ProviderRow {
    name: String,
    kind: String,
    url: String,
    local: bool,
    enabled: bool,
    /// `not_needed`, `present`, `missing` or `unavailable`.
    key: String,
    key_note: Option<String>,
}

#[tauri::command]
pub async fn list_providers(state: State<'_, AppState>) -> Result<Vec<ProviderRow>, UiError> {
    let services = services(&state)?;
    let secrets = services.secrets.clone();
    let config = services.router.config();
    // The keychain can be slow; keep it off the async threads.
    tokio::task::spawn_blocking(move || {
        ranzip_providers::provider_statuses(&config, &secrets)
            .into_iter()
            .map(|s| {
                use ranzip_providers::KeyStatus::*;
                let (key, key_note) = match s.key {
                    NotNeeded => ("not_needed", None),
                    Present => ("present", None),
                    Missing => ("missing", None),
                    Unavailable(why) => ("unavailable", Some(why)),
                };
                ProviderRow {
                    name: s.name,
                    kind: s.kind.as_str().into(),
                    url: s.url,
                    local: s.local,
                    enabled: s.enabled,
                    key: key.into(),
                    key_note,
                }
            })
            .collect()
    })
    .await
    .map_err(ui)
}

fn known_provider(services: &Services, name: &str) -> Result<(), UiError> {
    ranzip_providers::secrets::validate_name(name).map_err(ui)?;
    if services.router.config().instances().iter().any(|p| p.name == name) {
        Ok(())
    } else {
        Err(UiError::message(format!("There is no provider called “{name}”.")))
    }
}

/// The key goes from the field straight to the keychain. It is not stored in the interface, logged or returned.
#[tauri::command]
pub async fn set_provider_key(state: State<'_, AppState>, name: String, key: String) -> Result<(), UiError> {
    let services = state.services_arc()?;
    known_provider(&services, &name)?;
    let key = key.trim().to_string();
    ranzip_providers::secrets::validate_value(&key).map_err(ui)?;
    tokio::task::spawn_blocking(move || {
        services.secrets.set(&name, &ranzip_core::Secret::new(key)).map_err(ui)?;
        // What “default” means depends on which keys there are.
        crate::provider_commands::reread(&services)
    })
    .await
    .map_err(ui)?
}

#[tauri::command]
pub async fn remove_provider_key(state: State<'_, AppState>, name: String) -> Result<bool, UiError> {
    let services = state.services_arc()?;
    known_provider(&services, &name)?;
    tokio::task::spawn_blocking(move || {
        let removed = services.secrets.remove(&name).map_err(ui)?;
        crate::provider_commands::reread(&services)?;
        Ok(removed)
    })
    .await
    .map_err(ui)?
}

/// What a provider offers. Asks the provider (no conversation is sent) and teaches the router what it finds.
#[tauri::command]
pub async fn test_provider(state: State<'_, AppState>, name: String) -> Result<usize, UiError> {
    let services = services(&state)?;
    known_provider(services, &name)?;
    let found = ranzip_providers::discover_all(&services.router, &tokio_util::sync::CancellationToken::new()).await;
    match found.into_iter().find(|d| d.provider == name) {
        Some(d) => d.models.map(|m| m.len()).map_err(UiError::message),
        None => Err(UiError::message(format!("{name} is turned off or cannot list its models."))),
    }
}

/// A model for the picker.
#[derive(Serialize)]
pub struct ModelRow {
    reference: String,
    name: String,
    context_window: u64,
    tools: bool,
    vision: bool,
    local: bool,
    price_known: bool,
    /// Dollars per million tokens read and written, when the price is known.
    input_price: Option<f64>,
    output_price: Option<f64>,
    /// The catalogue's quality tier from 1 to 5; `0` when it has none.
    tier: u8,
    /// Connected, on, allowed by the policy and able to use tools: a run could be given it now.
    usable: bool,
}

/// The picker's choices: the aliases and routes from the configuration, then the known models.
#[derive(Serialize)]
pub struct ModelChoices {
    aliases: Vec<String>,
    routes: Vec<String>,
    models: Vec<ModelRow>,
    /// What “default” resolves to, or why it does not.
    default: Result<String, String>,
    /// Only providers on this computer are used.
    local_only: bool,
}

#[tauri::command]
pub fn list_models(state: State<'_, AppState>) -> Result<ModelChoices, UiError> {
    use ranzip_core::StepPhase;
    let services = services(&state)?;
    let router = &services.router;
    let usable: std::collections::HashSet<String> = router.usable_models(&[]).into_iter().map(|m| m.selector).collect();
    let mut models: Vec<ModelRow> = router
        .known_models()
        .into_iter()
        .filter(|m| m.tools)
        .map(|m| ModelRow {
            reference: format!("{}/{}", m.provider, m.id),
            name: if m.display_name.is_empty() { m.id.clone() } else { m.display_name.clone() },
            context_window: m.context_window,
            tools: m.tools,
            vision: m.vision,
            local: router.provider(&m.provider).is_some_and(|p| p.local),
            price_known: m.price.is_some(),
            input_price: m.price.as_ref().map(|p| p.input),
            output_price: m.price.as_ref().map(|p| p.output),
            tier: m.tier,
            usable: usable.contains(&format!("{}/{}", m.provider, m.id)),
        })
        .collect();
    models.sort_by(|a, b| a.reference.cmp(&b.reference));
    let config = router.config();
    let default = router
        .resolve("default", StepPhase::Start)
        .map(|r| r.candidates.first().map(|c| c.label()).unwrap_or_default());
    Ok(ModelChoices {
        aliases: config.alias.keys().cloned().collect(),
        routes: config.routes.iter().map(|r| r.name.clone()).collect(),
        models,
        default,
        local_only: config.local_only,
    })
}

/// What an approval of `git.commit` or `git.push` is about, read from the repository with the run's own grants.
#[tauri::command]
pub async fn git_preview(
    state: State<'_, AppState>,
    execution_id: String,
    approval_id: String,
) -> Result<serde_json::Value, UiError> {
    use ranzip_core::ExecutionEngine as _;
    let services = state.services()?;
    let id: ranzip_core::ExecutionId = execution_id.parse().map_err(ui)?;
    let detail = services.engine.detail(&services.tenant, id).await.map_err(ui)?;
    let approval = detail
        .approvals
        .iter()
        .find(|a| a.id.to_string() == approval_id)
        .ok_or_else(|| UiError::message("That approval is not waiting on this run."))?;
    let root =
        detail.execution.workspace.as_deref().ok_or_else(|| UiError::message("This run has no workspace folder."))?;
    ranzip_tools::git::preview(root, &detail.execution.grants, &approval.tool, &approval.arguments).await.map_err(|e| {
        match e {
            ranzip_core::ToolError::Failed(m) | ranzip_core::ToolError::Retryable(m) => UiError::message(m),
        }
    })
}

#[cfg(test)]
mod offered_tests {
    use super::*;

    #[test]
    fn the_tools_of_the_assistant_are_not_offered_to_agents() {
        let spec = |id: &str| ToolSpec::new(id, id, "does something", serde_json::json!({"type": "object"}));
        let all = ["agents.list", "plan.propose", "tasks.list", "memory.search", "report"].map(spec).to_vec();
        let ids: Vec<String> = offered(all).into_iter().map(|t| t.id).collect();
        assert_eq!(ids, ["tasks.list", "memory.search"]);
    }
}
