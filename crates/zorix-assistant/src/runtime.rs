//! Putting the assistant together for a program that owns the data folder: the command line and the desktop app.

use std::path::Path;
use std::sync::Arc;

use zorix_agents::ModelResolver;
use zorix_core::{
    Execution, ExecutionEngine, ExecutionState, MemoryStore, Result, SettingsCell, SystemClock, TenantId,
};
use zorix_hub::Hub;
use zorix_projects::ProjectService;
use zorix_providers::{ProvidersConfig, SecretStore, config_path, provider_statuses};
use zorix_runtime::Engine;
use zorix_store::{SqlitePlanStore, database_path};
use zorix_workflows::Workflows;
use zorix_workforce::WorkforceService;

use crate::assistant::{Ask, register};
use crate::executor::Executor;
use crate::tools::{Platform, ProviderList};

/// The services of the program the assistant is a part of.
pub struct Parts<'a> {
    /// The data folder.
    pub home: &'a Path,
    /// The owner.
    pub tenant: TenantId,
    /// Agents, teams, servers, connections and the tool registry.
    pub hub: Arc<Hub>,
    /// Runs.
    pub engine: Engine,
    /// Projects and tasks.
    pub projects: Arc<ProjectService>,
    /// Workers.
    pub workforce: Arc<WorkforceService>,
    /// The work agents do in rounds, inside an envelope.
    pub work: Arc<zorix_work::WorkService>,
    /// Workflows.
    pub workflows: &'a Workflows,
    /// Which models can answer.
    pub resolver: Arc<dyn ModelResolver>,
    /// Where the keys of providers are, to say which are set. No value is read.
    pub secrets: Arc<dyn SecretStore>,
    /// Memory.
    pub memory: Arc<dyn MemoryStore>,
    /// The settings now.
    pub settings: SettingsCell,
}

/// The assistant of a running program.
pub struct Assistant {
    /// What it reads.
    pub platform: Arc<Platform>,
    /// What applies the plans a person approved.
    pub executor: Arc<Executor>,
    engine: Engine,
    settings: SettingsCell,
}

/// Register its tools and get it ready. Plans that were being applied when a program stopped are taken up only when the
/// owner calls [`Executor::recover`].
pub fn open(parts: Parts<'_>) -> Result<Assistant> {
    let plans = SqlitePlanStore::open(&database_path(parts.home))?;
    let providers: ProviderList = {
        let path = config_path(parts.home);
        let secrets = parts.secrets;
        Arc::new(move || ProvidersConfig::load(&path).map(|config| provider_statuses(&config, &secrets)))
    };
    let executions: Arc<dyn ExecutionEngine> = Arc::new(parts.engine.clone());
    let platform = Arc::new(Platform {
        tenant: parts.tenant,
        hub: parts.hub,
        projects: parts.projects,
        workflows: parts.workflows.service.clone(),
        workforce: parts.workforce,
        work: parts.work,
        executions,
        plans: Arc::new(plans),
        providers,
        resolver: parts.resolver,
        clock: Arc::new(SystemClock),
    });
    register(&platform)?;
    let executor = Arc::new(Executor::new(platform.clone(), parts.memory, parts.workflows.engine.clone()));
    Ok(Assistant { platform, executor, engine: parts.engine, settings: parts.settings })
}

impl Assistant {
    /// The model it would answer with now, or why it cannot answer.
    pub fn ready(&self) -> Result<String> {
        self.platform.ready(&self.settings.get().assistant)
    }

    /// Ask a question: make the run that answers it and start it. Asked again with the same key, the run that was made
    /// the first time is returned as it is.
    pub async fn ask(&self, ask: Ask) -> Result<Execution> {
        let new = self.platform.prepare_ask(&self.settings.get().assistant, ask)?;
        let run = self.engine.create(new).await?;
        if run.state != ExecutionState::Created {
            return Ok(run);
        }
        self.engine.start(&self.platform.tenant, run.id).await
    }
}
