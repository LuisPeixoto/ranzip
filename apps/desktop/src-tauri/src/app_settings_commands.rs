//! The settings of the program that are kept in the database: long conversations, how long runs are kept, telemetry and scanned pages.
//! A change is saved and takes effect at once, because the parts that act on it read the same cell.

use ranzip_core::{AppSettings, Clock, RetentionMode, RetentionReport, RetentionSettings, SettingsStore, SystemClock};
use tauri::State;

use crate::state::AppState;
use crate::ui_error::{UiError, ui};

/// The settings now.
#[tauri::command]
pub async fn app_settings_get(state: State<'_, AppState>) -> Result<AppSettings, UiError> {
    Ok(state.services()?.app_settings.get())
}

/// A copy of the database made before an upgrade.
#[derive(serde::Serialize)]
pub struct DatabaseCopy {
    path: String,
    schema: u32,
    bytes: u64,
    /// Seconds since 1970.
    made_at: u64,
}

/// The copies kept, newest first. Read from the data folder, so they can be seen even when the engine did not start.
#[tauri::command]
pub fn database_copies(state: State<'_, AppState>) -> Result<Vec<DatabaseCopy>, UiError> {
    let copies = ranzip_store::schema_copies(&ranzip_store::database_path(&state.home))
        .map_err(|e| UiError::message(e.to_string()))?;
    Ok(copies
        .into_iter()
        .map(|c| DatabaseCopy {
            path: c.path.display().to_string(),
            schema: c.schema,
            bytes: c.bytes,
            made_at: c.made_at,
        })
        .collect())
}

/// Delete every copy. Only the window calls this, after a person confirmed it.
#[tauri::command]
pub fn database_copies_delete(state: State<'_, AppState>) -> Result<usize, UiError> {
    ranzip_store::remove_schema_copies(&ranzip_store::database_path(&state.home))
        .map_err(|e| UiError::message(e.to_string()))
}

/// The ceiling a person starts from: what a work may ask for without a larger one being set (ADR-0103).
#[tauri::command]
pub fn allowance_default() -> ranzip_core::Allowance {
    ranzip_core::Allowance::default()
}

/// Save new settings. Refused, with a sentence that says what to change, when a value makes no sense; nothing is saved then.
#[tauri::command]
pub async fn app_settings_set(state: State<'_, AppState>, settings: AppSettings) -> Result<AppSettings, UiError> {
    let services = state.services()?;
    // Reading scans changes only through `ocr_set`, which downloads and loads the models first: the switch is never on without them.
    let mut settings = settings;
    settings.knowledge.ocr = services.app_settings.get().knowledge.ocr;
    settings.validate().map_err(ui)?;
    apply_telemetry(services, &settings).await?;
    services.settings.put_settings(&services.tenant, &settings).await.map_err(ui)?;
    services.app_settings.set(settings.clone());
    Ok(settings)
}

/// Start, change or stop the export of spans to match `settings`. A bad address is refused here, before anything is saved.
async fn apply_telemetry(services: &crate::state::Services, settings: &AppSettings) -> Result<(), UiError> {
    let Some(switch) = ranzip_hub::telemetry::switch() else { return Ok(()) };
    let header = match &settings.telemetry.header {
        Some(name) => {
            ranzip_providers::secrets::get_async(services.secrets.clone(), ranzip_hub::telemetry::HEADER_SECRET.into())
                .await
                .ok()
                .flatten()
                .map(|value| (name.clone(), value.expose().to_string()))
        }
        None => None,
    };
    switch.apply(settings.telemetry.endpoint.as_deref(), header).await.map_err(|e| UiError::message(e.to_string()))
}

/// Set (or, with no value, clear) the header the collector needs. The name is a setting; the value goes to the system keychain and is never
/// returned or shown again.
#[tauri::command]
pub async fn telemetry_set_header(
    state: State<'_, AppState>,
    name: Option<String>,
    value: Option<String>,
) -> Result<AppSettings, UiError> {
    let services = state.services()?;
    let mut settings = services.app_settings.get();
    let secrets = services.secrets.clone();
    match (
        name.as_deref().map(str::trim).filter(|n| !n.is_empty()),
        value.as_deref().map(str::trim).filter(|v| !v.is_empty()),
    ) {
        (Some(name), Some(value)) => {
            ranzip_hub::telemetry::check_header(name, value).map_err(|e| UiError::message(e.to_string()))?;
            let secret = ranzip_core::Secret::new(value);
            let store = secrets.clone();
            tokio::task::spawn_blocking(move || store.set(ranzip_hub::telemetry::HEADER_SECRET, &secret))
                .await
                .map_err(|e| UiError::message(e.to_string()))?
                .map_err(|e| UiError::message(format!("The value could not be kept in {}: {e}", secrets.describe())))?;
            settings.telemetry.header = Some(name.to_string());
        }
        _ => {
            let store = secrets.clone();
            let _ = tokio::task::spawn_blocking(move || store.remove(ranzip_hub::telemetry::HEADER_SECRET)).await;
            settings.telemetry.header = None;
        }
    }
    settings.validate().map_err(ui)?;
    apply_telemetry(services, &settings).await?;
    services.settings.put_settings(&services.tenant, &settings).await.map_err(ui)?;
    services.app_settings.set(settings.clone());
    Ok(settings)
}

/// What a pass of retention would do with these values, without changing anything. The form asks with what it shows, before it is saved.
#[tauri::command]
pub async fn retention_preview(
    state: State<'_, AppState>,
    days: u32,
    mode: RetentionMode,
) -> Result<RetentionReport, UiError> {
    let services = state.services()?;
    let settings = AppSettings { retention: RetentionSettings { days: Some(days), mode }, ..AppSettings::default() };
    settings.validate().map_err(ui)?;
    let report = services.retention.pass(&services.tenant, &settings, SystemClock.now(), true).await.map_err(ui)?;
    Ok(report.unwrap_or_default())
}

/// Do a pass now, with the saved settings. Nothing happens when retention is off.
#[tauri::command]
pub async fn retention_run(state: State<'_, AppState>) -> Result<RetentionReport, UiError> {
    let services = state.services()?;
    let settings = services.app_settings.get();
    let report = services.retention.pass(&services.tenant, &settings, SystemClock.now(), false).await.map_err(ui)?;
    Ok(report.unwrap_or_default())
}

/// What a run would probably cost and how long it would take, from what similar runs took. Starts nothing.
#[tauri::command]
pub async fn estimate_run(
    state: State<'_, AppState>,
    prompt_chars: usize,
    attached_chars: usize,
    model: Option<String>,
    agent: Option<String>,
) -> Result<ranzip_core::RunEstimate, UiError> {
    use ranzip_core::{AgentSlug, AgentStore, StepPhase};
    let services = state.services()?;
    let agent_id = match agent.as_deref().map(str::trim).filter(|a| !a.is_empty()) {
        Some(slug) => {
            let slug = AgentSlug::new(slug).map_err(ui)?;
            let found = services.hub.agents.agent_by_slug(&services.tenant, &slug).await.map_err(ui)?;
            found.map(|agent| agent.id)
        }
        None => None,
    };
    let model = match (model.as_deref().map(str::trim).filter(|m| !m.is_empty()), agent_id) {
        (Some(chosen), _) => Some(chosen.to_string()),
        (None, Some(_)) => None,
        (None, None) if services.router.resolve("default", StepPhase::Start).is_ok() => Some("default".to_string()),
        (None, None) => Some("demo".to_string()),
    };
    let planned =
        ranzip_hub::estimate::Planned { agent: agent_id, model: model.as_deref(), prompt_chars, attached_chars };
    ranzip_hub::estimate::estimate(&services.runs, &services.router, &services.tenant, &planned)
        .await
        .map_err(|e| UiError::message(e.to_string()))
}
