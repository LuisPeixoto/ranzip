//! Deleting runs a person chose (ADR-0086), the same way from the app and the command line.

use ranzip_core::{ExecutionEngine, ExecutionId, TenantId};

/// What the run's record says when it was stopped to be deleted.
const STOPPED: &str = "Stopped by a person who was deleting it.";

/// Cancel whatever of `ids` is still going, so it can be deleted. Only runs somebody asked for are stopped (a sub-run is deleted with
/// the run at its top), and one that cannot be cancelled is left for the deletion to report as still going.
pub async fn stop_runs(engine: &dyn ExecutionEngine, tenant: &TenantId, ids: &[ExecutionId]) {
    for id in ids {
        let Ok(run) = engine.get(tenant, *id).await else { continue };
        if run.parent.is_none()
            && !run.state.is_terminal()
            && let Err(error) = engine.cancel(tenant, *id, Some(STOPPED.to_string())).await
        {
            tracing::warn!(execution = %id, %error, "a run could not be stopped to be deleted");
        }
    }
}
