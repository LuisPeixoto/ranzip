//! Opening the engine and the store.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use ranzip_core::{Grants, ModelGateway, SettingsCell, StepPhase, TenantId};
use ranzip_hub::Hub;
use ranzip_memory::MemoryStack;
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use ranzip_sim::{DemoModel, ScriptedModel};
use ranzip_store::{
    DataDirLock, SqliteCalibration, SqliteMemoryStore, SqliteRepository, SqliteSettingsStore, database_path,
};
use ranzip_tools::{BuiltinConfig, register_builtin};

use ranzip_providers::{ProvidersConfig, Router, SecretStore, config_path};

use crate::cli::{ModelArgs, ModelChoice};

/// A failure the command line reports to a person, as one sentence.
#[derive(Debug)]
pub struct CliError(pub String);

impl std::fmt::Display for CliError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl From<ranzip_core::Error> for CliError {
    fn from(error: ranzip_core::Error) -> Self {
        CliError(error.to_string())
    }
}

impl From<ranzip_hub::HubError> for CliError {
    fn from(error: ranzip_hub::HubError) -> Self {
        CliError(error.to_string())
    }
}

impl From<ranzip_store::LockError> for CliError {
    fn from(error: ranzip_store::LockError) -> Self {
        CliError(error.to_string())
    }
}

impl From<std::io::Error> for CliError {
    fn from(error: std::io::Error) -> Self {
        CliError(error.to_string())
    }
}

impl From<serde_json::Error> for CliError {
    fn from(error: serde_json::Error) -> Self {
        CliError(error.to_string())
    }
}

/// The data folder: the `--home` option (or `RANZIP_HOME`), else the platform default.
pub fn home_dir(option: Option<PathBuf>) -> PathBuf {
    option.unwrap_or_else(ranzip_store::data_dir)
}

/// An engine, and the lock that keeps other Ranzip programs away from the data folder while it works.
pub struct App {
    /// The engine.
    pub engine: Engine,
    /// Memory: tools, context sources and the recorder.
    pub stack: Arc<MemoryStack>,
    /// Connections: MCP servers, integrations and the sandbox.
    pub hub: Arc<Hub>,
    /// The model reference to record for a new execution.
    pub model: String,
    /// Turns model names into candidates, for agents.
    pub router: Arc<Router>,
    /// Projects and tasks, with their tools registered for the runs that were granted them.
    pub projects: Arc<ranzip_projects::ProjectService>,
    /// Workers, their levels and budgets, and the manager's week. It shapes the runs that tasks start.
    pub workforce: Arc<ranzip_workforce::WorkforceService>,
    /// The work agents do in rounds, inside an envelope a person approved.
    pub work: Arc<ranzip_work::WorkService>,
    /// The settings now, for the jobs that follow them while the program runs.
    pub settings: SettingsCell,
    /// Workflows, for the commands that run them.
    pub workflows: ranzip_workflows::Workflows,
    /// The assistant: its tools, its runs and what applies the plans a person approved.
    pub assistant: ranzip_assistant::runtime::Assistant,
    _lock: DataDirLock,
}

/// The built-in tools in a fresh registry.
pub fn builtin_registry(home: &Path) -> Result<Arc<InMemoryToolRegistry>, CliError> {
    let registry = Arc::new(InMemoryToolRegistry::new());
    register_builtin(&*registry, &BuiltinConfig { notes_file: home.join("notes.json") })?;
    // The notebook the runs of a tree share, kept in the same database as the runs.
    for tool in ranzip_tools::scratch_tools(Arc::new(SqliteRepository::open(&database_path(home))?)) {
        ranzip_core::ToolRegistry::register(&*registry, tool)?;
    }
    Ok(registry)
}

/// The providers configuration of the data folder. A missing file is an empty one.
pub fn load_config(home: &Path) -> Result<ProvidersConfig, CliError> {
    ProvidersConfig::load(&config_path(home)).map_err(CliError)
}

/// The place secrets are kept. `RANZIP_SECRETS=env` leaves the keychain out (servers, CI, tests).
fn keychain() -> Arc<dyn SecretStore> {
    // Debug builds only (so tests can keep secrets across processes without touching a real keychain). A release build has
    // no such switch: secrets go to the keychain.
    #[cfg(debug_assertions)]
    if let Ok(path) = std::env::var("RANZIP_TEST_SECRETS_FILE") {
        return Arc::new(test_store::FileStore(std::path::PathBuf::from(path)));
    }
    if std::env::var("RANZIP_SECRETS").map(|v| v == "env").unwrap_or(false) {
        Arc::new(ranzip_providers::NoKeychain)
    } else {
        Arc::new(ranzip_providers::KeychainStore::new())
    }
}

/// The accounts of the model providers in the data folder.
pub fn connect(home: &Path, config: &ProvidersConfig) -> Result<ranzip_connect::Connect, CliError> {
    ranzip_connect::Connect::standard(&database_path(home), config, keychain()).map_err(|e| CliError(e.to_string()))
}

/// Where keys are found: the active account of the provider, then the key kept under its name, then the environment.
pub fn secrets(home: &Path, config: &ProvidersConfig) -> Result<Arc<dyn SecretStore>, CliError> {
    Ok(connect(home, config)?.secrets())
}

fn sim(choice: Option<&ModelChoice>) -> Result<Arc<dyn ModelGateway>, CliError> {
    Ok(match choice {
        Some(ModelChoice::Script(path)) => {
            let text = std::fs::read_to_string(path)
                .map_err(|e| CliError(format!("Cannot read the script {}: {e}", path.display())))?;
            Arc::new(ScriptedModel::from_json(&text).map_err(CliError)?)
        }
        _ => Arc::new(DemoModel::new()),
    })
}

/// The router for a command: providers from `providers.toml`, keys from the keychain, the simulated models.
pub fn open_router(home: &Path, args: &ModelArgs) -> Result<Arc<Router>, CliError> {
    let config = load_config(home)?;
    let accounts = connect(home, &config)?;
    let router = ranzip_connect::build_router(&config, &accounts, Some(sim(args.model.as_ref())?), args.local_only)
        .map_err(CliError)?;
    Ok(Arc::new(router))
}

/// Lock the data folder, open the store and start an engine on it.
pub fn open_engine(home: &Path, tenant: &TenantId, args: &ModelArgs) -> Result<App, CliError> {
    let router = open_router(home, args)?;
    let model = match &args.model {
        Some(choice) => choice.label(),
        // Nothing asked for: the default when it exists, otherwise the simulated model, as in 0.1.
        None if router.resolve("default", StepPhase::Start).is_ok() => "default".to_string(),
        None => "demo".to_string(),
    };
    let lock = DataDirLock::acquire(home)?;
    let repository = Arc::new(SqliteRepository::open(&database_path(home))?);
    let config = EngineConfig {
        // The lock proves nobody else uses the store, so what a crashed run left behind belongs to nobody.
        sole_owner: true,
        ..EngineConfig::default()
    };
    let database = database_path(home);
    let store = Arc::new(SqliteMemoryStore::open(&database)?);
    let gateway: Arc<dyn ModelGateway> = router.clone();
    let memory: Arc<dyn ranzip_core::MemoryStore> = store.clone();
    let stack = Arc::new(MemoryStack::new(store, repository.clone(), Some(gateway.clone())));
    let registry = builtin_registry(home)?;
    stack.register_tools(&*registry)?;
    let keys = secrets(home, &load_config(home)?)?;
    let hub = Arc::new(Hub::open(home, tenant.clone(), keys.clone(), registry.clone())?);
    hub.register_native_tools()?;
    let calibration = Arc::new(SqliteCalibration::open(&database)?);
    let saved = SqliteSettingsStore::open(&database)?.load(tenant)?;
    if let Some(switch) = ranzip_hub::telemetry::switch()
        && let Err(error) = switch.apply_at_start(&saved.telemetry, &*secrets(home, &load_config(home)?)?)
    {
        eprintln!("ranzip: telemetry is off: {error}");
    }
    let settings = SettingsCell::new(saved);
    let kept_settings = settings.clone();
    let planner = hub.planner(router.clone());
    // What would leave the computer waits here for a person, and never leaves by itself (ADR-0103).
    let outbox = ranzip_work::runtime::outbox(home)?;
    let engine = stack
        .install(
            Engine::builder(repository, gateway)
                .tools(registry)
                .outbox(outbox.clone())
                // A call to a tool of a server that is still connecting waits for it.
                .arrivals(Arc::new(hub.manager.clone()))
                .delegation(planner.clone())
                .calibration(calibration.clone())
                .settings(settings)
                .config(config),
        )
        .build();
    // What was recorded before this version, or while a queue was full, is caught up in the background.
    let background = stack.clone();
    tokio::spawn(async move {
        let _ = background.backfill_operations().await;
    });
    tokio::task::spawn_blocking(move || {
        let _ = calibration.backfill();
    });
    let projects = ranzip_projects::runtime::open(home, tenant.clone(), hub.clone(), engine.clone(), router.clone())?;
    let workforce =
        ranzip_workforce::runtime::open(home, tenant.clone(), hub.clone(), engine.clone(), router.clone(), &projects)?;
    let work = ranzip_work::runtime::open(home, tenant.clone(), hub.clone(), engine.clone(), router.clone())?;
    ranzip_work::runtime::attach_outbox(&work, outbox, &hub, tenant.clone());
    work.set_board(Some(ranzip_projects::runtime::board(&projects)));
    // Delegated work gets the model that is enough for it, within the lists of whoever asked (ADR-0098).
    let allocator = ranzip_workforce::runtime::allocator(home, router.clone())?;
    planner.set_allocator(Some(allocator.clone()));
    workforce.set_allocator(Some(allocator.clone()));
    // The coordinator of a piece of work gets a model that suits planning, and the work an arrangement of its agents (ADR-0097).
    work.set_allocator(Some(allocator));
    work.set_organisation(Some(ranzip_workforce::runtime::organisation(home)?));
    work.set_app_settings(Some(kept_settings.clone()));
    work.set_settings_store(Some(Arc::new(SqliteSettingsStore::open(&database)?)));
    // What work learns waits in memory for a person, and what a person approved is offered to later work.
    work.set_lessons(Arc::new(ranzip_work::MemoryLessons::new(
        memory.clone(),
        tenant.clone(),
        Arc::new(ranzip_core::SystemClock),
    )));
    // A command's `--model` also decides what the runs that tasks and managers start use.
    if args.model.is_some() {
        projects.set_model(Some(model.clone()));
        workforce.set_model(Some(model.clone()));
        work.set_settings(ranzip_work::WorkSettings {
            model: Some(model.clone()),
            ..ranzip_work::WorkSettings::default()
        });
    }
    // After the workforce: every agent run a workflow starts is held to what the workers may do.
    let workflows = ranzip_workflows::Workflows::open(
        home,
        tenant.clone(),
        hub.clone(),
        engine.clone(),
        router.clone(),
        workforce.clone(),
        projects.clone(),
    )?;
    // Registered before anything is resumed, so that a run of the assistant finds its tools.
    let assistant = ranzip_assistant::runtime::open(ranzip_assistant::runtime::Parts {
        home,
        tenant: tenant.clone(),
        hub: hub.clone(),
        engine: engine.clone(),
        projects: projects.clone(),
        workforce: workforce.clone(),
        work: work.clone(),
        workflows: &workflows,
        resolver: router.clone(),
        secrets: keys,
        memory,
        settings: kept_settings.clone(),
    })?;
    Ok(App {
        engine,
        stack,
        hub,
        model,
        router,
        projects,
        workforce,
        work,
        settings: kept_settings,
        workflows,
        assistant,
        _lock: lock,
    })
}

impl App {
    /// Stop the engine, then write the records of anything that finished while the command ran.
    pub async fn shutdown(&self) {
        self.hub.manager.shutdown().await;
        self.engine.shutdown().await;
        let _ = self.stack.backfill_operations().await;
        if let Some(learner) = self.stack.learner()
            && learner.busy()
        {
            eprintln!("ranzip: learning from what just ran…");
            learner.finished().await;
        }
        // What is queued for the collector is sent before the program ends.
        if let Some(switch) = ranzip_hub::telemetry::switch() {
            switch.stop().await;
        }
    }
}

/// Open the store for reading only. Takes no lock, so it works while another Ranzip program is running.
pub fn open_reader(home: &Path) -> Result<SqliteRepository, CliError> {
    Ok(SqliteRepository::open(&database_path(home))?)
}

impl App {
    /// Start the MCP servers a set of grants names and tell the person about any that is not ready. A run that needs a server
    /// that is down will say so when it calls the tool; this only makes sure the usual case is ready first.
    pub async fn start_servers(&self, grants: &Grants) {
        match self.hub.start_for(grants, std::time::Duration::from_secs(30)).await {
            Ok(trouble) => {
                for (name, why) in trouble {
                    eprintln!("ranzip: the MCP server {name} is not ready: {why}");
                }
            }
            Err(error) => eprintln!("ranzip: could not start MCP servers: {error}"),
        }
    }
}

#[cfg(debug_assertions)]
mod test_store {
    use std::collections::BTreeMap;
    use std::path::PathBuf;

    use ranzip_core::Secret;
    use ranzip_providers::{SecretError, SecretStore};

    /// Secrets in a JSON file, for tests in debug builds.
    pub struct FileStore(pub PathBuf);

    impl FileStore {
        fn read(&self) -> BTreeMap<String, String> {
            std::fs::read_to_string(&self.0).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
        }

        fn write(&self, map: &BTreeMap<String, String>) -> Result<(), SecretError> {
            std::fs::write(&self.0, serde_json::to_string(map).unwrap_or_default())
                .map_err(|e| SecretError::Failed(e.to_string()))
        }
    }

    impl SecretStore for FileStore {
        fn get(&self, name: &str) -> Result<Option<Secret>, SecretError> {
            Ok(self.read().get(name).map(|v| Secret::new(v.clone())))
        }

        fn set(&self, name: &str, value: &Secret) -> Result<(), SecretError> {
            let mut map = self.read();
            map.insert(name.to_string(), value.expose().to_string());
            self.write(&map)
        }

        fn remove(&self, name: &str) -> Result<bool, SecretError> {
            let mut map = self.read();
            let had = map.remove(name).is_some();
            self.write(&map)?;
            Ok(had)
        }

        fn describe(&self) -> String {
            "a test file".into()
        }
    }
}
