//! Putting the pieces together for a program that owns the data folder: the command line, `ranzip serve` and the desktop app.

use std::path::Path;
use std::sync::Arc;

use ranzip_agents::ModelResolver;
use ranzip_core::{ExecutionEngine, Result, SystemClock, TenantId, ToolRegistry};
use ranzip_hub::Hub;
use ranzip_runtime::Engine;
use ranzip_store::{SqliteOutboxStore, SqliteWorkStore, database_path};

use crate::service::WorkService;
use crate::service::plan_gate::PlanKeeper;
use crate::tools::{WorkTicker, work_tools};

/// What a program needs to run work: the service, with the coordinator's tools registered for the runs that hold the right to them.
pub fn open(
    home: &Path,
    tenant: TenantId,
    hub: Arc<Hub>,
    engine: Engine,
    resolver: Arc<dyn ModelResolver>,
) -> Result<Arc<WorkService>> {
    let store = Arc::new(SqliteWorkStore::open(&database_path(home))?);
    let executions: Arc<dyn ExecutionEngine> = Arc::new(engine);
    let service = Arc::new(WorkService::new(store, executions, resolver, tenant, Arc::new(SystemClock), home));
    service.set_agents(Some(hub.agents.clone()));
    *hub.plan_gate.write() = Some(Arc::new(PlanKeeper(Arc::downgrade(&service))));
    for tool in work_tools(Arc::downgrade(&service))
        .into_iter()
        .chain(crate::review_tools::review_tools(Arc::downgrade(&service)))
    {
        hub.registry.replace(tool)?;
    }
    Ok(service)
}

/// The ticker that keeps rounds moving, for the workflow host.
pub fn ticker(service: &Arc<WorkService>) -> Arc<WorkTicker> {
    Arc::new(WorkTicker::new(service.clone()))
}

/// The store of what waits to be sent (ADR-0103). Give it to the engine (`EngineBuilder::outbox`) when it is built, so a call that
/// would leave the computer is kept, and to the service ([`attach_outbox`]) so a person can send it.
pub fn outbox(home: &Path) -> Result<Arc<SqliteOutboxStore>> {
    Ok(Arc::new(SqliteOutboxStore::open(&database_path(home))?))
}

/// Let a person send what the work kept: through the tools of the program, held to the standing refusals of the default policy.
pub fn attach_outbox(service: &WorkService, store: Arc<SqliteOutboxStore>, hub: &Hub, tenant: TenantId) {
    let runner = crate::outbox::RegistryRunner::new(
        hub.registry.clone() as Arc<dyn ToolRegistry>,
        Arc::new(ranzip_runtime::DefaultPolicy::default()),
        tenant,
    );
    service.set_outbox(Some(store), Some(Arc::new(runner)));
}
