//! The workforce: the screens' commands. They hold no rules; the rules are in `ranzip-workforce` (ADR-0038, ADR-0039).

use ranzip_core::{AgentSlug, OrgReport, OrgSettings, Worker};
use ranzip_workforce::import::OrgPreview;
use ranzip_workforce::reports::{QualityRow, SavingsReport, UsageReport};
use ranzip_workforce::{ActivityLine, NewWorker, Notice, Overview, SettingsFields, WorkerDetail, WorkerFields};
use tauri::State;

use crate::state::AppState;
use crate::ui_error::{IntoUi, UiError};

fn text(error: impl IntoUi) -> UiError {
    error.into_ui()
}

fn slug(value: &str) -> Result<AgentSlug, UiError> {
    AgentSlug::new(value.trim()).map_err(text)
}

/// The organisation: workers with their figures, and the numbers above the chart.
#[tauri::command]
pub async fn workforce_overview(state: State<'_, AppState>) -> Result<Overview, UiError> {
    state.services()?.workforce.overview().await.map_err(text)
}

/// One worker's page.
#[tauri::command]
pub async fn worker_detail(state: State<'_, AppState>, agent: String) -> Result<WorkerDetail, UiError> {
    state.services()?.workforce.detail(&slug(&agent)?).await.map_err(text)
}

#[tauri::command]
pub async fn org_export(state: State<'_, AppState>) -> Result<String, UiError> {
    state.services()?.workforce.export_org().await.map_err(text)
}

#[tauri::command]
pub async fn org_import_preview(state: State<'_, AppState>, contents: String) -> Result<OrgPreview, UiError> {
    state.services()?.workforce.preview_org(&contents).await.map_err(text)
}

#[tauri::command]
pub async fn org_import(
    state: State<'_, AppState>,
    contents: String,
    fingerprint: String,
) -> Result<OrgPreview, UiError> {
    state.services()?.workforce.import_org(&contents, &fingerprint, "you").await.map_err(text)
}

#[tauri::command]
pub async fn worker_hire(state: State<'_, AppState>, new: NewWorker) -> Result<Worker, UiError> {
    state.services()?.workforce.hire(new, "you").await.map_err(text)
}

#[tauri::command]
pub async fn worker_edit(state: State<'_, AppState>, agent: String, fields: WorkerFields) -> Result<Worker, UiError> {
    state.services()?.workforce.edit(&slug(&agent)?, fields, "you").await.map_err(text)
}

#[tauri::command]
pub async fn worker_move(state: State<'_, AppState>, agent: String, department: String) -> Result<Worker, UiError> {
    state.services()?.workforce.move_to_department(&slug(&agent)?, &department, "you").await.map_err(text)
}

#[tauri::command]
pub async fn worker_fire(state: State<'_, AppState>, agent: String) -> Result<(), UiError> {
    state.services()?.workforce.fire(&slug(&agent)?, "you").await.map_err(text)
}

#[tauri::command]
pub async fn workforce_settings_save(
    state: State<'_, AppState>,
    fields: SettingsFields,
) -> Result<OrgSettings, UiError> {
    state.services()?.workforce.save_settings(fields, "you").await.map_err(text)
}

/// Change how models are chosen and nothing else, so that a budget or a department changed meanwhile is not put back.
#[tauri::command]
pub async fn workforce_allocation_save(
    state: State<'_, AppState>,
    policy: ranzip_core::AllocationPolicy,
) -> Result<OrgSettings, UiError> {
    state.services()?.workforce.change_allocation(|current| *current = policy, "you").await.map_err(text)
}

/// What the workers did, newest first.
#[tauri::command]
pub async fn workforce_activity(
    state: State<'_, AppState>,
    limit: Option<usize>,
) -> Result<Vec<ActivityLine>, UiError> {
    state.services()?.workforce.activity(limit.unwrap_or(100)).await.map_err(text)
}

/// What is worth a person's eye: plans and reports, proposals, calls that ran without asking and budget warnings.
#[tauri::command]
pub async fn workforce_notices(state: State<'_, AppState>) -> Result<Vec<Notice>, UiError> {
    state.services()?.workforce.notices().await.map_err(text)
}

#[tauri::command]
pub async fn workforce_mark_seen(state: State<'_, AppState>) -> Result<(), UiError> {
    state.services()?.workforce.mark_seen().await.map_err(text)
}

/// Ask a manager to plan the week. The run follows its level and budget.
#[tauri::command]
pub async fn worker_plan(
    state: State<'_, AppState>,
    agent: String,
    prompt: Option<String>,
) -> Result<OrgReport, UiError> {
    state.services()?.workforce.plan_week(&slug(&agent)?, prompt.as_deref()).await.map_err(text)
}

/// Ask a manager for the weekly report.
#[tauri::command]
pub async fn worker_report(
    state: State<'_, AppState>,
    agent: String,
    prompt: Option<String>,
) -> Result<OrgReport, UiError> {
    state.services()?.workforce.write_report(&slug(&agent)?, prompt.as_deref()).await.map_err(text)
}

/// Where the money went, grouped by agent, team, project, work, activity, model or provider, over the last `days` days.
#[tauri::command]
pub async fn usage_report(state: State<'_, AppState>, by: String, days: u32) -> Result<UsageReport, UiError> {
    let by = by.parse::<ranzip_core::UsageBy>().map_err(text)?;
    state.services()?.reports.usage(by, days).await.map_err(text)
}

/// How each model did on each kind of work over the last `days` days.
#[tauri::command]
pub async fn usage_quality(state: State<'_, AppState>, days: u32) -> Result<Vec<QualityRow>, UiError> {
    state.services()?.reports.quality(days).await.map_err(text)
}

/// Where a cheaper class has done as well as the one used, and what moving the work would have saved.
#[tauri::command]
pub async fn usage_savings(state: State<'_, AppState>, days: u32) -> Result<SavingsReport, UiError> {
    state.services()?.reports.savings(days).await.map_err(text)
}
