//! What an agent could do with its definition as it stands, for the screens that edit it (ADR-0083): every tool there is to
//! choose from, what the policy answers about each one the agent reaches, and every entry of the definition that is wrong or
//! points at something that is not there. The runtime's policy gives the answers; nothing here decides on its own.

use std::collections::BTreeMap;

use ranzip_core::{
    Agent, AgentBinding, AgentId, AgentSpec, AgentStore, AgentVersion, Connection, ConnectionKind, Execution,
    ExecutionId, IntegrationStore, McpServer, McpToolPin, NewExecution, Permission, PolicyDecision, PolicyRequest,
    TaskRequest, Timestamp, ToolSpec, access::compile_entry, delegation, lists_tool, validate_tool_pattern,
};
use ranzip_runtime::Engine;
use serde::Serialize;
use serde_json::{Value, json};

use crate::{Hub, HubError};

/// The most characters of a server's description a screen is given.
const MAX_SAID: usize = 600;

/// A tool as the editor offers it.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CatalogTool {
    /// The tool id.
    pub id: String,
    /// Its title.
    pub title: String,
    /// What it does, in the words of whoever made it (untrusted for a server's tool).
    pub description: String,
    /// It says it only reads.
    pub read_only: bool,
    /// It can change or remove data.
    pub destructive: bool,
    /// It reaches outside this computer, or outside its server.
    pub open_world: bool,
    /// It asks on every call.
    pub asks: bool,
    /// Only a person looking may approve it, whatever the agent's permissions say.
    pub person_only: bool,
}

impl From<&ToolSpec> for CatalogTool {
    fn from(spec: &ToolSpec) -> Self {
        Self {
            id: spec.id.clone(),
            title: spec.name.clone(),
            description: spec.description.clone(),
            read_only: spec.annotations.read_only,
            destructive: spec.annotations.destructive,
            open_world: spec.annotations.open_world,
            asks: spec.requires_approval,
            person_only: spec.requires_approval && spec.approval_by_person_only,
        }
    }
}

/// An MCP server and the tools a person approved.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct CatalogServer {
    /// Its name.
    pub name: String,
    /// Whether it is on.
    pub enabled: bool,
    /// The approved tools, by id.
    pub tools: Vec<CatalogTool>,
    /// Tools it lists that still wait for a person's review, and so are offered to nobody.
    pub waiting_review: usize,
}

/// Everything there is to choose from.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AccessCatalog {
    /// The MCP servers, by name.
    pub servers: Vec<CatalogServer>,
    /// Ranzip's own tools, by id.
    pub tools: Vec<CatalogTool>,
}

/// What happens when the agent calls a tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Outcome {
    /// It runs without asking.
    Runs,
    /// A person is asked first.
    Asks,
    /// It is recorded as a proposal and not run.
    Proposes,
    /// It waits in the outbox of the work until a person sends it.
    Queues,
    /// It is turned off.
    Off,
    /// The definition names it but something it needs is missing.
    Blocked,
}

/// What the agent could do with one tool.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ToolOutcome {
    /// The tool id.
    pub id: String,
    /// What happens.
    pub outcome: Outcome,
    /// For a blocked tool, why.
    pub why: Option<String>,
}

/// What is wrong with an entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemKind {
    /// It cannot be read; `detail` says what it should look like.
    Invalid,
    /// No MCP server has that name.
    MissingServer,
    /// The server is turned off, so its tools are not offered.
    ServerOff,
    /// No agent has that name.
    MissingAgent,
    /// No project has that key.
    MissingProject,
    /// There is no connection that could reach it.
    MissingConnection,
    /// The server lists it and no person has approved it yet.
    Unreviewed,
    /// No tool matches it.
    UnknownTool,
}

/// One entry of the definition that will not do what it says.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AccessProblem {
    /// Which list: `tools`, `access`, or the permissions' `always_ask`, `always_allow` or `never`.
    pub list: &'static str,
    /// The entry, as written.
    pub entry: String,
    /// What is wrong.
    pub kind: ProblemKind,
    /// The name it points at, or why it cannot be read.
    pub detail: String,
}

/// What an agent's definition amounts to.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct AccessReview {
    /// Every tool the definition reaches, or turns off, by id.
    pub tools: Vec<ToolOutcome>,
    /// What is wrong, in the order of the lists.
    pub problems: Vec<AccessProblem>,
}

struct Known {
    specs: BTreeMap<String, ToolSpec>,
    servers: Vec<(McpServer, Vec<McpToolPin>)>,
}

impl Known {
    /// The server of a tool, when it is a server's and that server is turned off.
    fn off_server(&self, id: &str) -> Option<&str> {
        let name = server_of(id)?;
        self.servers.iter().find(|(s, _)| !s.enabled && s.name == name).map(|(s, _)| s.name.as_str())
    }
}

/// The server a tool id or pattern names, as in `mcp.SERVER.tool`.
fn server_of(id: &str) -> Option<&str> {
    id.strip_prefix("mcp.")?.split_once('.').map(|(server, _)| server)
}

/// What a server says a tool does, without the label the model reads in front of it (a screen shows the server already).
fn said(pin: &McpToolPin) -> String {
    let approved = pin.approved.as_ref().unwrap_or(&pin.seen);
    let text = approved.get("description").and_then(Value::as_str).unwrap_or_default();
    text.trim().chars().take(MAX_SAID).collect()
}

impl Hub {
    async fn known_tools(&self) -> Result<Known, HubError> {
        let mut specs: BTreeMap<String, ToolSpec> = ranzip_core::ToolRegistry::list(&*self.registry)
            .into_iter()
            // A reserved tool is for a run of Ranzip itself: no agent can be given it.
            .filter(|spec| !spec.id.starts_with("mcp.") && !spec.reserved)
            .map(|spec| (spec.id.clone(), spec))
            .collect();
        let mut servers = Vec::new();
        for server in self.servers().await? {
            let pins = self.store.tool_pins(&self.tenant, server.id).await?;
            for spec in pins.iter().filter_map(|pin| ranzip_mcp::pinned_spec(&server.name, pin)) {
                specs.insert(spec.id.clone(), spec);
            }
            servers.push((server, pins));
        }
        Ok(Known { specs, servers })
    }

    /// Everything an agent can be given.
    pub async fn access_catalog(&self) -> Result<AccessCatalog, HubError> {
        let known = self.known_tools().await?;
        let servers = known
            .servers
            .iter()
            .map(|(server, pins)| {
                let mut tools: Vec<CatalogTool> = pins
                    .iter()
                    .filter_map(|pin| {
                        let spec = ranzip_mcp::pinned_spec(&server.name, pin)?;
                        Some(CatalogTool { description: said(pin), ..CatalogTool::from(&spec) })
                    })
                    .collect();
                tools.sort_by(|a, b| a.id.cmp(&b.id));
                let waiting_review = pins.iter().filter(|p| p.listed && !p.usable()).count();
                CatalogServer { name: server.name.clone(), enabled: server.enabled, tools, waiting_review }
            })
            .collect();
        let tools = known.specs.values().filter(|s| !s.id.starts_with("mcp.")).map(CatalogTool::from).collect();
        Ok(AccessCatalog { servers, tools })
    }

    /// What this definition, saved or not, amounts to. `projects` are the keys there are.
    pub async fn review_access(
        &self,
        spec: &AgentSpec,
        projects: &[String],
        engine: &Engine,
    ) -> Result<AccessReview, HubError> {
        let known = self.known_tools().await?;
        let connections = self.connections().await?;
        let mut problems = Vec::new();
        let mut usable = spec.clone();
        usable.tools.clear();
        usable.access.clear();
        for entry in &spec.tools {
            match validate_tool_pattern(entry) {
                Err(why) => problems.push(problem("tools", entry, ProblemKind::Invalid, why)),
                Ok(()) => {
                    usable.tools.push(entry.clone());
                    problems.extend(unmatched("tools", entry, &known));
                }
            }
        }
        for entry in &spec.access {
            if let Err(why) = compile_entry(entry) {
                problems.push(problem("access", entry, ProblemKind::Invalid, why));
                continue;
            }
            let missing = self.missing(entry, &known, &connections, projects).await?;
            // What points at nothing reaches nothing. A server that is off is still reached, and its tools are shown blocked.
            if missing.as_ref().is_none_or(|p| p.kind == ProblemKind::ServerOff) {
                usable.access.push(entry.clone());
            }
            problems.extend(missing);
        }
        if let Some(permissions) = &spec.permissions {
            for (list, entries) in [
                ("always_ask", &permissions.always_ask),
                ("always_allow", &permissions.always_allow),
                ("never", &permissions.never),
            ] {
                for entry in entries {
                    match validate_tool_pattern(entry) {
                        Err(why) => problems.push(problem(list, entry, ProblemKind::Invalid, why)),
                        Ok(()) => problems.extend(unmatched(list, entry, &known)),
                    }
                }
            }
        }

        let grants = ranzip_agents::agent_grants(&usable).map_err(|e| HubError::new(e.to_string()))?;
        let now = Timestamp(0);
        let agent = Agent {
            id: AgentId::new(),
            tenant: self.tenant.clone(),
            slug: usable.slug.clone(),
            current_version: 1,
            archived: false,
            created_at: now,
            updated_at: now,
        };
        let version = AgentVersion {
            agent: agent.id,
            version: 1,
            hash: usable.hash(),
            spec: usable,
            note: None,
            created_at: now,
        };
        let binding = AgentBinding::of(&agent, &version);
        let new = NewExecution {
            tenant: Some(self.tenant.clone()),
            request: TaskRequest { prompt: "review".into(), model: "review".into(), ..TaskRequest::default() },
            grants,
            agent: Some(binding),
            ..NewExecution::default()
        };
        let execution = Execution::new(ExecutionId::new(), new, now);
        let arguments = json!({});
        let mut tools = Vec::new();
        for tool in known.specs.values() {
            let off = execution.agent.as_ref().is_some_and(|a| a.forbids(&tool.id));
            if off {
                tools.push(ToolOutcome { id: tool.id.clone(), outcome: Outcome::Off, why: None });
                continue;
            }
            if !execution.grants.allows(&Permission::use_tool(&tool.id)) {
                continue;
            }
            if let Some(server) = known.off_server(&tool.id) {
                let why = Some(format!("The server {server} is turned off."));
                tools.push(ToolOutcome { id: tool.id.clone(), outcome: Outcome::Blocked, why });
                continue;
            }
            let request = PolicyRequest { execution: &execution, tool, arguments: &arguments };
            let (outcome, why) = match engine.evaluate(&request) {
                PolicyDecision::Allow | PolicyDecision::AllowUnattended { .. } => (Outcome::Runs, None),
                PolicyDecision::RequireApproval { .. } => (Outcome::Asks, None),
                PolicyDecision::Suggest { .. } => (Outcome::Proposes, None),
                PolicyDecision::Queue { .. } => (Outcome::Queues, None),
                PolicyDecision::Deny { reason } => (Outcome::Blocked, Some(reason)),
            };
            tools.push(ToolOutcome { id: tool.id.clone(), outcome, why });
        }
        Ok(AccessReview { tools, problems })
    }

    /// What a well-formed access entry points at that is not there.
    async fn missing(
        &self,
        entry: &str,
        known: &Known,
        connections: &[Connection],
        projects: &[String],
    ) -> Result<Option<AccessProblem>, HubError> {
        let Some((family, rest)) = entry.split_once(':') else { return Ok(None) };
        let name = rest.strip_suffix(":write").unwrap_or(rest);
        let has = |kinds: &[ConnectionKind]| connections.iter().any(|c| kinds.contains(&c.kind));
        let found = |kind: ProblemKind, detail: &str| Some(problem("access", entry, kind, detail.to_string()));
        Ok(match family {
            "mcp" => match known.servers.iter().find(|(s, _)| s.name == rest) {
                None => found(ProblemKind::MissingServer, rest),
                Some((server, _)) if !server.enabled => found(ProblemKind::ServerOff, rest),
                Some(_) => None,
            },
            "agent" if rest != "*" => {
                let slug = ranzip_core::AgentSlug::new(rest).map_err(HubError::new)?;
                match self.agents.agent_by_slug(&self.tenant, &slug).await? {
                    Some(_) => None,
                    None => found(ProblemKind::MissingAgent, rest),
                }
            }
            "project" if !projects.iter().any(|key| key == name) => found(ProblemKind::MissingProject, name),
            "db" if name != "*" => {
                let database = |c: &&Connection| matches!(c.kind, ConnectionKind::Postgres | ConnectionKind::Sqlite);
                match connections.iter().filter(database).any(|c| c.name == name) {
                    true => None,
                    false => found(ProblemKind::MissingConnection, name),
                }
            }
            "db" if !has(&[ConnectionKind::Postgres, ConnectionKind::Sqlite]) => {
                found(ProblemKind::MissingConnection, "database")
            }
            "repo" => {
                let kinds: &[ConnectionKind] = if rest.starts_with("github:") {
                    &[ConnectionKind::Github]
                } else if rest.starts_with("gitlab:") {
                    &[ConnectionKind::Gitlab]
                } else {
                    &[ConnectionKind::Github, ConnectionKind::Gitlab]
                };
                match has(kinds) {
                    true => None,
                    false => found(ProblemKind::MissingConnection, "repository"),
                }
            }
            "jira" if !has(&[ConnectionKind::Jira]) => found(ProblemKind::MissingConnection, "Jira"),
            "chat" if rest.starts_with("slack:") && !has(&[ConnectionKind::Slack]) => {
                found(ProblemKind::MissingConnection, "Slack")
            }
            "chat" if rest.starts_with("discord:") && !has(&[ConnectionKind::Discord]) => {
                found(ProblemKind::MissingConnection, "Discord")
            }
            _ => None,
        })
    }
}

fn problem(list: &'static str, entry: &str, kind: ProblemKind, detail: String) -> AccessProblem {
    AccessProblem { list, entry: entry.to_string(), kind, detail }
}

/// What is wrong with a tool pattern that no known tool answers to.
fn unmatched(list: &'static str, entry: &str, known: &Known) -> Option<AccessProblem> {
    let pattern = [entry.to_string()];
    if let Some(server) = known.off_server(entry) {
        return Some(problem(list, entry, ProblemKind::ServerOff, server.to_string()));
    }
    if known.specs.keys().any(|id| lists_tool(&pattern, id)) || lists_tool(&pattern, delegation::TOOL) {
        return None;
    }
    if let Some((server, _)) = entry.strip_prefix("mcp.").and_then(|rest| rest.split_once('.')) {
        let Some((_, pins)) = known.servers.iter().find(|(s, _)| s.name == server) else {
            return Some(problem(list, entry, ProblemKind::MissingServer, server.to_string()));
        };
        let waiting = pins.iter().filter(|p| p.listed && !p.usable());
        if waiting.into_iter().any(|p| lists_tool(&pattern, &ranzip_mcp::tool_id(server, &p.tool))) {
            return Some(problem(list, entry, ProblemKind::Unreviewed, server.to_string()));
        }
    }
    Some(problem(list, entry, ProblemKind::UnknownTool, entry.to_string()))
}
