//! The commands behind the Agents screens: agents and their versions, skills, evaluations, conversations and live text.
//! Like every command they return plain text errors and decide nothing the hub, the store or the engine does not decide.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use futures_util::StreamExt;
use ranzip_agents::diff::Change as Line;
use ranzip_agents::evals::{EvalOptions, Evaluator, compare};
use ranzip_agents::{AgentAsk, AgentCard};
use ranzip_core::TemplateWords;
use ranzip_core::{
    Agent, AgentConversation, AgentSlug, AgentSpec, AgentStore, AgentVersion, Approval, ConversationId, EraseReport,
    EvalCase, EvalRun, EvalRunId, Execution, ExecutionEngine, ExecutionId, ListFilter, LiveEvent, SkillRecord,
    StoredCase, ToolCallRecord, conversation_title,
};
use ranzip_hub::access::{AccessCatalog, AccessReview};
use ranzip_hub::agents::{AgentDeleted, AgentPlaces, AgentUses, DeleteAgent};
use ranzip_hub::draft::DraftedAgent;
use ranzip_store::EraseOptions;
use serde::{Deserialize, Serialize};
use tauri::State;
use tauri::ipc::Channel;
use tokio_util::sync::CancellationToken;

use crate::state::{AppState, Services};
use crate::ui_error::{IntoUi, UiError};

fn services(state: &AppState) -> Result<&Services, UiError> {
    state.services()
}

fn text(error: impl IntoUi) -> UiError {
    error.into_ui()
}

// ---------------------------------------------------------------------------------------------------------------------
// Agents

#[tauri::command]
pub async fn agents_list(
    state: State<'_, AppState>,
    include_archived: Option<bool>,
) -> Result<Vec<AgentCard>, UiError> {
    services(&state)?.hub.agent_cards(include_archived.unwrap_or(false)).await.map_err(text)
}

/// An agent with one of its versions and the skills that version pins.
#[derive(Serialize)]
pub struct AgentDetail {
    agent: Agent,
    version: AgentVersion,
    skills: Vec<SkillRecord>,
    cases: usize,
}

#[tauri::command]
pub async fn agent_get(state: State<'_, AppState>, slug: String, version: Option<u32>) -> Result<AgentDetail, UiError> {
    let services = services(&state)?;
    let (agent, found) = services.hub.agent_version(&slug, version).await.map_err(text)?;
    let mut skills = Vec::new();
    for pin in &found.spec.skills {
        if let Some(record) =
            services.hub.agents.skill_version(&services.tenant, &pin.name, &pin.hash).await.map_err(text)?
        {
            skills.push(record);
        }
    }
    let cases = services.hub.agents.eval_cases(&services.tenant, agent.id).await.map_err(text)?.len();
    Ok(AgentDetail { agent, version: found, skills, cases })
}

/// What saving or importing did.
#[derive(Serialize)]
pub struct Saved {
    slug: String,
    version: u32,
    created: bool,
    changed: bool,
}

impl From<ranzip_hub::agents::Imported> for Saved {
    fn from(i: ranzip_hub::agents::Imported) -> Self {
        Saved { slug: i.agent.slug.to_string(), version: i.version.version, created: i.created, changed: i.changed }
    }
}

#[tauri::command]
pub async fn agent_save(state: State<'_, AppState>, spec: AgentSpec, note: Option<String>) -> Result<Saved, UiError> {
    let services = services(&state)?;
    spec.validate().map_err(text)?;
    services.hub.save_spec(spec, note.filter(|n| !n.trim().is_empty())).await.map(Into::into).map_err(text)
}

/// A new agent as it starts, for the creation page.
#[tauri::command]
pub async fn agent_blank(state: State<'_, AppState>) -> Result<AgentSpec, UiError> {
    services(&state)?.hub.blank_agent().map_err(text)
}

/// Have a model draft an agent from a description. Nothing is saved: the creation page shows it for a person to read.
#[tauri::command]
pub async fn agent_draft(state: State<'_, AppState>, asked: String, model: String) -> Result<DraftedAgent, UiError> {
    let services = services(&state)?;
    services.hub.draft_agent(&asked, &model, services.router.as_ref(), &Default::default()).await.map_err(text)
}

/// Make a new agent. A short name that is taken is refused, so nothing is written over.
#[tauri::command]
pub async fn agent_create(state: State<'_, AppState>, spec: AgentSpec) -> Result<Saved, UiError> {
    services(&state)?.hub.create_agent(spec, Some("created".into())).await.map(Into::into).map_err(text)
}

#[tauri::command]
pub async fn agent_duplicate(
    state: State<'_, AppState>,
    slug: String,
    new_slug: String,
    name: Option<String>,
) -> Result<Saved, UiError> {
    services(&state)?.hub.duplicate_agent(&slug, &new_slug, name.as_deref()).await.map(Into::into).map_err(text)
}

/// Keep a picture the person chose, sent as base64. The answer is its hash, to put in an avatar. The hub reads the bytes and
/// refuses what is not a small PNG, JPEG or WebP.
#[tauri::command]
pub async fn picture_put(state: State<'_, AppState>, data: String) -> Result<String, UiError> {
    let services = services(&state)?;
    let too_large = || {
        ranzip_core::Error::Refused(Box::new(ranzip_core::Reason::new(
            "picture.too_large",
            [("max", (ranzip_core::MAX_PICTURE_BYTES / 1024).to_string())],
        )))
    };
    if data.len() > ranzip_core::MAX_PICTURE_BYTES.div_ceil(3) * 4 {
        return Err(text(too_large()));
    }
    let bytes = STANDARD
        .decode(data)
        .map_err(|_| text(ranzip_core::Error::Refused(Box::new(ranzip_core::Reason::new("picture.kind", [])))))?;
    services.hub.put_picture(bytes).await.map_err(text)
}

/// A picture as a `data:` address the page may show, or nothing when it is not here.
#[tauri::command]
pub async fn picture_get(state: State<'_, AppState>, hash: String) -> Result<Option<String>, UiError> {
    let found = services(&state)?.hub.picture(&hash).await.map_err(text)?;
    Ok(found.map(|p| format!("data:{};base64,{}", p.kind().mime(), STANDARD.encode(p.bytes()))))
}

/// A thing with a name that the access editor offers.
#[derive(Serialize)]
pub struct Choice {
    name: String,
    label: String,
}

/// A connection and what it connects to.
#[derive(Serialize)]
pub struct ConnectionChoice {
    name: String,
    kind: ranzip_core::ConnectionKind,
}

/// Everything the access editor offers to choose from.
#[derive(Serialize)]
pub struct AccessOptions {
    catalog: AccessCatalog,
    connections: Vec<ConnectionChoice>,
    agents: Vec<Choice>,
    projects: Vec<Choice>,
}

#[tauri::command]
pub async fn agent_access_options(state: State<'_, AppState>) -> Result<AccessOptions, UiError> {
    let services = services(&state)?;
    let catalog = services.hub.access_catalog().await.map_err(text)?;
    let connections = services.hub.connections().await.map_err(text)?;
    let connections = connections.into_iter().map(|c| ConnectionChoice { name: c.name, kind: c.kind }).collect();
    let agents = services.hub.agent_cards(false).await.map_err(text)?;
    let agents = agents.into_iter().map(|a| Choice { name: a.slug.to_string(), label: a.name }).collect();
    let projects = services.projects.projects(false).await.map_err(text)?;
    let projects =
        projects.into_iter().map(|c| Choice { name: c.project.key.to_string(), label: c.project.name }).collect();
    Ok(AccessOptions { catalog, connections, agents, projects })
}

/// What a definition that is not saved yet amounts to: what happens with each tool it reaches, and what is wrong in it.
#[tauri::command]
pub async fn agent_access_review(state: State<'_, AppState>, spec: AgentSpec) -> Result<AccessReview, UiError> {
    let services = services(&state)?;
    let mut keys = Vec::new();
    for archived in [false, true] {
        let cards = services.projects.projects(archived).await.map_err(text)?;
        keys.extend(cards.into_iter().map(|c| c.project.key.to_string()));
    }
    services.hub.review_access(&spec, &keys, &services.engine).await.map_err(text)
}

/// How to write an access entry that cannot be read, or nothing when it can.
#[tauri::command]
pub fn agent_access_check(entry: String) -> Option<String> {
    ranzip_core::access::compile_entry(&entry).err()
}

#[tauri::command]
pub async fn agent_import(
    state: State<'_, AppState>,
    file: String,
    rename: Option<String>,
    accept_wider: Option<bool>,
) -> Result<Saved, UiError> {
    let rename = rename.filter(|r| !r.trim().is_empty());
    services(&state)?
        .hub
        .import_agent(&file, rename.as_deref(), Some("imported".into()), accept_wider.unwrap_or(false))
        .await
        .map(Into::into)
        .map_err(text)
}

#[tauri::command]
pub async fn agent_export(state: State<'_, AppState>, slug: String, version: Option<u32>) -> Result<String, UiError> {
    services(&state)?.hub.export_agent(&slug, version).await.map_err(text)
}

#[tauri::command]
pub async fn agent_versions(state: State<'_, AppState>, slug: String) -> Result<Vec<AgentVersion>, UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    // Newest first, as the store keeps them.
    services.hub.agents.versions(&services.tenant, agent.id).await.map_err(text)
}

/// One line of a diff between versions.
#[derive(Serialize)]
pub struct DiffRow {
    change: &'static str,
    text: String,
}

#[tauri::command]
pub async fn agent_diff(state: State<'_, AppState>, slug: String, from: u32, to: u32) -> Result<Vec<DiffRow>, UiError> {
    let lines = services(&state)?.hub.diff_agent(&slug, from, to).await.map_err(text)?;
    Ok(lines
        .into_iter()
        .map(|l| DiffRow {
            change: match l.kind {
                Line::Same => "same",
                Line::Added => "added",
                Line::Removed => "removed",
            },
            text: l.text,
        })
        .collect())
}

#[tauri::command]
pub async fn agent_rollback(state: State<'_, AppState>, slug: String, to: u32) -> Result<AgentVersion, UiError> {
    services(&state)?.hub.rollback_agent(&slug, to).await.map_err(text)
}

#[tauri::command]
pub async fn agent_archive(state: State<'_, AppState>, slug: String, archived: bool) -> Result<(), UiError> {
    services(&state)?.hub.archive_agent(&slug, archived).await.map(|_| ()).map_err(text)
}

/// Where an agent is used and what it holds, for the question that confirms deleting it.
#[tauri::command]
pub async fn agent_uses(state: State<'_, AppState>, slug: String) -> Result<AgentUses, UiError> {
    uses(services(&state)?, &slug).await
}

async fn uses(services: &Services, slug: &str) -> Result<AgentUses, UiError> {
    let places = AgentPlaces {
        workflows: &*services.workflows.store,
        org: &**services.workforce.store(),
        memory: &*services.memory_store,
        retention: &services.retention,
    };
    services.hub.agent_uses(slug, places).await.map_err(text)
}

/// Delete an agent, letting it go from the organisation first, with its conversations and memory when asked.
#[tauri::command]
pub async fn agent_remove(
    state: State<'_, AppState>,
    slug: String,
    conversations: bool,
    memory: bool,
) -> Result<AgentDeleted, UiError> {
    let services = services(&state)?;
    if uses(services, &slug).await?.worker {
        let agent = AgentSlug::new(&slug).map_err(text)?;
        services.workforce.fire(&agent, "you").await.map_err(text)?;
    }
    if conversations {
        // Tasks and reports read what their runs answered before the answers go.
        services.projects.reconcile().await.map_err(text)?;
        services.workforce.reconcile().await.map_err(text)?;
    }
    let options = DeleteAgent { conversations, memory };
    services
        .hub
        .delete_agent(&slug, options, &services.engine, &services.retention, &*services.memory_store)
        .await
        .map_err(text)
}

/// A starter agent, as the gallery offers it.
#[derive(Serialize)]
pub struct Template {
    id: String,
    category: &'static str,
    name: String,
    description: String,
    emoji: String,
    color: String,
    skills: Vec<String>,
    cases: usize,
    installed: bool,
}

#[tauri::command]
pub async fn agent_templates(state: State<'_, AppState>) -> Result<Vec<Template>, UiError> {
    let all = services(&state)?.hub.templates().await.map_err(text)?;
    Ok(all
        .into_iter()
        .map(|t| Template {
            id: t.id,
            category: t.category.id(),
            name: t.name,
            description: t.description,
            emoji: t.emoji,
            color: t.color,
            skills: t.skills,
            cases: t.cases,
            installed: t.installed,
        })
        .collect())
}

#[tauri::command]
pub async fn agent_add_template(
    state: State<'_, AppState>,
    id: String,
    rename: Option<String>,
    words: Option<TemplateWords>,
) -> Result<Saved, UiError> {
    let rename = rename.filter(|r| !r.trim().is_empty());
    let words = words.unwrap_or_default();
    services(&state)?.hub.add_template_as(&id, rename.as_deref(), &words).await.map(|d| d.imported.into()).map_err(text)
}

// ---------------------------------------------------------------------------------------------------------------------
// Skills

#[tauri::command]
pub async fn skills_list(state: State<'_, AppState>) -> Result<Vec<SkillRecord>, UiError> {
    services(&state)?.hub.skills_list().await.map_err(text)
}

#[tauri::command]
pub async fn skill_import(state: State<'_, AppState>, path: String) -> Result<SkillRecord, UiError> {
    services(&state)?.hub.import_skill(std::path::Path::new(&path)).await.map_err(text)
}

/// Where the packages of one version of a skill stand.
#[derive(serde::Serialize)]
pub struct SkillPackagesView {
    approved_by: Option<String>,
    approved_at: Option<i64>,
    present: bool,
}

fn packages_view(state: ranzip_hub::agents::SkillPackagesState) -> SkillPackagesView {
    SkillPackagesView {
        approved_at: state.approval.as_ref().map(|a| a.at.millis()),
        approved_by: state.approval.map(|a| a.by),
        present: state.present,
    }
}

#[tauri::command]
pub async fn skill_packages(
    state: State<'_, AppState>,
    name: String,
    hash: String,
) -> Result<SkillPackagesView, UiError> {
    services(&state)?.hub.skill_packages_at(&name, &hash).await.map(packages_view).map_err(text)
}

/// Agree to the packages of the version shown, fetching and checking them.
#[tauri::command]
pub async fn skill_approve(
    state: State<'_, AppState>,
    name: String,
    hash: String,
) -> Result<SkillPackagesView, UiError> {
    services(&state)?.hub.approve_skill(&name, &hash, "you").await.map(packages_view).map_err(text)
}

#[tauri::command]
pub async fn skill_remove(state: State<'_, AppState>, name: String) -> Result<(), UiError> {
    services(&state)?.hub.remove_skill(&name).await.map_err(text)
}

/// Read one text file of a skill (what the screen shows when a file is opened).
#[tauri::command]
pub async fn skill_file(state: State<'_, AppState>, hash: String, path: String) -> Result<String, UiError> {
    let library = services(&state)?.hub.skills.clone();
    tokio::task::spawn_blocking(move || {
        let bytes = library.read(&hash, &path, 256 * 1024).map_err(text)?;
        String::from_utf8(bytes).map_err(|_| UiError::message("That file is not text."))
    })
    .await
    .map_err(text)?
}

// ---------------------------------------------------------------------------------------------------------------------
// Evaluations

#[tauri::command]
pub async fn eval_cases(state: State<'_, AppState>, slug: String) -> Result<Vec<StoredCase>, UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    services.hub.agents.eval_cases(&services.tenant, agent.id).await.map_err(text)
}

#[tauri::command]
pub async fn eval_put_case(state: State<'_, AppState>, slug: String, case: EvalCase) -> Result<StoredCase, UiError> {
    let services = services(&state)?;
    case.validate().map_err(text)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    let now = ranzip_core::Clock::now(&ranzip_core::SystemClock);
    services.hub.agents.put_eval_case(&services.tenant, agent.id, case, now).await.map_err(text)
}

#[tauri::command]
pub async fn eval_remove_case(state: State<'_, AppState>, slug: String, name: String) -> Result<(), UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    if services.hub.agents.remove_eval_case(&services.tenant, agent.id, &name).await.map_err(text)? {
        Ok(())
    } else {
        Err(UiError::message(format!("There is no case called {name}.")))
    }
}

/// Ask for the verdicts of a run whose judging waits in a batch.
#[tauri::command]
pub async fn eval_collect(state: State<'_, AppState>, id: String) -> Result<EvalRun, UiError> {
    let services = services(&state)?;
    let id: ranzip_core::EvalRunId = id.parse().map_err(text)?;
    let evaluator = Evaluator {
        engine: std::sync::Arc::new(services.engine.clone()),
        store: services.hub.agents.clone(),
        resolver: services.router.clone(),
        judge: Some(services.router.clone()),
    };
    evaluator.collect(&services.tenant, id, Default::default()).await.map_err(|e| UiError::message(e.to_string()))
}

#[tauri::command]
pub async fn eval_runs(state: State<'_, AppState>, slug: String) -> Result<Vec<EvalRun>, UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    services.hub.agents.eval_runs(&services.tenant, agent.id, 30).await.map_err(text)
}

/// Delete an evaluation run with the runs its cases made. One still going is refused.
#[tauri::command]
pub async fn eval_delete(state: State<'_, AppState>, id: String) -> Result<EraseReport, UiError> {
    let services = services(&state)?;
    let id: EvalRunId = id.parse().map_err(|_| UiError::message(format!("“{id}” is not an evaluation run.")))?;
    services.hub.delete_eval_run(id, &services.engine, &services.retention).await.map_err(text)
}

#[tauri::command]
pub fn eval_running(state: State<'_, AppState>, slug: String) -> Result<bool, UiError> {
    Ok(services(&state)?.evals.lock().contains_key(&slug))
}

/// What the Evals tab asks for.
#[derive(Deserialize)]
pub struct StartEval {
    slug: String,
    #[serde(default)]
    version: Option<u32>,
    /// Models to try, one run each. Empty: the agent's own.
    #[serde(default)]
    models: Vec<String>,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(default)]
    offline: bool,
    /// Send the judge's work as a batch, to collect later.
    #[serde(default)]
    batch: bool,
}

/// Start an evaluation in the background; the screen reads the runs again while it goes.
#[tauri::command]
pub async fn eval_start(state: State<'_, AppState>, request: StartEval) -> Result<(), UiError> {
    let services = state.services_arc()?;
    let (agent, version) = services.hub.agent_version(&request.slug, request.version).await.map_err(text)?;
    let cases = services.hub.agents.eval_cases(&services.tenant, agent.id).await.map_err(text)?;
    if cases.is_empty() {
        return Err(UiError::message(format!("{} has no evaluation cases yet.", agent.slug)));
    }
    let cancel = CancellationToken::new();
    {
        let mut running = services.evals.lock();
        if running.contains_key(&request.slug) {
            return Err(UiError::message(format!("An evaluation of {} is already running.", request.slug)));
        }
        running.insert(request.slug.clone(), cancel.clone());
    }
    let judge: Arc<dyn ranzip_core::ModelGateway> = services.router.clone();
    let engine: Arc<dyn ExecutionEngine> = Arc::new(services.engine.clone());
    let evaluator =
        Evaluator { engine, store: services.hub.agents.clone(), resolver: services.router.clone(), judge: Some(judge) };
    let models: Vec<Option<String>> =
        if request.models.is_empty() { vec![None] } else { request.models.iter().cloned().map(Some).collect() };
    tokio::spawn(async move {
        for model in models {
            if cancel.is_cancelled() {
                break;
            }
            let options = EvalOptions {
                model,
                offline: request.offline,
                tags: request.tags.clone(),
                concurrency: 2,
                batch_judges: request.batch,
                ..EvalOptions::default()
            };
            if let Err(error) = evaluator.run(&agent, &version, cases.clone(), options, cancel.clone(), None).await {
                tracing::warn!(%error, "an evaluation could not run");
                break;
            }
        }
        services.evals.lock().remove(&request.slug);
    });
    Ok(())
}

#[tauri::command]
pub fn eval_cancel(state: State<'_, AppState>, slug: String) -> Result<(), UiError> {
    if let Some(token) = services(&state)?.evals.lock().get(&slug) {
        token.cancel();
    }
    Ok(())
}

/// The change from one run to another, for the comparison.
#[derive(Serialize)]
pub struct CompareRow {
    case: String,
    change: String,
    cost_delta_micros: i64,
    steps_delta: i64,
    score_delta: Option<i64>,
}

#[tauri::command]
pub async fn eval_compare(
    state: State<'_, AppState>,
    before: String,
    after: String,
) -> Result<Vec<CompareRow>, UiError> {
    let services = services(&state)?;
    let find = |id: String| {
        let services = &*services;
        async move {
            let id: EvalRunId =
                id.parse().map_err(|_| UiError::message(format!("“{id}” is not an evaluation run.")))?;
            services
                .hub
                .agents
                .eval_run(&services.tenant, id)
                .await
                .map_err(text)?
                .ok_or_else(|| UiError::message("That evaluation run no longer exists."))
        }
    };
    let (a, b) = (find(before).await?, find(after).await?);
    Ok(compare(&a, &b)
        .into_iter()
        .map(|r| CompareRow {
            case: r.case,
            change: format!("{:?}", r.change),
            cost_delta_micros: r.cost_delta_micros,
            steps_delta: r.steps_delta,
            score_delta: r.score_delta,
        })
        .collect())
}

// ---------------------------------------------------------------------------------------------------------------------
// Conversations

/// What the chat sends.
#[derive(Deserialize)]
pub struct AskAgent {
    slug: String,
    #[serde(default)]
    version: Option<u32>,
    prompt: String,
    #[serde(default)]
    input: Option<serde_json::Value>,
    /// Files the run is given to read (ADR-0049).
    #[serde(default)]
    attachments: Vec<String>,
    #[serde(default)]
    model: Option<String>,
    /// The conversation this continues. Left out: a new one starts.
    #[serde(default)]
    conversation: Option<String>,
    /// Ask a team: its lead (the agent named above) runs and may ask the members.
    #[serde(default)]
    team: Option<String>,
    /// Less memory than the agent has. Left out: all of it.
    #[serde(default)]
    memory: Option<AskMemory>,
    /// Limits that can only narrow the agent's own: money (millionths of a dollar), seconds of work and steps.
    #[serde(default)]
    max_cost_micros: Option<u64>,
    #[serde(default)]
    max_seconds: Option<u64>,
    #[serde(default)]
    max_iterations: Option<u32>,
}

/// The switches of the New run form, when a run is made by an agent.
#[derive(Deserialize)]
pub struct AskMemory {
    conversation: bool,
    long_term: bool,
    knowledge: bool,
    operations: bool,
}

#[tauri::command]
pub async fn agent_ask(state: State<'_, AppState>, request: AskAgent) -> Result<Execution, UiError> {
    let services = services(&state)?;
    let conversation = match request.conversation.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
        Some(id) => ranzip_core::ConversationId::new(id).map_err(text)?,
        None => {
            ranzip_core::ConversationId::new(format!("chat-{}", &ExecutionId::new().to_string()[24..])).map_err(text)?
        }
    };
    let mut narrower = ranzip_core::Limits::default();
    let mut limited = false;
    if let Some(micros) = request.max_cost_micros.filter(|m| *m > 0) {
        narrower.max_cost_micros = Some(micros);
        limited = true;
    }
    if let Some(seconds) = request.max_seconds.filter(|s| *s > 0) {
        narrower.max_active_ms = seconds.saturating_mul(1_000);
        limited = true;
    }
    if let Some(steps) = request.max_iterations.filter(|n| *n > 0) {
        narrower.max_iterations = steps;
        limited = true;
    }
    let attachments = crate::attachment_commands::read(services, &request.attachments)
        .await
        .map_err(|e| e.to_string())
        .map_err(text)?;
    let ask = AgentAsk {
        limits: limited.then_some(narrower),
        prompt: request.prompt,
        input: request.input,
        attachments,
        model: request.model.map(|m| m.trim().to_string()).filter(|m| !m.is_empty()),
        conversation: Some(conversation),
        from_person: true,
        memory: request.memory.map(|m| ranzip_core::MemoryOptions {
            conversation: m.conversation,
            long_term: m.long_term,
            knowledge: if m.knowledge { ranzip_core::RecallMode::Auto } else { ranzip_core::RecallMode::Off },
            operations: if m.operations { ranzip_core::RecallMode::Auto } else { ranzip_core::RecallMode::Off },
        }),
        ..AgentAsk::default()
    };
    let new = match request.team.as_deref().map(str::trim).filter(|t| !t.is_empty()) {
        Some(team) => services.hub.prepare_team_run(team, ask, &*services.router).await,
        None => services.hub.prepare_agent_run(&request.slug, request.version, ask, &*services.router).await,
    }
    .map_err(text)?;
    let created = services.engine.create(new).await.map_err(text)?;
    services.engine.start(&services.tenant, created.id).await.map_err(text)
}

#[tauri::command]
pub async fn agent_threads(state: State<'_, AppState>, slug: String) -> Result<Vec<AgentConversation>, UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    services.hub.agents.conversations(&services.tenant, agent.id, 50).await.map_err(text)
}

/// Name a conversation; an empty name goes back to its first message.
#[tauri::command]
pub async fn conversation_rename(
    state: State<'_, AppState>,
    conversation: String,
    name: String,
) -> Result<(), UiError> {
    let services = services(&state)?;
    let conversation = ConversationId::new(conversation).map_err(text)?;
    let title = conversation_title(&name).map_err(text)?;
    services.hub.agents.rename_conversation(&services.tenant, &conversation, title.as_deref()).await.map_err(text)
}

/// Delete conversations of an agent (every one with `all`): each run in them is deleted as a run is (ADR-0086).
#[tauri::command]
pub async fn conversations_delete(
    state: State<'_, AppState>,
    slug: String,
    conversations: Vec<String>,
    all: bool,
    stop: bool,
    forget: bool,
) -> Result<EraseReport, UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    let (retention, tenant) = (&services.retention, &services.tenant);
    let mut ids = Vec::new();
    if all {
        ids = retention.conversation_roots(tenant, None, Some(agent.id)).await.map_err(text)?;
    } else {
        for conversation in conversations {
            let conversation = ConversationId::new(conversation).map_err(text)?;
            ids.extend(retention.conversation_roots(tenant, Some(&conversation), Some(agent.id)).await.map_err(text)?);
        }
    }
    crate::commands::erase(services, ids, stop, EraseOptions { forget_learned: forget }).await
}

/// One run of a conversation, with what the chat draws from it.
#[derive(Serialize)]
pub struct ThreadRun {
    execution: Execution,
    tool_calls: Vec<ToolCallRecord>,
    approvals: Vec<Approval>,
}

impl ThreadRun {
    pub fn new(execution: Execution, tool_calls: Vec<ToolCallRecord>, approvals: Vec<Approval>) -> Self {
        Self { execution, tool_calls, approvals }
    }
}

#[tauri::command]
pub async fn thread_runs(
    state: State<'_, AppState>,
    slug: String,
    conversation: String,
) -> Result<Vec<ThreadRun>, UiError> {
    let services = services(&state)?;
    let (agent, _) = services.hub.agent(&slug).await.map_err(text)?;
    let filter = ListFilter {
        conversation: Some(ranzip_core::ConversationId::new(conversation).map_err(text)?),
        agent: Some(agent.id),
        limit: 100,
        ..ListFilter::default()
    };
    let mut runs = services.engine.list(&services.tenant, &filter).await.map_err(text)?;
    runs.reverse();
    let mut out = Vec::new();
    for run in runs {
        let detail = services.engine.detail(&services.tenant, run.id).await.map_err(text)?;
        out.push(ThreadRun { execution: detail.execution, tool_calls: detail.tool_calls, approvals: detail.approvals });
    }
    Ok(out)
}

/// What the chat gets while an answer is being written: pieces joined for 30 ms, so the screen draws a few times a second
/// instead of once per word.
#[derive(Serialize, Clone)]
pub struct LiveBatch {
    execution: String,
    text: String,
    /// What the model is thinking, in the same pieces.
    reasoning: String,
    /// Forget what was drawn before this batch: another model took over.
    reset: bool,
}

#[tauri::command]
pub async fn watch_live(state: State<'_, AppState>, id: String, on_text: Channel<LiveBatch>) -> Result<(), UiError> {
    let services = services(&state)?;
    let id: ExecutionId = id.parse().map_err(text)?;
    let mut stream = services.engine.live(&services.tenant, id).await.map_err(text)?;
    let stop = state.watch_live(id);
    let mut pending = String::new();
    let mut thought = String::new();
    let mut reset = false;
    let mut tick = tokio::time::interval(Duration::from_millis(30));
    let execution = id.to_string();
    loop {
        tokio::select! {
            _ = stop.cancelled() => break,
            _ = tick.tick() => {
                if reset || !pending.is_empty() || !thought.is_empty() {
                    let batch = LiveBatch {
                        execution: execution.clone(),
                        text: std::mem::take(&mut pending),
                        reasoning: std::mem::take(&mut thought),
                        reset,
                    };
                    reset = false;
                    if on_text.send(batch).is_err() {
                        break;
                    }
                }
            }
            next = stream.next() => match next {
                Some(LiveEvent::Text { delta, .. }) => pending.push_str(&delta),
                Some(LiveEvent::Reasoning { delta, .. }) => thought.push_str(&delta),
                Some(LiveEvent::Reset { .. }) => {
                    pending.clear();
                    thought.clear();
                    reset = true;
                }
                None => break,
            },
        }
    }
    Ok(())
}

#[tauri::command]
pub fn stop_live(state: State<'_, AppState>, id: String) -> Result<(), UiError> {
    state.unwatch_live(id.parse().map_err(text)?);
    Ok(())
}

// ---------------------------------------------------------------------------------------------------------------------
// Trees and teams

/// An execution and everything it started, nearest first (the execution itself comes first).
#[tauri::command]
pub async fn run_tree(state: State<'_, AppState>, id: String) -> Result<Vec<Execution>, UiError> {
    let services = services(&state)?;
    services.engine.tree(&services.tenant, id.parse::<ExecutionId>().map_err(text)?).await.map_err(text)
}

/// The notes the runs of this run's tree share.
#[tauri::command]
pub async fn tree_notes(state: State<'_, AppState>, id: String) -> Result<Vec<ranzip_core::TreeNote>, UiError> {
    use ranzip_core::ScratchStore;
    let services = services(&state)?;
    let id: ExecutionId = id.parse().map_err(text)?;
    let run = services.engine.get(&services.tenant, id).await.map_err(text)?;
    services.runs.tree_notes(&services.tenant, run.root.unwrap_or(run.id)).await.map_err(text)
}

/// The approvals that wait for a person anywhere below an execution, with the execution that asked.
#[tauri::command]
pub async fn tree_approvals(state: State<'_, AppState>, id: String) -> Result<Vec<ranzip_core::TreeApproval>, UiError> {
    let services = services(&state)?;
    services.engine.pending_in_tree(&services.tenant, id.parse::<ExecutionId>().map_err(text)?).await.map_err(text)
}

/// How many sub-runs each of these executions started, so the list can say "3 sub-runs".
#[tauri::command]
pub async fn sub_run_counts(
    state: State<'_, AppState>,
    ids: Vec<String>,
) -> Result<std::collections::HashMap<String, usize>, UiError> {
    let services = services(&state)?;
    let mut out = std::collections::HashMap::new();
    for id in ids.iter().take(200) {
        let parsed: ExecutionId = id.parse().map_err(text)?;
        let filter = ListFilter { parent: Some(parsed), limit: 1_000, ..ListFilter::default() };
        let n = services.engine.list(&services.tenant, &filter).await.map_err(text)?.len();
        if n > 0 {
            out.insert(id.clone(), n);
        }
    }
    Ok(out)
}

/// A team with the agents it names, as the screens show it.
#[derive(Serialize)]
pub struct TeamView {
    team: ranzip_core::Team,
    lead: Option<AgentCard>,
    members: Vec<AgentCard>,
    missing: Vec<String>,
}

impl From<ranzip_hub::teams::TeamCard> for TeamView {
    fn from(c: ranzip_hub::teams::TeamCard) -> Self {
        TeamView { team: c.team, lead: c.lead, members: c.members, missing: c.missing }
    }
}

#[tauri::command]
pub async fn teams_list(state: State<'_, AppState>) -> Result<Vec<TeamView>, UiError> {
    Ok(services(&state)?.hub.teams().await.map_err(text)?.into_iter().map(Into::into).collect())
}

/// What the team editor sends.
#[derive(Deserialize)]
pub struct SaveTeam {
    slug: String,
    name: String,
    #[serde(default)]
    description: String,
    #[serde(default)]
    emoji: Option<String>,
    #[serde(default)]
    color: Option<String>,
    #[serde(default)]
    image: Option<String>,
    lead: String,
    #[serde(default)]
    members: Vec<String>,
}

#[tauri::command]
pub async fn team_save(state: State<'_, AppState>, team: SaveTeam) -> Result<TeamView, UiError> {
    let services = services(&state)?;
    let slug = |s: &str| {
        ranzip_core::AgentSlug::new(s)
            .map_err(|_| text(ranzip_hub::HubError::coded("agent.slug_invalid", [("value", s.to_string())])))
    };
    let mut avatar = ranzip_core::Avatar::default();
    if let Some(emoji) = team.emoji.filter(|e| !e.trim().is_empty()) {
        avatar.emoji = emoji;
    }
    if let Some(color) = team.color.filter(|c| !c.trim().is_empty()) {
        avatar.color = color;
    }
    avatar.image = team.image.filter(|hash| !hash.is_empty());
    let record = ranzip_core::Team {
        tenant: services.tenant.clone(),
        slug: slug(&team.slug)?,
        name: team.name,
        description: team.description,
        avatar,
        lead: slug(&team.lead)?,
        members: team.members.iter().map(|m| slug(m)).collect::<Result<_, _>>()?,
        updated_at: ranzip_core::Timestamp(0),
        version: 1,
    };
    services.hub.save_team(record).await.map(Into::into).map_err(text)
}

#[tauri::command]
pub async fn team_versions(state: State<'_, AppState>, slug: String) -> Result<Vec<ranzip_core::TeamVersion>, UiError> {
    services(&state)?.hub.team_history(&slug).await.map_err(text)
}

#[tauri::command]
pub async fn team_export(state: State<'_, AppState>, slug: String, version: Option<u32>) -> Result<String, UiError> {
    services(&state)?.hub.export_team(&slug, version).await.map_err(text)
}

#[tauri::command]
pub async fn team_rollback(state: State<'_, AppState>, slug: String, version: u32) -> Result<TeamView, UiError> {
    services(&state)?.hub.rollback_team(&slug, version).await.map(Into::into).map_err(text)
}

#[tauri::command]
pub async fn team_import(
    state: State<'_, AppState>,
    file: String,
    rename: Option<String>,
    accept_wider: Option<bool>,
) -> Result<TeamView, UiError> {
    let rename = rename.filter(|r| !r.trim().is_empty());
    services(&state)?
        .hub
        .import_team(&file, rename.as_deref(), Some("imported".into()), accept_wider.unwrap_or(false))
        .await
        .map(Into::into)
        .map_err(text)
}

#[tauri::command]
pub async fn team_remove(state: State<'_, AppState>, slug: String) -> Result<(), UiError> {
    services(&state)?.hub.remove_team(&slug).await.map_err(text)
}

/// A starter team, as the gallery offers it.
#[derive(Serialize)]
pub struct TeamTemplateView {
    id: String,
    name: String,
    description: String,
    emoji: String,
    color: String,
    lead: String,
    members: Vec<String>,
    installed: bool,
}

#[tauri::command]
pub async fn team_templates(state: State<'_, AppState>) -> Result<Vec<TeamTemplateView>, UiError> {
    Ok(services(&state)?
        .hub
        .team_templates()
        .await
        .map_err(text)?
        .into_iter()
        .map(|t| TeamTemplateView {
            id: t.id,
            name: t.name,
            description: t.description,
            emoji: t.emoji,
            color: t.color,
            lead: t.lead,
            members: t.members,
            installed: t.installed,
        })
        .collect())
}

#[tauri::command]
pub async fn team_add_template(
    state: State<'_, AppState>,
    id: String,
    words: Option<TemplateWords>,
    agents: Option<BTreeMap<String, TemplateWords>>,
) -> Result<String, UiError> {
    let (words, agents) = (words.unwrap_or_default(), agents.unwrap_or_default());
    let hub = &services(&state)?.hub;
    hub.add_team_template_as(&id, &words, &agents).await.map(|done| done.team.slug.to_string()).map_err(text)
}

// ---------------------------------------------------------------------------------------------------------------------
// Links

/// Open an address in the person's browser. Only web and mail addresses.
#[tauri::command]
pub fn open_external(url: String) -> Result<(), UiError> {
    let lower = url.to_ascii_lowercase();
    let ok = (lower.starts_with("https://") || lower.starts_with("http://") || lower.starts_with("mailto:"))
        && !url.chars().any(|c| c.is_control() || c.is_whitespace());
    if !ok {
        return Err("Only web and mail addresses can be opened.".into());
    }
    let mut command = if cfg!(target_os = "macos") {
        let mut c = std::process::Command::new("open");
        c.arg(&url);
        c
    } else if cfg!(windows) {
        let mut c = std::process::Command::new("rundll32");
        c.arg("url.dll,FileProtocolHandler").arg(&url);
        c
    } else {
        let mut c = std::process::Command::new("xdg-open");
        c.arg(&url);
        c
    };
    command.spawn().map(|_| ()).map_err(|e| UiError::message(format!("The browser could not be opened: {e}")))
}
