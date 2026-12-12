//! The outbox of a piece of work (ADR-0103).
//!
//! A work that runs contained asks nobody anything, and nothing it does leaves the computer by itself. What would leave it (a push, a
//! pull request, a message, a call to a web address, a write to a database or to a server of another program) is not done: it is
//! **queued**. The agent is told so, and goes on. The person reads the queue at the end, with the changes, and sends what they choose.
//!
//! The rules that make that safe are here, with no I/O:
//!
//! - an item is stored with the exact tool and arguments (and their hash) the agent asked for, and is sent as that and nothing else;
//! - only an item that is `pending` can be sent, and it is moved to `releasing` first, in one step that only one caller wins, so it
//!   is sent once; one found in `releasing` after a crash is **not** sent again, the person is told it may have been sent;
//! - queueing is idempotent for one call, so a run that is replayed after a crash queues it once.

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::error::Result;
use crate::ids::{ExecutionId, OutboxId, TenantId, WorkId};
use crate::time::Timestamp;
use crate::tool::{ToolSource, ToolSpec};

/// The longest result or error kept with an item, in characters.
pub const OUTBOX_RESULT_CHARS: usize = 2_000;

/// Where an item stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum OutboxState {
    /// Waiting for the person.
    Pending,
    /// The person chose to send it and it is being sent. Found like this after a crash, it may or may not have gone out.
    Releasing,
    /// It was sent.
    Sent,
    /// It was refused before anything was called (the tool is gone, the arguments do not fit it, a standing refusal): nothing went out, and it
    /// can be sent again. A failure after the call was made is not this: it stays `Releasing`, in doubt, until a person says.
    Failed,
    /// The person chose not to send it.
    Discarded,
}

impl OutboxState {
    /// The word for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Releasing => "releasing",
            Self::Sent => "sent",
            Self::Failed => "failed",
            Self::Discarded => "discarded",
        }
    }

    /// Whether it can still be sent or discarded by a person.
    pub fn is_open(self) -> bool {
        matches!(self, Self::Pending | Self::Failed)
    }
}

/// One thing the agents asked to do that leaves the computer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OutboxItem {
    /// Its id.
    pub id: OutboxId,
    /// The work it belongs to.
    pub work: WorkId,
    /// The run that asked, and the call.
    pub execution: ExecutionId,
    /// The call's id in that run.
    pub call_id: String,
    /// The agent that asked, when an agent made the run.
    pub agent: Option<String>,
    /// The tool, as the agent called it.
    pub tool: String,
    /// The exact arguments. Never changed after it is queued.
    pub arguments: Value,
    /// `call_hash(tool, arguments)`: what the person releases is bound to it.
    pub call_hash: String,
    /// A line that says what it would do, written by the tool, for the person to read.
    pub preview: String,
    /// Where it stands.
    pub state: OutboxState,
    /// When it was queued.
    pub queued_at: Timestamp,
    /// When the person last decided it.
    pub decided_at: Option<Timestamp>,
    /// Who.
    pub decided_by: Option<String>,
    /// What the tool answered when it was sent (cut to [`OUTBOX_RESULT_CHARS`]).
    pub result: Option<String>,
    /// Why it failed, or the note that it may have gone out.
    pub error: Option<String>,
}

impl OutboxItem {
    /// The short form people type: the first eight characters of the id.
    pub fn short(&self) -> String {
        self.id.to_string().chars().take(8).collect()
    }
}

/// What the runtime gives the outbox when an agent's call is queued.
#[derive(Clone, Debug, PartialEq)]
pub struct QueuedItem {
    /// The tenant.
    pub tenant: TenantId,
    /// The work (the run's metadata names it).
    pub work: WorkId,
    /// The run.
    pub execution: ExecutionId,
    /// The call.
    pub call_id: String,
    /// The agent.
    pub agent: Option<String>,
    /// The tool.
    pub tool: String,
    /// The arguments.
    pub arguments: Value,
    /// The hash of both.
    pub call_hash: String,
    /// What it would do.
    pub preview: String,
    /// When.
    pub at: Timestamp,
}

/// Where queued calls are kept. The runtime only ever adds to it; releasing belongs to the work service and to a person.
#[async_trait]
pub trait OutboxSink: Send + Sync {
    /// Keep a call. Queueing the same call of the same run again returns the item that is there: it is not queued twice.
    async fn queue(&self, item: QueuedItem) -> Result<OutboxItem>;
}

/// The store of the outbox.
#[async_trait]
pub trait OutboxStore: OutboxSink {
    /// The items of one work, oldest first.
    async fn items(&self, tenant: &TenantId, work: WorkId) -> Result<Vec<OutboxItem>>;
    /// One item.
    async fn item(&self, tenant: &TenantId, id: OutboxId) -> Result<Option<OutboxItem>>;
    /// Move an item from one of the states in `from` to `to`, in one step that fails (returns `None`) when the item is in none of them,
    /// so that of two callers only one wins. `result` and `error` are kept (cut to [`OUTBOX_RESULT_CHARS`]).
    #[allow(clippy::too_many_arguments)]
    async fn transition(
        &self,
        tenant: &TenantId,
        id: OutboxId,
        from: &[OutboxState],
        to: OutboxState,
        by: &str,
        at: Timestamp,
        result: Option<String>,
        error: Option<String>,
    ) -> Result<Option<OutboxItem>>;
    /// How many items of a work are open (`pending` or `failed`), and how many are in doubt (`releasing`).
    async fn counts(&self, tenant: &TenantId, work: WorkId) -> Result<(u32, u32)>;
}

/// Tools that carry the names of the families that leave the computer, but keep what they do inside Ranzip's own records.
const STAYS_INSIDE: &[&str] = &["memory.remember", "tasks.move"];

/// Whether a call to this tool leaves the computer, or changes what lives elsewhere (ADR-0103): the tool says it reaches outside and
/// changes something, it is one the envelope never lets run unattended (a push, a message, a call to a web address, a write to a
/// database, a tool of a server of another program), or it comes from an integration or a server and does not say it only reads.
///
/// `exec.fetch` is not here: it is how dependencies come in, not something that goes out, and it is refused inside a work instead.
pub fn outbound(spec: &ToolSpec) -> bool {
    // The tools of the copy are not something to send even when one of them reaches the network (the install of packages) or cannot be
    // kept inside (a command where nothing confines it): the policy has its own answers for those.
    if spec.id == crate::envelope::FETCH_TOOL
        || STAYS_INSIDE.contains(&spec.id.as_str())
        || crate::envelope::lifted_by_envelope(&spec.id)
    {
        return false;
    }
    if spec.annotations.read_only {
        return false;
    }
    crate::envelope::never_unattended(&spec.id)
        || spec.annotations.open_world
        || matches!(spec.source, ToolSource::Mcp { .. } | ToolSource::Integration { .. })
}

/// What the call names as its target, for the tools whose target is in their arguments: the permissions of which **one** must be held for
/// the call to go where it says. The tool checks its own target again when it runs; this lets the agent hear at once that the outbox does
/// not name it, instead of at the end. `None` for a tool whose target is not in its arguments (a server's tool, a ticket system): the
/// outbox then only has to name the tool.
pub fn target_of(tool: &str, arguments: &Value) -> Option<Vec<crate::permission::Permission>> {
    use crate::permission::{Action, Permission};
    let text = |key: &str| arguments.get(key).and_then(Value::as_str).unwrap_or_default();
    match tool {
        "git.push" => {
            Some(vec![Permission::new(Action::Write, format!("git-push:{}/{}", text("remote"), text("branch")))])
        }
        "http.request" => {
            let rest = text("url").split_once("://").map_or("", |(_, rest)| rest);
            let authority = rest.split(['/', '?', '#']).next().unwrap_or_default().to_ascii_lowercase();
            let host = authority
                .rsplit_once(':')
                .filter(|(_, port)| port.bytes().all(|b| b.is_ascii_digit()))
                .map_or(authority.as_str(), |(host, _)| host);
            if authority.is_empty() || authority.contains('@') {
                return Some(Vec::new());
            }
            let mut any = vec![Permission::new(Action::Network, format!("http:{authority}"))];
            if host != authority {
                any.push(Permission::new(Action::Network, format!("http:{host}")));
            }
            Some(any)
        }
        "slack.send_message" => {
            let channel = text("channel").trim_start_matches('#');
            Some(vec![
                Permission::new(Action::Write, format!("slack:{channel}")),
                Permission::new(Action::Write, format!("slack:#{channel}")),
            ])
        }
        "github.create_pull_request" => Some(vec![Permission::new(Action::Write, format!("github:{}", text("repo")))]),
        "gitlab.create_merge_request" => Some(vec![Permission::new(Action::Write, format!("gitlab:{}", text("repo")))]),
        "discord.send_message" => Some(vec![Permission::new(Action::Write, format!("discord:{}", text("channel_id")))]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::tool::ToolAnnotations;

    fn tool(id: &str, annotations: ToolAnnotations, source: ToolSource) -> ToolSpec {
        let mut spec = ToolSpec::new(id, id, "x", json!({"type": "object"}));
        spec.annotations = annotations;
        spec.source = source;
        spec
    }

    fn writes() -> ToolAnnotations {
        ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: false }
    }

    #[test]
    fn what_leaves_the_computer_is_outbound_and_what_stays_in_the_copy_is_not() {
        let open = ToolAnnotations { open_world: true, ..writes() };
        for id in [
            "git.push",
            "slack.send_message",
            "github.create_pull_request",
            "http.request",
            "webhook.send",
            "db.execute",
        ] {
            assert!(outbound(&tool(id, open, ToolSource::Builtin)), "{id}");
        }
        // Whatever the tool says about itself, these ids are on the list of what never runs unattended.
        assert!(outbound(&tool("slack.send_message", writes(), ToolSource::Builtin)));
        assert!(outbound(&tool("mcp.firefly.comment", writes(), ToolSource::Mcp { server: "firefly".into() })));
        assert!(outbound(&tool("jira.comment", writes(), ToolSource::Integration { connection: None })));
        for id in ["workspace.write", "exec.run", "git.commit", "scratch.write", "work.deliver"] {
            assert!(!outbound(&tool(id, writes(), ToolSource::Builtin)), "{id}");
        }
        // A read is not something that goes out, whatever server it comes from.
        assert!(!outbound(&tool(
            "mcp.firefly.get",
            ToolAnnotations::safe_read(),
            ToolSource::Mcp { server: "firefly".into() }
        )));
        // The two that carry the name of a family but stay in Ranzip's records, and the fetch of dependencies.
        for id in ["memory.remember", "tasks.move", "exec.fetch"] {
            assert!(!outbound(&tool(id, open, ToolSource::Builtin)), "{id}");
        }
    }

    #[test]
    fn the_target_of_a_call_is_what_its_arguments_name_and_a_malformed_one_names_nothing_that_could_be_held() {
        use crate::permission::{Action, Grants, Permission};
        let held = Grants::new(vec![
            Permission::new(Action::Write, "git-push:origin/feat/*"),
            Permission::new(Action::Network, "http:hooks.example.com"),
            Permission::new(Action::Write, "slack:releases"),
        ]);
        let allowed = |tool: &str, arguments: Value| {
            let any = target_of(tool, &arguments).expect("the tool names its target");
            any.iter().any(|p| held.allows(p))
        };
        assert!(allowed("git.push", json!({"remote": "origin", "branch": "feat/a"})));
        assert!(!allowed("git.push", json!({"remote": "origin", "branch": "main"})));
        assert!(!allowed("git.push", json!({"remote": "other", "branch": "feat/a"})));
        assert!(allowed("http.request", json!({"url": "https://hooks.example.com/x?y=1"})));
        assert!(
            allowed("http.request", json!({"url": "https://hooks.example.com:8443/x"})),
            "the host is held, so any port of it is"
        );
        assert!(!allowed("http.request", json!({"url": "https://evil.example.com/x"})));
        assert!(
            !allowed("http.request", json!({"url": "https://hooks.example.com@evil.example.com/"})),
            "a name before the @ is not the host"
        );
        assert!(!allowed("http.request", json!({"url": "not a url"})));
        assert!(!allowed("http.request", json!({})));
        assert!(allowed("slack.send_message", json!({"channel": "#releases", "text": "x"})));
        assert!(!allowed("slack.send_message", json!({"channel": "#general", "text": "x"})));
        assert!(target_of("mcp.firefly.comment", &json!({})).is_none());
    }

    #[test]
    fn only_an_open_item_can_be_sent_or_discarded() {
        use OutboxState::*;
        assert!(Pending.is_open() && Failed.is_open());
        assert!(!Releasing.is_open() && !Sent.is_open() && !Discarded.is_open());
        assert_eq!(Releasing.as_str(), "releasing");
    }
}
