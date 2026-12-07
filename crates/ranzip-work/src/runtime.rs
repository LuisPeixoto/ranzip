//! Putting the pieces together for a program that owns the data folder: the command line, `ranzip serve` and the desktop app.

use std::path::Path;
use std::sync::Arc;

use ranzip_agents::ModelResolver;
use ranzip_core::{ExecutionEngine, Result, SystemClock, TenantId, ToolRegistry};
use ranzip_hub::Hub;
use ranzip_runtime::Engine;
use ranzip_store::{SqliteWorkStore, database_path};

use crate::service::WorkService;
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
    for tool in work_tools(Arc::downgrade(&service)) {
        hub.registry.replace(tool)?;
    }
    Ok(service)
}

/// The ticker that keeps rounds moving, for the workflow host.
pub fn ticker(service: &Arc<WorkService>) -> Arc<WorkTicker> {
    Arc::new(WorkTicker::new(service.clone()))
}
