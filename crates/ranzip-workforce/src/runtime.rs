//! Putting the pieces together for a program that owns the data folder: the command line, `ranzip serve` and the desktop app.

use std::path::Path;
use std::sync::Arc;

use ranzip_agents::ModelResolver;
use ranzip_core::{AgentStore, ExecutionEngine, ExecutionRepository, Result, SystemClock, TenantId, ToolRegistry};
use ranzip_hub::Hub;
use ranzip_projects::ProjectService;
use ranzip_runtime::Engine;
use ranzip_store::{SqliteOrgStore, SqliteProjectStore, SqliteRepository, database_path};
use ranzip_workflows::launcher::HubLauncher;

use crate::service::WorkforceService;
use crate::tools::{WorkforceTicker, org_tools};

/// What a program needs to use the workforce: the service, with `org.team` registered and the project service told to shape the
/// runs it starts.
pub fn open(
    home: &Path,
    tenant: TenantId,
    hub: Arc<Hub>,
    engine: Engine,
    resolver: Arc<dyn ModelResolver>,
    projects: &Arc<ProjectService>,
) -> Result<Arc<WorkforceService>> {
    let path = database_path(home);
    let org = Arc::new(SqliteOrgStore::open(&path)?);
    let project_store = Arc::new(SqliteProjectStore::open(&path)?);
    let agents: Arc<dyn AgentStore> = hub.agents.clone();
    let repository: Arc<dyn ExecutionRepository> = Arc::new(SqliteRepository::open(&path)?);
    let executions: Arc<dyn ExecutionEngine> = Arc::new(engine);
    let launcher = Arc::new(HubLauncher::new(hub.clone(), executions, resolver, tenant.clone()));
    let service = Arc::new(WorkforceService::new(
        org,
        project_store,
        agents,
        repository,
        launcher,
        tenant,
        Arc::new(SystemClock),
    ));
    for tool in org_tools(Arc::downgrade(&service)) {
        hub.registry.replace(tool)?;
    }
    projects.set_shaper(Some(service.clone()));
    Ok(service)
}

/// The ticker that keeps the workforce moving, for the workflow host.
pub fn ticker(service: &Arc<WorkforceService>) -> Arc<WorkforceTicker> {
    Arc::new(WorkforceTicker::new(service.clone()))
}

/// The allocator that chooses the model of delegated work (ADR-0098): it reads the organisation and the ledger of the database at
/// `home` and the models that may be used from `catalog`. Give it to the planner with `AgentPlanner::set_allocator`.
pub fn allocator(
    home: &Path,
    catalog: Arc<dyn ranzip_core::ModelCatalog>,
) -> Result<Arc<crate::allocator::WorkforceAllocator>> {
    let path = database_path(home);
    Ok(Arc::new(crate::allocator::WorkforceAllocator::new(
        Arc::new(SqliteOrgStore::open(&path)?),
        Arc::new(ranzip_store::SqliteLedger::open(&path)?),
        catalog,
        Arc::new(SystemClock),
    )))
}

/// Where the structure of a piece of work comes from when a person gave none: the workers of the database at `home`. Give it to the
/// work service with `WorkService::set_organisation`.
pub fn organisation(home: &Path) -> Result<Arc<crate::organisation::WorkforceOrganisation>> {
    Ok(Arc::new(crate::organisation::WorkforceOrganisation::new(Arc::new(SqliteOrgStore::open(&database_path(home))?))))
}

/// What the ledger of the database at `home` says, read for a person: spend, quality, savings and estimates.
pub fn reports(home: &Path, tenant: ranzip_core::TenantId) -> Result<crate::reports::Reports> {
    Ok(crate::reports::Reports::new(
        Arc::new(ranzip_store::SqliteLedger::open(&database_path(home))?),
        Arc::new(SystemClock),
        tenant,
    ))
}
