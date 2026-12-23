//! What the app holds for as long as it runs: the engine, and the lock on the data folder.

use crate::ui_error::{UiError, ui};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use parking_lot::Mutex;
use ranzip_core::{ExecutionId, SettingsCell, SettingsStore, TenantId};
use ranzip_hub::Hub;
use ranzip_memory::MemoryStack;
use ranzip_providers::{ProvidersConfig, Router, SecretStore, config_path};
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use ranzip_sim::DemoModel;
use ranzip_store::{
    DataDirLock, SqliteCalibration, SqliteMemoryStore, SqliteRepository, SqliteRetention, SqliteSettingsStore,
    database_path,
};
use ranzip_tools::{BuiltinConfig, register_builtin};
use tokio_util::sync::CancellationToken;

/// The running engine.
pub struct Services {
    /// The assistant: its tools, its runs and what applies the plans a person approved.
    pub assistant: ranzip_assistant::runtime::Assistant,
    /// The engine.
    pub engine: Engine,
    /// Watching a server's requests since before anything resumed, so that somebody can answer them (taken by the window).
    pub asks_changed: Mutex<Option<tokio::sync::broadcast::Receiver<()>>>,
    /// Whose data the app shows.
    pub tenant: TenantId,
    /// Routes model references to providers. Keys are read when a call is made, so a new key works at once.
    pub router: Arc<Router>,
    /// Where keys are kept.
    pub secrets: Arc<dyn SecretStore>,
    /// The accounts of the model providers, and how each signs in.
    pub accounts: ranzip_connect::Connect,
    /// The data folder.
    pub home: PathBuf,
    /// A newer catalogue of services that was downloaded and is waiting for a person to keep it.
    pub pending_catalogue: Mutex<Option<ranzip_connect::update::Pending>>,
    /// Held while `providers.toml` is read, changed and put to use, so that no change is lost.
    pub providers_file: Mutex<()>,
    /// The simulated models, kept so that reading the configuration again does not start them over.
    pub sim: Arc<dyn ranzip_core::ModelGateway>,
    /// Memory: tools, context sources, the recorder and the indexer.
    pub memory: Arc<MemoryStack>,
    /// Where runs are kept, for what an estimate learns from them.
    pub runs: Arc<SqliteRepository>,
    /// Where memory is kept.
    pub memory_store: Arc<SqliteMemoryStore>,
    /// Where the program's settings are kept, and their current value for everything that acts on them.
    pub settings: Arc<SqliteSettingsStore>,
    /// The settings now, shared with the engine and the background jobs.
    pub app_settings: SettingsCell,
    /// Retention: what is done to old runs.
    pub retention: SqliteRetention,
    /// How far the download of the OCR models has come, while one is going on.
    pub ocr_installing: Mutex<Option<ranzip_hub::ocr::Progress>>,
    /// Ends the jobs that run while the app is open (retention).
    pub stop_background: CancellationToken,
    /// Connections: MCP servers, integrations and the sandbox.
    pub hub: Arc<Hub>,
    /// Workflows: their store and the engine that runs them.
    pub workflows: ranzip_workflows::Workflows,
    /// Projects and tasks: the rules, and the tools a manager and a task's run use.
    pub projects: Arc<ranzip_projects::ProjectService>,
    /// Workers, their levels and budgets, and the manager's week.
    pub workforce: Arc<ranzip_workforce::WorkforceService>,
    /// The work agents do in rounds, inside an envelope a person approved.
    pub work: Arc<ranzip_work::WorkService>,
    /// What was spent, how models did and what could be saved, read from the ledger.
    pub reports: ranzip_workforce::reports::Reports,
    /// What starts workflows by itself while the app is open: schedules, events and (when on) webhooks.
    pub host: tokio::sync::Mutex<Option<Arc<ranzip_workflows::WorkflowHost>>>,
    /// Sign-ins that are waiting for the browser, so they can be cancelled.
    pub logins: Mutex<HashMap<String, CancellationToken>>,
    /// The page of each connection's sign-in that is waiting for a code, by connection name.
    pub sign_in_pages: Arc<Mutex<HashMap<String, String>>>,
    /// Knowledge syncs that are running, so they can be cancelled.
    pub syncs: Mutex<HashMap<ranzip_core::KnowledgeRootId, CancellationToken>>,
    /// How each folder of documents is kept up to date while the app runs: watched by the system, or checked on a timer.
    pub watches: Mutex<HashMap<ranzip_core::KnowledgeRootId, crate::knowledge_commands::Watching>>,
    /// The job that embeds everything again, when one is running.
    pub reembed_job: Mutex<Option<CancellationToken>>,
    /// Evaluations that are running, by agent, so they can be cancelled and not started twice.
    pub evals: Mutex<HashMap<String, CancellationToken>>,
    _lock: DataDirLock,
}

/// The app's state, managed by Tauri.
pub struct AppState {
    /// The data folder.
    pub home: PathBuf,
    /// The engine, or why it could not start (for example another Ranzip program holds the data folder).
    pub services: Result<Arc<Services>, UiError>,
    watchers: Mutex<HashMap<ExecutionId, CancellationToken>>,
    live: Mutex<HashMap<ExecutionId, CancellationToken>>,
}

impl AppState {
    /// Open the store, start the engine and continue what a crash or a closed window left half done.
    pub async fn start() -> Self {
        let home = ranzip_store::data_dir();
        let services = open(&home).await;
        if let Err(error) = &services {
            tracing::error!(%error, "the engine did not start");
        }
        Self { home, services, watchers: Mutex::new(HashMap::new()), live: Mutex::new(HashMap::new()) }
    }

    /// The engine, or the reason there is none.
    pub fn services(&self) -> Result<&Services, UiError> {
        self.services.as_deref().map_err(Clone::clone)
    }

    /// The same, for work that goes on after the command returns.
    pub fn services_arc(&self) -> Result<Arc<Services>, UiError> {
        self.services.clone()
    }

    /// Register a watcher for an execution, replacing (and stopping) an earlier one.
    pub fn watch(&self, id: ExecutionId) -> CancellationToken {
        let token = CancellationToken::new();
        if let Some(old) = self.watchers.lock().insert(id, token.clone()) {
            old.cancel();
        }
        token
    }

    /// Register a watcher of an execution's live text, replacing (and stopping) an earlier one.
    pub fn watch_live(&self, id: ExecutionId) -> CancellationToken {
        let token = CancellationToken::new();
        if let Some(old) = self.live.lock().insert(id, token.clone()) {
            old.cancel();
        }
        token
    }

    /// Stop watching an execution's live text.
    pub fn unwatch_live(&self, id: ExecutionId) {
        if let Some(token) = self.live.lock().remove(&id) {
            token.cancel();
        }
    }

    /// Stop watching an execution.
    pub fn unwatch(&self, id: ExecutionId) {
        if let Some(token) = self.watchers.lock().remove(&id) {
            token.cancel();
        }
    }

    /// Stop the engine gracefully: work in progress is left in its last checkpoint and continues next time.
    pub async fn shutdown(&self) {
        for (_, token) in self.watchers.lock().drain() {
            token.cancel();
        }
        for (_, token) in self.live.lock().drain() {
            token.cancel();
        }
        if let Ok(services) = &self.services {
            services.stop_background.cancel();
            for (_, watching) in services.watches.lock().drain() {
                watching.stop();
            }
            if let Some(switch) = ranzip_hub::telemetry::switch() {
                switch.stop().await;
            }
            for (_, token) in services.syncs.lock().drain() {
                token.cancel();
            }
            if let Some(token) = services.reembed_job.lock().take() {
                token.cancel();
            }
            for (_, token) in services.evals.lock().drain() {
                token.cancel();
            }
            // No step of a plan starts from here on, and one in hand ends while what it uses is still open.
            services.assistant.executor.close().await;
            if let Some(host) = services.host.lock().await.take() {
                host.shutdown().await;
            }
            services.hub.manager.shutdown().await;
            services.engine.shutdown().await;
            let _ = services.memory.backfill_operations().await;
        }
    }
}

async fn open(home: &Path) -> Result<Arc<Services>, UiError> {
    use ranzip_core::ExecutionEngine;
    let lock = DataDirLock::acquire(home).map_err(ui)?;
    let repository = Arc::new(SqliteRepository::open(&database_path(home)).map_err(ui)?);
    let registry = Arc::new(InMemoryToolRegistry::new());
    register_builtin(&*registry, &BuiltinConfig { notes_file: home.join("notes.json") }).map_err(ui)?;
    for tool in ranzip_tools::scratch_tools(repository.clone()) {
        ranzip_core::ToolRegistry::register(&*registry, tool).map_err(ui)?;
    }
    let config = EngineConfig { sole_owner: true, ..EngineConfig::default() };
    let providers = ProvidersConfig::load(&config_path(home))?;
    let keychain: Arc<dyn ranzip_providers::SecretStore> =
        if std::env::var("RANZIP_SECRETS").map(|v| v == "env").unwrap_or(false) {
            Arc::new(ranzip_providers::NoKeychain)
        } else {
            Arc::new(ranzip_providers::KeychainStore::new())
        };
    let accounts = ranzip_connect::Connect::standard(&database_path(home), &providers, keychain).map_err(ui)?;
    let secrets = accounts.secrets();
    let sim: Arc<dyn ranzip_core::ModelGateway> = Arc::new(DemoModel::new());
    let router = Arc::new(ranzip_connect::build_router(&providers, &accounts, Some(sim.clone()), false)?);
    // What a server on this computer has loaded is in no catalogue. Asked before anything resumes; one that is off refuses at once.
    accounts.learn_local(&router, &tokio_util::sync::CancellationToken::new()).await;
    let database = database_path(home);
    let memory_store = Arc::new(SqliteMemoryStore::open(&database).map_err(ui)?);
    let gateway: Arc<dyn ranzip_core::ModelGateway> = router.clone();
    let runs = repository.clone();
    let memory = Arc::new(MemoryStack::new(memory_store.clone(), repository.clone(), Some(gateway.clone())));
    memory.register_tools(&*registry).map_err(ui)?;
    let hub = Arc::new(Hub::open(home, TenantId::local(), secrets.clone(), registry.clone()).map_err(ui)?);
    hub.register_native_tools().map_err(ui)?;
    let calibration = Arc::new(SqliteCalibration::open(&database).map_err(ui)?);
    let app_store = Arc::new(SqliteSettingsStore::open(&database).map_err(ui)?);
    let saved = app_store.settings(&TenantId::local()).await.map_err(ui)?;
    if let Some(switch) = ranzip_hub::telemetry::switch()
        && let Err(error) = switch.apply_at_start(&saved.telemetry, &*secrets)
    {
        tracing::warn!(%error, "telemetry stays off");
    }
    // Scanned pages are read when the setting is on and the models are there; a missing model leaves it off and the Documents screen says so.
    match ranzip_hub::ocr::attach(&memory, home, saved.knowledge.ocr).await {
        Ok(ranzip_hub::ocr::State::Missing) => {
            tracing::warn!(
                "reading scans is on but its models are not there; scans stay unread until they are downloaded"
            );
        }
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "reading scans stays off"),
    }
    let app_settings = SettingsCell::new(saved);
    let retention = SqliteRetention::open(&database).map_err(ui)?;
    let stop_background = CancellationToken::new();
    retention.run_daily(
        TenantId::local(),
        app_settings.clone(),
        Arc::new(ranzip_core::SystemClock),
        stop_background.clone(),
    );
    let planner = hub.planner(router.clone());
    // What would leave the computer waits here for a person, and never leaves by itself (ADR-0103).
    let outbox = ranzip_work::runtime::outbox(home).map_err(ui)?;
    let engine = memory
        .install(
            Engine::builder(repository, gateway)
                .tools(registry)
                .outbox(outbox.clone())
                // A run that resumes while a server is still connecting waits for its tool.
                .arrivals(Arc::new(hub.manager.clone()))
                .delegation(planner.clone())
                .calibration(calibration.clone())
                .settings(app_settings.clone())
                .config(config),
        )
        .build();
    {
        // What was recorded before this version, or while a queue was full, is caught up in the background.
        let background = memory.clone();
        tokio::spawn(async move {
            let _ = background.backfill_operations().await;
        });
        tokio::task::spawn_blocking(move || {
            let _ = calibration.backfill();
        });
    }
    // Servers that were left on start connecting before anything resumes; each shows its state as it gets there. This does not wait
    // for them: a run that needs one of their tools does.
    if let Err(error) = hub.manager.start_all().await {
        tracing::warn!(%error, "some MCP servers did not start");
    }
    let settings = crate::settings::Settings::load(home);
    let webhook = settings.listen().unwrap_or_else(|error| {
        tracing::warn!(%error, "webhooks stay off");
        None
    });
    let projects = ranzip_projects::runtime::open(home, TenantId::local(), hub.clone(), engine.clone(), router.clone())
        .map_err(ui)?;
    let workforce = ranzip_workforce::runtime::open(
        home,
        TenantId::local(),
        hub.clone(),
        engine.clone(),
        router.clone(),
        &projects,
    )
    .map_err(ui)?;
    let work =
        ranzip_work::runtime::open(home, TenantId::local(), hub.clone(), engine.clone(), router.clone()).map_err(ui)?;
    ranzip_work::runtime::attach_outbox(&work, outbox, &hub, TenantId::local());
    work.set_board(Some(ranzip_projects::runtime::board(&projects)));
    // Delegated work gets the model that is enough for it, within the lists of whoever asked (ADR-0098).
    let allocator = ranzip_workforce::runtime::allocator(home, router.clone()).map_err(ui)?;
    planner.set_allocator(Some(allocator.clone()));
    workforce.set_allocator(Some(allocator.clone()));
    // The coordinator of a piece of work gets a model that suits planning, and the work an arrangement of its agents (ADR-0097).
    work.set_allocator(Some(allocator));
    work.set_organisation(Some(ranzip_workforce::runtime::organisation(home).map_err(ui)?));
    work.set_app_settings(Some(app_settings.clone()));
    work.set_settings_store(Some(app_store.clone()));
    // What work learns waits in memory for a person, and what a person approved is offered to later work.
    work.set_lessons(Arc::new(ranzip_work::MemoryLessons::new(
        memory_store.clone(),
        TenantId::local(),
        Arc::new(ranzip_core::SystemClock),
    )));
    // After the workforce: every agent run a workflow starts is held to what the workers may do.
    let workflows = ranzip_workflows::Workflows::open(
        home,
        TenantId::local(),
        hub.clone(),
        engine.clone(),
        router.clone(),
        workforce.clone(),
        projects.clone(),
    )
    .map_err(ui)?;
    let assistant = ranzip_assistant::runtime::open(ranzip_assistant::runtime::Parts {
        home,
        tenant: TenantId::local(),
        hub: hub.clone(),
        engine: engine.clone(),
        projects: projects.clone(),
        workforce: workforce.clone(),
        work: work.clone(),
        workflows: &workflows,
        resolver: router.clone(),
        secrets: secrets.clone(),
        memory: memory_store.clone(),
        settings: app_settings.clone(),
    })
    .map_err(ui)?;
    // Resumed only now, with every tool registered: a run that goes on at once finds the ones it started with.
    // Watched from here on: what a resumed run's server asks waits for the person, who sees it when the window opens.
    let asks_changed = engine.asks().watch();
    match engine.recover().await {
        Ok(report) if !report.requeued.is_empty() || !report.needs_decision.is_empty() => {
            tracing::info!(requeued = report.requeued.len(), needs_decision = report.needs_decision.len(), "recovered");
        }
        Ok(_) => {}
        Err(error) => tracing::warn!(%error, "recovery failed"),
    }
    let tickers: Vec<Arc<dyn ranzip_workflows::host::Ticker>> = vec![
        ranzip_projects::runtime::ticker(&projects),
        ranzip_workforce::runtime::ticker(&workforce),
        ranzip_work::runtime::ticker(&work),
    ];
    let host = match workflows.start_host_with(secrets.clone(), webhook, tickers).await {
        Ok(host) => Some(Arc::new(host)),
        Err(error) => {
            tracing::warn!(%error, "the workflow host did not start; schedules and webhooks are off");
            None
        }
    };
    let services = Arc::new(Services {
        assistant,
        engine,
        asks_changed: Mutex::new(Some(asks_changed)),
        hub,
        workflows,
        projects,
        workforce,
        work,
        reports: ranzip_workforce::runtime::reports(home, TenantId::local()).map_err(ui)?,
        host: tokio::sync::Mutex::new(host),
        logins: Mutex::new(HashMap::new()),
        sign_in_pages: Arc::default(),
        tenant: TenantId::local(),
        router,
        secrets,
        accounts,
        home: home.to_path_buf(),
        pending_catalogue: Mutex::new(None),
        providers_file: Mutex::new(()),
        sim,
        memory,
        runs,
        memory_store,
        settings: app_store,
        app_settings,
        retention,
        ocr_installing: Mutex::new(None),
        stop_background,
        syncs: Mutex::new(HashMap::new()),
        watches: Mutex::new(HashMap::new()),
        reembed_job: Mutex::new(None),
        evals: Mutex::new(HashMap::new()),
        _lock: lock,
    });
    // Plans that were being applied when the app closed go on, without holding the window.
    let again = services.clone();
    tokio::spawn(async move {
        match again.assistant.executor.recover().await {
            Ok(recovery) => {
                for (plan, why) in &recovery.failed {
                    tracing::warn!(%plan, %why, "a plan could not be taken up");
                }
            }
            Err(error) => tracing::warn!(%error, "plans were not taken up"),
        }
    });
    Ok(services)
}
