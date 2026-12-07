//! Putting the pieces together for a program that owns the data folder: the command line's `ranzip serve` and the desktop app.

use std::net::SocketAddr;
use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use ranzip_agents::ModelResolver;
use ranzip_core::{Error, ExecutionEngine, Result, SystemClock, TenantId, TicketSource};
use ranzip_hub::Hub;
use ranzip_integrations::watch::{LookError, Source, new_tickets};
use ranzip_providers::SecretStore;
use ranzip_runtime::Engine;
use ranzip_store::{SqliteWorkflowStore, database_path};
use serde_json::Value;

use crate::engine::WorkflowEngine;
use crate::host::{EngineFeed, HostConfig, TicketError, TicketFeed, TicketLook, WorkflowHost};
use crate::launcher::TaskDesk;
use crate::launcher::{HubLauncher, RunRestrictor};
use crate::service::WorkflowService;

/// The default place webhooks arrive when they are switched on: this computer only.
pub const DEFAULT_WEBHOOK_ADDRESS: &str = "127.0.0.1:7788";

/// What a program needs to run workflows.
#[derive(Clone)]
pub struct Workflows {
    /// Where workflows are kept.
    pub store: Arc<SqliteWorkflowStore>,
    /// Runs them.
    pub engine: Arc<WorkflowEngine>,
    /// What the screens and commands ask that needs no running engine.
    pub service: WorkflowService,
    executions: Arc<dyn ExecutionEngine>,
    tickets: Arc<dyn TicketFeed>,
}

impl Workflows {
    /// Open the workflow store of a data folder and build an engine over the execution engine and the hub. `restrictor` says
    /// what the workers may do; every agent run a workflow starts goes through it. `tasks` is where projects are.
    pub fn open(
        home: &Path,
        tenant: TenantId,
        hub: Arc<Hub>,
        executions: Engine,
        resolver: Arc<dyn ModelResolver>,
        restrictor: Arc<dyn RunRestrictor>,
        tasks: Arc<dyn TaskDesk>,
    ) -> Result<Self> {
        let store = Arc::new(SqliteWorkflowStore::open(&database_path(home))?);
        let executions: Arc<dyn ExecutionEngine> = Arc::new(executions);
        let launcher = Arc::new(HubLauncher::new(hub.clone(), executions.clone(), resolver, tenant.clone()));
        let tickets = Arc::new(HubTickets { hub: hub.clone(), tenant: tenant.clone() });
        let engine = WorkflowEngine::new(store.clone(), launcher, Arc::new(SystemClock), tenant.clone());
        let engine = Arc::new(engine.with_restrictor(restrictor).with_tasks(tasks.clone()));
        let service = WorkflowService::new(store.clone(), tenant, hub, Arc::new(SystemClock)).with_tasks(tasks);
        Ok(Self { store, engine, service, executions, tickets })
    }

    /// Start the host: schedules, events, and webhooks when an address is given.
    pub async fn start_host(&self, secrets: Arc<dyn SecretStore>, webhook: Option<SocketAddr>) -> Result<WorkflowHost> {
        self.start_host_with(secrets, webhook, Vec::new()).await
    }

    /// Start the host with more work done at the end of every beat (such as keeping tasks moving).
    pub async fn start_host_with(
        &self,
        secrets: Arc<dyn SecretStore>,
        webhook: Option<SocketAddr>,
        tickers: Vec<Arc<dyn crate::host::Ticker>>,
    ) -> Result<WorkflowHost> {
        let feed = Arc::new(EngineFeed::new(self.executions.clone(), self.engine.tenant().clone()));
        WorkflowHost::start(
            self.engine.clone(),
            feed,
            secrets,
            Arc::new(SystemClock),
            HostConfig { webhook, tickers, tickets: Some(self.tickets.clone()), ..HostConfig::default() },
        )
        .await
    }
}

/// "New ticket" triggers look through the hub's connections.
struct HubTickets {
    hub: Arc<Hub>,
    tenant: TenantId,
}

#[async_trait]
impl TicketFeed for HubTickets {
    async fn look(
        &self,
        source: TicketSource,
        connection: Option<&str>,
        project: &str,
        cursor: Option<Value>,
    ) -> std::result::Result<TicketLook, TicketError> {
        let source = match source {
            TicketSource::Github => Source::Github,
            TicketSource::Gitlab => Source::Gitlab,
            TicketSource::Jira => Source::Jira,
        };
        let cursor = cursor.and_then(|c| serde_json::from_value(c).ok());
        let found = new_tickets(&self.hub.services(), &self.tenant, source, connection, project, cursor)
            .await
            .map_err(|e| match e {
                LookError::Later(wait, why) => TicketError::Later(wait, why),
                LookError::Failed(why) => TicketError::Failed(why),
            })?;
        let cursor = serde_json::to_value(&found.cursor).map_err(|e| TicketError::Failed(e.to_string()))?;
        Ok(TicketLook { tickets: found.tickets, cursor })
    }
}

/// Read an address a person typed.
pub fn parse_address(text: &str) -> Result<SocketAddr> {
    text.parse().map_err(|_| Error::InvalidInput(format!("“{text}” is not an address like 127.0.0.1:7788.")))
}
