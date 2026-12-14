//! The hub: Ranzip's connections to the outside, assembled once so the command line and the desktop app share them.
//!
//! It owns the integration store, the keychain, the tool registry, the MCP manager and the sandbox, and offers what a person
//! does with them: add and sign in to MCP servers, add and test connections, and turn flags into grants.

/// End every application and browser the works of this process started. A program that ends calls it: what they hold is a process
/// group of its own, which nothing else would end.
pub async fn stop_work_programs() {
    ranzip_browser::stop_all().await;
}

pub mod access;
pub mod agents;
pub mod connections;
pub mod draft;
pub mod estimate;
pub mod grants;
pub mod ocr;
pub mod providers;
pub mod runs;
pub mod teams;
pub mod telemetry;

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use ranzip_core::{
    Clock, Coded, EnvValue, Grants, IntegrationStore, McpServer, McpTransport, NewMcpServer, Permission, Reason,
    SandboxFolder, SandboxMode, Secret, ServerSandbox, SystemClock, TenantId, Timestamp,
};
use ranzip_integrations::{Services, db_tools, discord_tools, forge_tools, http_tools, jira_tools, slack_tools};
use ranzip_mcp::catalog::SecretNeeded;
use ranzip_mcp::{
    BrowserOpener, LoginSummary, McpManager, OAuthClient, OAuthSettings, ServerState, Vault, catalog, env_secret_name,
    secret_base, token_secret_name,
};
use ranzip_providers::SecretStore;
use ranzip_runtime::InMemoryToolRegistry;
use ranzip_sandbox::{CheckTool, ExecConfig, Sandbox, exec_tools, sandbox_tools};
use ranzip_store::{SqliteAgentStore, SqliteIntegrationStore, database_path};
use tokio_util::sync::CancellationToken;

/// Something a person can act on, as one sentence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HubError {
    message: String,
    reason: Reason,
}

impl HubError {
    /// An error whose own sentence is all there is (a library's, the system's).
    pub fn new(message: impl Into<String>) -> Self {
        let message = message.into();
        let reason = Reason::new("message", [("detail", message.clone())]);
        Self { message, reason }
    }

    /// An error with a code the interface writes in its own words; the sentence is the English of that code.
    pub fn coded<const N: usize>(code: &'static str, args: [(&'static str, String); N]) -> Self {
        let reason = Reason::new(code, args);
        Self { message: ranzip_core::english(&reason), reason }
    }

    /// The sentence a person reads.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Coded for HubError {
    fn reason(&self) -> Reason {
        self.reason.clone()
    }
}

impl std::fmt::Display for HubError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for HubError {}

impl From<ranzip_core::Error> for HubError {
    fn from(error: ranzip_core::Error) -> Self {
        // The code of the core's reason is kept; the sentence stays the core's.
        Self { message: error.to_string(), reason: error.reason() }
    }
}

impl From<ranzip_mcp::McpError> for HubError {
    fn from(error: ranzip_mcp::McpError) -> Self {
        HubError::new(error.to_string())
    }
}

impl From<ranzip_sandbox::SandboxError> for HubError {
    fn from(error: ranzip_sandbox::SandboxError) -> Self {
        HubError::new(error.to_string())
    }
}

/// The connections of one tenant.
pub struct Hub {
    tenant: TenantId,
    /// Where servers, tool pins and connections are kept.
    pub store: Arc<SqliteIntegrationStore>,
    /// Where their secrets are kept.
    pub secrets: Arc<dyn SecretStore>,
    /// The tools of the engine this hub feeds.
    pub registry: Arc<InMemoryToolRegistry>,
    /// Runs and supervises MCP servers.
    pub manager: McpManager,
    /// Runs code.
    pub sandbox: Arc<Sandbox>,
    /// Agents, their versions, skills and evaluations.
    pub agents: Arc<SqliteAgentStore>,
    /// Where the work service puts what holds delegations to a plan (ADR-0111).
    pub plan_gate: ranzip_agents::GateSlot,
    /// The skill files on disk.
    pub skills: Arc<ranzip_agents::SkillLibrary>,
    /// The files of skills' packages on disk.
    pub packages: Arc<ranzip_agents::skills::install::PackageFiles>,
    services: Arc<Services>,
    /// Ranzip's data folder.
    home: PathBuf,
}

impl Hub {
    /// Open the hub on a data folder. Nothing is started and no tool is registered yet.
    pub fn open(
        home: &Path,
        tenant: TenantId,
        secrets: Arc<dyn SecretStore>,
        registry: Arc<InMemoryToolRegistry>,
    ) -> Result<Self, HubError> {
        let store = Arc::new(SqliteIntegrationStore::open(&database_path(home))?);
        let dyn_store: Arc<dyn IntegrationStore> = store.clone();
        // A stdio server that names no folder starts in one of its own under the data folder, not wherever Ranzip was started from.
        let manager = McpManager::with(
            dyn_store.clone(),
            registry.clone(),
            secrets.clone(),
            tenant.clone(),
            Arc::new(ranzip_mcp::DefaultConnector),
            Arc::new(ranzip_core::SystemClock),
            ranzip_mcp::ManagerOptions {
                answers_requests: true,
                work_dir: Some(home.join("mcp")),
                data_home: Some(home.to_path_buf()),
                ..ranzip_mcp::ManagerOptions::default()
            },
        );
        let sandbox = Arc::new(Sandbox::new(home)?);
        let services = Arc::new(Services { store: dyn_store, secrets: secrets.clone(), signins: Default::default() });
        let agents = Arc::new(SqliteAgentStore::open(&database_path(home))?);
        let skills = Arc::new(ranzip_agents::SkillLibrary::new(home));
        let packages = Arc::new(ranzip_agents::skills::install::PackageFiles::new(home.join("packages")));
        Ok(Self {
            tenant,
            store,
            secrets,
            registry,
            manager,
            sandbox,
            agents,
            plan_gate: Default::default(),
            skills,
            packages,
            services,
            home: home.to_path_buf(),
        })
    }

    /// The tenant it works for.
    pub fn tenant(&self) -> &TenantId {
        &self.tenant
    }

    /// What the integration tools use.
    pub fn services(&self) -> Arc<Services> {
        self.services.clone()
    }

    /// Register the native tools: HTTP, Git hosts, Jira, Slack, Discord, databases and code. They are only offered to runs
    /// that were granted them.
    pub fn register_native_tools(&self) -> Result<(), HubError> {
        use ranzip_core::ToolRegistry as _;
        let dyn_store: Arc<dyn IntegrationStore> = self.store.clone();
        let mut tools = http_tools(dyn_store, self.secrets.clone());
        tools.extend(ranzip_integrations::web_tools(self.store.clone(), self.secrets.clone()));
        tools.extend(forge_tools(self.services()));
        tools.extend(jira_tools(self.services()));
        tools.extend(slack_tools(self.services()));
        tools.extend(discord_tools(self.services()));
        tools.extend(db_tools(self.services()));
        tools.extend(sandbox_tools(self.sandbox.clone()));
        let exec_config = ExecConfig { state_dir: self.home.join("exec"), data_home: self.home.clone() };
        tools.push(Arc::new(CheckTool::new(exec_config.clone())));
        tools.extend(ranzip_browser::browser_tools(exec_config.clone()));
        tools.extend(exec_tools(exec_config));
        tools.extend(ranzip_agents::skill_tools(
            self.agents.clone(),
            self.skills.clone(),
            self.packages.clone(),
            self.sandbox.clone(),
        ));
        tools.push(Arc::new(ranzip_core::DelegateTool::new()));
        tools.push(Arc::new(ranzip_core::AccessRequestTool::new()));
        for tool in tools {
            self.registry.register(tool)?;
        }
        Ok(())
    }

    /// The planner an engine needs for `agents.delegate`: it finds agents in this hub's store and resolves models with `resolver`.
    pub fn planner(&self, resolver: Arc<dyn ranzip_agents::ModelResolver>) -> Arc<ranzip_agents::AgentPlanner> {
        Arc::new(ranzip_agents::AgentPlanner::new(self.agents.clone(), resolver).with_gate(self.plan_gate.clone()))
    }

    /// Whether the skill tools are registered (tests).
    pub fn registry_has_skill_tools(&self) -> bool {
        use ranzip_core::ToolRegistry as _;
        ["skill.load", "skill.read", "skill.run"].iter().all(|id| self.registry.get(id).is_some())
    }

    fn now(&self) -> Timestamp {
        SystemClock.now()
    }

    // -----------------------------------------------------------------------------------------------------------------
    // MCP servers

    /// One server by name.
    pub async fn server(&self, name: &str) -> Result<McpServer, HubError> {
        self.store
            .mcp_server_named(&self.tenant, name)
            .await?
            .ok_or_else(|| HubError::coded("mcp.no_server", [("name", name.to_string())]))
    }

    /// Every server, by name.
    pub async fn servers(&self) -> Result<Vec<McpServer>, HubError> {
        Ok(self.store.mcp_servers(&self.tenant).await?)
    }

    /// Add a server (disabled) and keep its secrets: `(Some(variable), value)` for an environment variable of a stdio
    /// server, `(None, value)` for the bearer token of a remote one. If a secret cannot be kept, the server is not added.
    pub async fn add_server(
        &self,
        new: NewMcpServer,
        secrets: Vec<(Option<String>, Secret)>,
    ) -> Result<McpServer, HubError> {
        let mut server = self.store.add_mcp_server(&self.tenant, new, self.now()).await?;
        // A folder named to the server as one of its arguments is a folder the person gave it: its sandbox lets it in. A folder that
        // may not be given (the whole disk, a folder of credentials) is left out, and the server's sandbox shows what it has.
        if let Some(mut sandbox) = server.sandbox.clone() {
            for path in catalog().folders_named(&server.transport) {
                let one = SandboxFolder { path, write: true };
                let tried = ServerSandbox { folders: vec![one.clone()], ..sandbox.clone() };
                if tried.validate().is_ok() {
                    sandbox.folders.push(one);
                }
            }
            let sandbox = real_folders(sandbox);
            if !sandbox.folders.is_empty() {
                server = self.store.set_mcp_sandbox(&self.tenant, server.id, Some(sandbox), self.now()).await?;
            }
        }
        for (variable, value) in secrets {
            let name = match &variable {
                Some(variable) => env_secret_name(server.id, variable),
                None => token_secret_name(server.id),
            };
            if let Err(e) = self.keep(name, value).await {
                let _ = self.remove_server(&server.name).await;
                return Err(e);
            }
        }
        Ok(server)
    }

    /// Add a catalogue entry as a server. Returns what the person still has to provide.
    pub async fn add_from_catalog(
        &self,
        id: &str,
        name: Option<&str>,
        inputs: &std::collections::HashMap<String, String>,
    ) -> Result<(McpServer, Vec<SecretNeeded>), HubError> {
        let entry = catalog()
            .entries
            .iter()
            .find(|e| e.id == id)
            .ok_or_else(|| HubError::coded("mcp.no_catalog_entry", [("id", id.to_string())]))?;
        let (new, needed) = entry.to_new_server(name, inputs).map_err(HubError::new)?;
        let server = self.add_server(new, Vec::new()).await?;
        Ok((server, needed))
    }

    /// Choose how a local server is confined (ADR-0050). The server is stopped if it runs, so it starts again confined as chosen.
    pub async fn set_sandbox(&self, name: &str, sandbox: ServerSandbox) -> Result<McpServer, HubError> {
        let server = self.server(name).await?;
        let McpTransport::Stdio { command, .. } = &server.transport else {
            return Err(HubError::coded("sandbox.remote_server", [("name", name.to_string())]));
        };
        if sandbox.mode == SandboxMode::Container && ranzip_mcp::container_launcher(command).is_none() {
            return Err(HubError::coded(
                "sandbox.container_command",
                [("name", name.to_string()), ("command", command.to_string())],
            ));
        }
        let sandbox = real_folders(sandbox);
        let changed = self.store.set_mcp_sandbox(&self.tenant, server.id, Some(sandbox), self.now()).await?;
        // A running server keeps the confinement it started with, so it is stopped and, if it is on, started again.
        let running = self
            .manager
            .status(changed.id)
            .await
            .map_err(|e| HubError::new(e.to_string()))?
            .is_some_and(|s| !matches!(s.state, ranzip_mcp::ServerState::Stopped));
        if running {
            self.manager.stop(changed.id).await;
            if changed.enabled {
                self.manager.start(changed.id).await.map_err(|e| HubError::new(e.to_string()))?;
            }
        }
        Ok(changed)
    }

    /// Keep one secret of a server: an environment variable (`Some`) or the bearer token (`None`).
    pub async fn set_server_secret(
        &self,
        server: &McpServer,
        variable: Option<&str>,
        value: Secret,
    ) -> Result<(), HubError> {
        match (variable, &server.transport) {
            (Some(variable), McpTransport::Stdio { env, .. }) => {
                if !env.iter().any(|e| e.name == variable && e.value == EnvValue::Secret) {
                    return Err(HubError::coded(
                        "mcp.no_such_secret",
                        [("name", server.name.clone()), ("variable", variable.to_string())],
                    ));
                }
                self.keep(env_secret_name(server.id, variable), value).await
            }
            (None, McpTransport::Http { auth, .. }) if *auth == ranzip_core::HttpAuth::Bearer => {
                self.keep(token_secret_name(server.id), value).await
            }
            _ => Err(HubError::coded("mcp.not_that_secret", [("name", server.name.clone())])),
        }
    }

    /// Turn a server on or off. Turning it off stops it and takes its tools away.
    pub async fn set_enabled(&self, name: &str, enabled: bool) -> Result<McpServer, HubError> {
        let mut server = self.server(name).await?;
        if server.enabled == enabled {
            return Ok(server);
        }
        server.enabled = enabled;
        let server = self.store.update_mcp_server(&self.tenant, server, self.now()).await?;
        if !enabled {
            self.manager.stop(server.id).await;
        }
        Ok(server)
    }

    /// Remove a server, its tools' records and every secret kept for it.
    pub async fn remove_server(&self, name: &str) -> Result<(), HubError> {
        let server = self.server(name).await?;
        self.manager.remove(server.id).await?;
        let base = secret_base(server.id);
        let mut names = vec![token_secret_name(server.id), format!("{base}.oauth"), format!("{base}.access")];
        if let McpTransport::Stdio { env, .. } = &server.transport {
            names.extend(
                env.iter().filter(|e| e.value == EnvValue::Secret).map(|e| env_secret_name(server.id, &e.name)),
            );
        }
        for name in names {
            let secrets = self.secrets.clone();
            let _ = tokio::task::spawn_blocking(move || secrets.remove(&name)).await;
        }
        Ok(())
    }

    /// Sign in to a remote server in the browser.
    pub async fn login(
        &self,
        name: &str,
        opener: &dyn BrowserOpener,
        cancel: &CancellationToken,
    ) -> Result<LoginSummary, HubError> {
        let server = self.server(name).await?;
        let McpTransport::Http { url, auth: ranzip_core::HttpAuth::OAuth { client_id, scopes } } = &server.transport
        else {
            return Err(HubError::coded("mcp.no_browser_sign_in", [("name", name.to_string())]));
        };
        let url = url::Url::parse(url).map_err(|_| HubError::coded("mcp.bad_address", []))?;
        let client =
            OAuthClient::new(Vault::new(self.secrets.clone(), &secret_base(server.id)), Arc::new(SystemClock))?;
        let summary = client
            .login(&url, &OAuthSettings { client_id: client_id.clone(), scopes: scopes.clone() }, opener, cancel)
            .await?;
        Ok(summary)
    }

    /// Forget the sign-in of a server and stop it, so its tools go away until the next sign-in.
    pub async fn logout(&self, name: &str) -> Result<(), HubError> {
        let server = self.server(name).await?;
        Vault::new(self.secrets.clone(), &secret_base(server.id)).forget().await;
        let secrets = self.secrets.clone();
        let token = token_secret_name(server.id);
        let _ = tokio::task::spawn_blocking(move || secrets.remove(&token)).await;
        self.manager.stop(server.id).await;
        Ok(())
    }

    /// Start the enabled servers a run was granted (a grant that names `mcp.`) and wait, up to `wait`, until each has
    /// either listed its tools or given up. Returns the names of servers that are not ready, with why.
    pub async fn start_for(&self, grants: &Grants, wait: Duration) -> Result<Vec<(String, String)>, HubError> {
        let mut wanted = Vec::new();
        for server in self.servers().await?.into_iter().filter(|s| s.enabled) {
            let probe = Permission::use_tool(&format!("mcp.{}.x", server.name));
            // One of its tools by name (`mcp.files.read`), or a pattern that takes them all (`mcp.files.*`, `mcp.*`).
            let own = format!("mcp.{}.", server.name);
            let named = grants.iter().any(|g| {
                g.resource.starts_with("mcp.")
                    && g.action == probe.action
                    && (g.resource.starts_with(&own) || g.covers(&probe))
            });
            if named {
                self.manager.start(server.id).await?;
                wanted.push(server);
            }
        }
        let deadline = Instant::now() + wait;
        let mut trouble = Vec::new();
        loop {
            trouble.clear();
            let mut waiting = false;
            for server in &wanted {
                match self.manager.status(server.id).await?.map(|s| s.state) {
                    Some(ServerState::Ready) => {}
                    Some(ServerState::Starting) | Some(ServerState::Restarting { .. }) | None => {
                        waiting = true;
                        trouble.push((server.name.clone(), "still starting".to_string()));
                    }
                    Some(ServerState::NeedsLogin { reason }) | Some(ServerState::Failed { reason }) => {
                        trouble.push((server.name.clone(), reason));
                    }
                    Some(ServerState::Stopped) => trouble.push((server.name.clone(), "stopped".to_string())),
                }
            }
            if !waiting || Instant::now() >= deadline {
                return Ok(trouble);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// Start one enabled server and wait until it has listed its tools or given up.
    pub async fn start_and_wait(&self, name: &str, wait: Duration) -> Result<ranzip_mcp::ServerStatus, HubError> {
        let server = self.server(name).await?;
        self.manager.start(server.id).await?;
        let deadline = Instant::now() + wait;
        loop {
            let status = self
                .manager
                .status(server.id)
                .await?
                .ok_or_else(|| HubError::coded("mcp.disappeared", [("name", name.to_string())]))?;
            let settled = !matches!(status.state, ServerState::Starting | ServerState::Restarting { .. });
            if settled || Instant::now() >= deadline {
                return Ok(status);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    pub(crate) async fn keep(&self, name: String, value: Secret) -> Result<(), HubError> {
        let secrets = self.secrets.clone();
        tokio::task::spawn_blocking(move || secrets.set(&name, &value))
            .await
            .map_err(|e| HubError::new(e.to_string()))?
            .map_err(|e| HubError::coded("mcp.secret_not_kept", [("detail", e.to_string())]))
    }
}

/// Folders by their real place, each once with the last choice for it: the sandbox decides by real paths, so one folder written two
/// ways (through a link) would show as two rules and the wider one would win unseen. A folder that is not there keeps its text.
fn real_folders(mut sandbox: ServerSandbox) -> ServerSandbox {
    let mut folders: Vec<SandboxFolder> = Vec::new();
    for mut folder in sandbox.folders {
        if let Ok(real) = std::fs::canonicalize(&folder.path) {
            // Windows writes canonical paths with a `\\?\` prefix, which people do not read and programs do not all take.
            let text = real.display().to_string();
            folder.path =
                text.strip_prefix(r"\\?\").filter(|rest| !rest.starts_with("UNC")).unwrap_or(&text).to_string();
        }
        folders.retain(|f| f.path != folder.path);
        folders.push(folder);
    }
    sandbox.folders = folders;
    sandbox
}
