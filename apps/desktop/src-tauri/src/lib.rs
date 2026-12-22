//! Tauri shell: starts the engine and exposes it to the interface as commands. It holds no rules of its own.

mod agent_commands;
mod app_settings_commands;
mod ask_commands;
mod assistant_commands;
mod attachment_commands;
mod commands;
mod integration_commands;
mod knowledge_commands;
mod language;
mod memory_commands;
mod ocr_commands;
mod preview;
mod project_commands;
mod provider_commands;
mod settings;
mod state;
mod ui_error;
mod work_commands;
mod workflow_commands;
mod workforce_commands;

use tauri::{Manager, RunEvent};

use crate::state::AppState;

pub fn run() {
    ranzip_hub::telemetry::init_tracing("info", false);

    let app = tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        // The screens a new system's team drew, shown in a sandboxed frame that runs nothing (ADR-0106).
        .register_asynchronous_uri_scheme_protocol(preview::SCHEME, preview::handle)
        .setup(|app| {
            // The engine starts workers on the async runtime, so it must be created inside it.
            let state = tauri::async_runtime::block_on(AppState::start());
            app.manage(state);
            if let Ok(services) = app.state::<AppState>().services_arc() {
                crate::integration_commands::forward_status(app.handle().clone(), services.hub.manager.clone());
                let watching = services.asks_changed.lock().take();
                crate::ask_commands::forward_asks(app.handle().clone(), &services.engine, watching);
            }
            // Folders marked "check at start" are brought up to date in the background.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move { crate::knowledge_commands::sync_at_start(handle).await });
            // Folders set to be watched are, from now on.
            let handle = app.handle().clone();
            tauri::async_runtime::spawn(async move { crate::knowledge_commands::start_watches(handle).await });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            language::app_language_set,
            ask_commands::server_asks,
            commands::git_preview,
            ask_commands::server_ask_answer,
            project_commands::projects_overview,
            project_commands::project_create,
            project_commands::project_update,
            project_commands::project_set_lanes,
            project_commands::project_export,
            project_commands::project_import_preview,
            project_commands::project_import,
            project_commands::project_remove,
            project_commands::project_board,
            project_commands::project_ask,
            project_commands::project_history,
            project_commands::task_add,
            project_commands::task_update,
            project_commands::task_move,
            project_commands::task_restart,
            project_commands::task_remove,
            project_commands::task_detail,
            project_commands::task_comment,
            project_commands::task_link,
            project_commands::task_deliver,
            project_commands::tasks_needing_you,
            project_commands::tasks_index,
            workforce_commands::workforce_overview,
            workforce_commands::worker_detail,
            workforce_commands::worker_hire,
            workforce_commands::worker_edit,
            workforce_commands::worker_move,
            workforce_commands::org_export,
            workforce_commands::org_import_preview,
            workforce_commands::org_import,
            workforce_commands::worker_fire,
            workforce_commands::workforce_settings_save,
            workforce_commands::workforce_allocation_save,
            workforce_commands::workforce_activity,
            workforce_commands::workforce_notices,
            workforce_commands::workforce_mark_seen,
            workforce_commands::worker_plan,
            workforce_commands::worker_report,
            workforce_commands::usage_report,
            workforce_commands::usage_quality,
            workforce_commands::usage_savings,
            app_settings_commands::app_settings_get,
            app_settings_commands::app_settings_set,
            app_settings_commands::database_copies,
            app_settings_commands::database_copies_delete,
            app_settings_commands::allowance_default,
            app_settings_commands::telemetry_set_header,
            app_settings_commands::retention_preview,
            app_settings_commands::retention_run,
            app_settings_commands::estimate_run,
            attachment_commands::attachments_check,
            attachment_commands::attachment_candidates,
            ocr_commands::ocr_status,
            ocr_commands::ocr_set,
            workflow_commands::workflow_host,
            workflow_commands::workflow_settings_set,
            workflow_commands::workflows_overview,
            workflow_commands::workflow_detail,
            workflow_commands::workflow_create,
            workflow_commands::workflow_save,
            workflow_commands::workflow_publish,
            workflow_commands::workflow_rollback,
            workflow_commands::workflow_set_enabled,
            workflow_commands::workflow_uses,
            workflow_commands::workflow_remove,
            workflow_commands::workflow_run_delete,
            workflow_commands::workflow_export,
            workflow_commands::workflow_import,
            workflow_commands::workflow_templates,
            workflow_commands::workflow_add_template,
            workflow_commands::workflow_diff,
            workflow_commands::workflow_outline,
            workflow_commands::workflow_start,
            workflow_commands::workflow_runs,
            workflow_commands::workflow_run,
            workflow_commands::workflow_cancel,
            workflow_commands::workflow_waits,
            workflow_commands::workflow_decide,
            workflow_commands::workflow_step_history,
            workflow_commands::workflow_webhook,
            commands::app_info,
            commands::app_ready,
            commands::list_tools,
            commands::list_runs,
            commands::run_index,
            commands::spend_since,
            commands::team_runs,
            commands::replay_run,
            commands::run_detail,
            commands::start_run,
            commands::watch_run,
            commands::stop_watch,
            commands::decide_run,
            commands::cancel_run,
            commands::delete_runs,
            commands::delete_finished_runs,
            commands::pause_run,
            commands::resume_run,
            commands::list_providers,
            commands::set_provider_key,
            commands::remove_provider_key,
            commands::test_provider,
            commands::list_models,
            provider_commands::search_services,
            provider_commands::list_accounts,
            provider_commands::use_account,
            provider_commands::rename_account,
            provider_commands::remove_account,
            provider_commands::revoke_account_command,
            provider_commands::connect_provider,
            provider_commands::set_provider_enabled,
            provider_commands::set_model_enabled,
            provider_commands::set_local_only,
            provider_commands::list_provider_models,
            provider_commands::detect_local,
            provider_commands::add_local,
            provider_commands::check_catalogue,
            provider_commands::apply_catalogue,
            provider_commands::reload_providers,
            provider_commands::provider_removal,
            provider_commands::remove_provider,
            provider_commands::removed_providers,
            provider_commands::restore_provider,
            integration_commands::mcp_list,
            integration_commands::mcp_server,
            integration_commands::mcp_catalog,
            integration_commands::mcp_add,
            integration_commands::mcp_set_enabled,
            integration_commands::mcp_remove,
            integration_commands::mcp_restart,
            integration_commands::mcp_refresh,
            integration_commands::mcp_review,
            integration_commands::mcp_set_sandbox,
            integration_commands::mcp_approve_all,
            integration_commands::mcp_trust,
            integration_commands::mcp_login,
            integration_commands::mcp_login_cancel,
            integration_commands::mcp_logout,
            integration_commands::mcp_import_preview,
            integration_commands::mcp_import_apply,
            integration_commands::connections_list,
            integration_commands::connection_add,
            integration_commands::connection_sign_in_info,
            integration_commands::connection_sign_in,
            integration_commands::connection_sign_in_open,
            integration_commands::connection_sign_in_cancel,
            integration_commands::connection_test,
            integration_commands::connection_remove,
            integration_commands::sandbox_status,
            integration_commands::sandbox_install_python,
            agent_commands::agents_list,
            agent_commands::agent_get,
            agent_commands::agent_save,
            agent_commands::agent_blank,
            agent_commands::agent_draft,
            agent_commands::agent_create,
            agent_commands::agent_duplicate,
            agent_commands::picture_put,
            agent_commands::picture_get,
            agent_commands::agent_access_options,
            agent_commands::agent_access_review,
            agent_commands::agent_access_check,
            agent_commands::agent_import,
            agent_commands::agent_export,
            agent_commands::agent_versions,
            agent_commands::agent_diff,
            agent_commands::agent_rollback,
            agent_commands::agent_archive,
            agent_commands::agent_uses,
            agent_commands::agent_remove,
            agent_commands::agent_templates,
            agent_commands::agent_add_template,
            agent_commands::skills_list,
            agent_commands::skill_import,
            agent_commands::skill_packages,
            agent_commands::skill_approve,
            agent_commands::skill_remove,
            agent_commands::skill_file,
            agent_commands::eval_cases,
            agent_commands::eval_put_case,
            agent_commands::eval_remove_case,
            agent_commands::eval_runs,
            agent_commands::eval_collect,
            agent_commands::eval_delete,
            agent_commands::eval_running,
            agent_commands::eval_start,
            agent_commands::eval_cancel,
            agent_commands::eval_compare,
            agent_commands::agent_ask,
            agent_commands::agent_threads,
            agent_commands::conversation_rename,
            agent_commands::conversations_delete,
            agent_commands::thread_runs,
            assistant_commands::assistant_ask,
            assistant_commands::assistant_conversations,
            work_commands::works,
            work_commands::work_get,
            work_commands::work_events,
            work_commands::work_pause,
            work_commands::work_stop,
            work_commands::work_continue,
            work_commands::work_answer,
            work_commands::work_extend,
            work_commands::work_review,
            work_commands::work_start_build,
            work_commands::work_revise,
            work_commands::work_replan,
            work_commands::work_replan_approve,
            work_commands::work_replan_drop,
            work_commands::work_discard,
            work_commands::work_changes,
            work_commands::work_patch,
            work_commands::work_proofs,
            work_commands::work_run_proofs,
            work_commands::work_accept_criterion,
            work_commands::work_accept_file,
            work_commands::work_proof_picture,
            work_commands::work_deliver,
            work_commands::work_outbox,
            work_commands::work_finish,
            work_commands::work_outbox_discard,
            work_commands::work_outbox_settle,
            work_commands::work_undo_delivery,
            assistant_commands::assistant_conversation_rename,
            assistant_commands::assistant_conversation_delete,
            assistant_commands::assistant_ready,
            assistant_commands::assistant_thread,
            assistant_commands::plans,
            assistant_commands::plan_get,
            assistant_commands::plan_decide,
            assistant_commands::plan_step_decide,
            assistant_commands::plan_stop,
            agent_commands::watch_live,
            agent_commands::stop_live,
            agent_commands::open_external,
            agent_commands::run_tree,
            agent_commands::tree_notes,
            agent_commands::tree_approvals,
            agent_commands::sub_run_counts,
            agent_commands::teams_list,
            agent_commands::team_save,
            agent_commands::team_remove,
            agent_commands::team_versions,
            agent_commands::team_export,
            agent_commands::team_rollback,
            agent_commands::team_import,
            agent_commands::team_templates,
            agent_commands::team_add_template,
            memory_commands::list_memory,
            memory_commands::add_memory,
            memory_commands::update_memory,
            memory_commands::memory_usage,
            memory_commands::forget_memory,
            memory_commands::memory_graph,
            memory_commands::waiting_memory,
            memory_commands::review_memory,
            memory_commands::undo_learned,
            memory_commands::forget_learned,
            memory_commands::learning_summary,
            memory_commands::forget_work,
            memory_commands::run_context,
            knowledge_commands::list_roots,
            knowledge_commands::add_root,
            knowledge_commands::sync_root,
            knowledge_commands::cancel_sync,
            knowledge_commands::remove_root,
            knowledge_commands::set_root_watch,
            knowledge_commands::root_files,
            knowledge_commands::try_query,
            knowledge_commands::embeddings_info,
            knowledge_commands::embedding_models,
            knowledge_commands::set_embeddings,
            knowledge_commands::embeddings_off,
            knowledge_commands::test_embeddings,
            knowledge_commands::reembed,
            knowledge_commands::reembedding,
        ])
        .build(tauri::generate_context!())
        .expect("error while building the Ranzip app");

    app.run(|handle, event| {
        if let RunEvent::ExitRequested { .. } = event
            && let Some(state) = handle.try_state::<AppState>()
        {
            // Leave work in its last checkpoint; it continues the next time Ranzip starts.
            tauri::async_runtime::block_on(state.shutdown());
        }
        // The applications and browsers of the works are process groups of their own: end them whichever way the app ends.
        if matches!(event, RunEvent::ExitRequested { .. } | RunEvent::Exit) {
            tauri::async_runtime::block_on(ranzip_hub::stop_work_programs());
        }
    });
}
