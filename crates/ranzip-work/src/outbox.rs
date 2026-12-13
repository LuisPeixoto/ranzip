//! Sending what a work kept in its outbox (ADR-0103).
//!
//! The agents of a contained work never send anything: what would leave the computer waits, exactly as asked. This is where a **person**
//! sends it, at the end, with the changes in front of them. The rules, all of them tested:
//!
//! - an item is sent as it was stored, and only if the hash the person was shown is the one it has;
//! - it moves from `pending` (or `failed`) to `releasing` in one step that only one caller wins, then to `sent` or `failed`, so it is
//!   sent once; one found in `releasing` was being sent when the program stopped and **may have gone out**: it is never sent again by
//!   itself, the person says whether it did;
//! - what it may reach is read again when it is sent: the envelope's outbox, the standing refusals of the policy and the tool's own
//!   check of its target, so a rule changed since the agent asked applies;
//! - nothing here is done by an agent, the coordinator, a mode or an MCP client: these methods are called only by the interfaces that
//!   have a person in front of them.

use std::path::PathBuf;
use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    Error, Grants, OutboxId, OutboxItem, OutboxState, PolicyEngine, Result, TenantId, ToolCallId, ToolContext,
    ToolRegistry, WorkEventKind, WorkId, call_hash,
};
use ranzip_runtime::{CallError, ToolExecutor};
use serde_json::Value;
use tokio_util::sync::CancellationToken;

use crate::service::WorkService;

/// Why an item was not sent, and whether the call may nonetheless have gone out.
#[derive(Clone, Debug, PartialEq)]
pub struct SendFailure {
    /// What went wrong, as a sentence.
    pub message: String,
    /// The call was made and then timed out, was cancelled or answered in a way that cannot be read: it may have reached its target.
    /// Such an item is never offered again by itself; a person says whether it went out.
    pub may_have_gone: bool,
}

impl SendFailure {
    /// Known not to have gone out: nothing was called, or the tool itself said it failed.
    pub fn refused(message: impl Into<String>) -> Self {
        Self { message: message.into(), may_have_gone: false }
    }
}

/// What actually sends an item: one call of a tool, with exactly the grants it is given.
#[async_trait]
pub trait OutboxRunner: Send + Sync {
    /// Run the tool of `item` with `grants`, in `workspace`. The answer is what the tool said, or why it did not send.
    async fn send(
        &self,
        item: &OutboxItem,
        grants: &Grants,
        workspace: Option<PathBuf>,
    ) -> std::result::Result<Value, SendFailure>;

    /// Whether the tool exists here, so a work is not started on an outbox that could never be sent.
    fn knows(&self, _tool: &str) -> bool {
        true
    }
}

/// Sends through the tools of the program, held to the standing refusals of its policy.
pub struct RegistryRunner {
    registry: Arc<dyn ToolRegistry>,
    policy: Arc<dyn PolicyEngine>,
    tenant: TenantId,
}

impl RegistryRunner {
    /// A runner over the program's tools and policy.
    pub fn new(registry: Arc<dyn ToolRegistry>, policy: Arc<dyn PolicyEngine>, tenant: TenantId) -> Self {
        Self { registry, policy, tenant }
    }
}

#[async_trait]
impl OutboxRunner for RegistryRunner {
    fn knows(&self, tool: &str) -> bool {
        // A grant can name a family (`slack.*`): it is known when some tool of it is there.
        match tool.strip_suffix('*') {
            Some(prefix) => self.registry.list().iter().any(|spec| spec.id.starts_with(prefix)),
            None => self.registry.get(tool).is_some(),
        }
    }

    async fn send(
        &self,
        item: &OutboxItem,
        grants: &Grants,
        workspace: Option<PathBuf>,
    ) -> std::result::Result<Value, SendFailure> {
        let tool = self
            .registry
            .get(&item.tool)
            .ok_or_else(|| SendFailure::refused(format!("The tool {} is not available any more.", item.tool)))?;
        let spec = tool.spec();
        // The same checks a call of an agent gets: the arguments are checked against the schema, and what the policy always refuses is.
        ToolExecutor::validate_arguments(spec, &item.arguments).map_err(|e| SendFailure::refused(e.to_string()))?;
        if let Some(reason) = self.policy.standing_denial(spec, grants) {
            return Err(SendFailure::refused(reason));
        }
        let context = ToolContext {
            execution_id: item.execution,
            root: None,
            tenant: self.tenant.clone(),
            call_id: ToolCallId(format!("outbox-{}", item.short())),
            grants: grants.clone(),
            cancel: CancellationToken::new(),
            workspace_root: workspace,
            conversation: None,
            agent: None,
            host: None,
        };
        ToolExecutor::run(&*tool, &context, item.arguments.clone()).await.map_err(|error| SendFailure {
            // Once the call was made, nothing a tool reports says it did not arrive: a timeout, a cancel, an answer that cannot be read, but
            // also a "failed" or a "retry" that is a connection lost while reading the reply to a request that was received. Only a
            // refusal of the arguments, which is before the call, is known not to have gone out.
            may_have_gone: !matches!(error, CallError::InvalidArguments { .. }),
            // What a tool says about a failure may echo what it was given: a person's screen and the record never keep a secret.
            message: ranzip_core::redact_text(&error.to_string()),
        })
    }
}

/// What a person chose to send, as the person saw it: the item and the hash of the call.
#[derive(Clone, Debug)]
pub struct Release {
    /// The item.
    pub item: OutboxId,
    /// The hash of the call that was shown. It must be the item's.
    pub call_hash: String,
}

/// What came of one item.
#[derive(Clone, Debug, PartialEq)]
pub struct Released {
    /// The item.
    pub item: OutboxId,
    /// Where it stands now.
    pub state: OutboxState,
    /// What the tool said, or why it was not sent.
    pub said: String,
}

impl WorkService {
    /// Keep what leaves the computer in this store, and send it with this runner.
    pub fn set_outbox(&self, store: Option<Arc<dyn ranzip_core::OutboxStore>>, runner: Option<Arc<dyn OutboxRunner>>) {
        *self.outbox.lock() = store;
        *self.runner.lock() = runner;
    }

    pub(crate) fn outbox_store(&self) -> Result<Arc<dyn ranzip_core::OutboxStore>> {
        self.outbox.lock().clone().ok_or_else(|| Error::InvalidInput("This program keeps no outbox.".into()))
    }

    /// What waits (or waited) in the outbox of a work, oldest first.
    pub async fn outbox(&self, id: WorkId) -> Result<Vec<OutboxItem>> {
        self.get(id).await?;
        self.outbox_store()?.items(self.tenant(), id).await
    }

    /// How many items are open and how many are in doubt, for the screens that only count.
    ///
    /// A program with nothing to send from (a test) has no outbox and counts as empty; any other failure of the store is an error,
    /// never "nothing waits".
    pub async fn outbox_counts(&self, id: WorkId) -> Result<(u32, u32)> {
        let Some(store) = self.outbox.lock().clone() else { return Ok((0, 0)) };
        store.counts(self.tenant(), id).await
    }

    /// Send what a **person** chose, one by one. A refusal of one item does not stop the others. `by` says who: it is written on every
    /// item and on the journal, and it is never empty.
    pub async fn release(&self, id: WorkId, chosen: Vec<Release>, by: &str) -> Result<Vec<Released>> {
        let by = by.trim();
        if by.is_empty() || by.chars().count() > 128 || ranzip_core::access_request::claims_to_be_an_agent(by) {
            return Err(Error::InvalidInput("Say who is sending these (1 to 128 characters, a person's name).".into()));
        }
        let work = self.get(id).await?;
        if work.stage.is_design() {
            return Err(Error::InvalidInput(
                "This work has not started its build: there is nothing to deliver or send before you press Start."
                    .into(),
            ));
        }
        if work.status == ranzip_core::WorkStatus::Running {
            return Err(Error::InvalidInput(
                "This work is still running, so what it asked to send is not final. Send it when the work has finished.".into(),
            ));
        }
        let store = self.outbox_store()?;
        let runner = self
            .runner
            .lock()
            .clone()
            .ok_or_else(|| Error::InvalidInput("This program cannot send what an outbox holds.".into()))?;
        let space = work.workspace.clone();
        let delivered = work.deliverable.as_ref().is_some_and(|d| d.delivered_at.is_some());
        // What the outbox may reach is read from the envelope now, not from what it was when the agent asked.
        let reach = {
            let mut all = work.envelope.outbox_grants().map_err(Error::InvalidInput)?;
            for permission in work.envelope.outbox_tools().iter() {
                all = all.with(permission.clone());
            }
            all
        };
        let mut done = Vec::new();
        for choice in chosen {
            let item = match store.item(self.tenant(), choice.item).await {
                Ok(Some(item)) => item,
                Ok(None) => {
                    done.push(Released {
                        item: choice.item,
                        state: OutboxState::Failed,
                        said: "There is no such item.".into(),
                    });
                    continue;
                }
                // Nothing was sent for this one, and what was sent for the ones before it is still told.
                Err(why) => {
                    done.push(Released {
                        item: choice.item,
                        state: OutboxState::Failed,
                        said: format!("It could not be read, so it was not sent: {why}"),
                    });
                    continue;
                }
            };
            let state_now = |said: String| Released { item: item.id, state: item.state, said };
            if item.work != id {
                done.push(state_now("This item belongs to another work.".into()));
                continue;
            }
            // What was shown is what is sent: the hash the person saw must be the item's, and the item's must be the call it holds.
            if choice.call_hash != item.call_hash || call_hash(&item.tool, &item.arguments) != item.call_hash {
                done.push(state_now("The call is not the one that was shown, so it was not sent.".into()));
                continue;
            }
            if item.state == OutboxState::Releasing {
                done.push(state_now(
                    "This was being sent when the program stopped, so it may already have gone out. Check where it was going, then say whether it was sent.".into(),
                ));
                continue;
            }
            if !item.state.is_open() {
                done.push(state_now(format!("This is already {}.", item.state.as_str())));
                continue;
            }
            if item.tool.starts_with("git.") && !delivered {
                done.push(state_now("Take the branch into your repository first: a push sends it from there.".into()));
                continue;
            }
            let at = self.now();
            let claimed = match store
                .transition(
                    self.tenant(),
                    item.id,
                    &[OutboxState::Pending, OutboxState::Failed],
                    OutboxState::Releasing,
                    by,
                    at,
                    None,
                    None,
                )
                .await
            {
                Ok(Some(claimed)) => claimed,
                Ok(None) => {
                    done.push(state_now("Somebody else is sending this, or sent it.".into()));
                    continue;
                }
                Err(why) => {
                    done.push(state_now(format!("It could not be claimed, so it was not sent: {why}")));
                    continue;
                }
            };
            let workspace = space.as_ref().map(|s| PathBuf::from(&s.repository));
            let answer = runner.send(&claimed, &reach, workspace).await;
            let at = self.now();
            // The call is made, so whatever happens next is told to the person: a store that fails now must not hide what went out.
            let (to, said, result, error, doubt) = match answer {
                Ok(value) => {
                    let text = ranzip_core::redact(value).to_string();
                    (OutboxState::Sent, text.clone(), Some(text), None, false)
                }
                Err(failure) if failure.may_have_gone => (
                    OutboxState::Releasing,
                    format!(
                        "{} It may have gone out: check where it was going, then say whether it was sent.",
                        failure.message
                    ),
                    None,
                    Some(failure.message),
                    true,
                ),
                Err(failure) => (OutboxState::Failed, failure.message.clone(), None, Some(failure.message), false),
            };
            let kept =
                store.transition(self.tenant(), item.id, &[OutboxState::Releasing], to, by, at, result, error).await;
            let (state, said) = match kept {
                Ok(Some(k)) => (k.state, said),
                Ok(None) => (
                    OutboxState::Releasing,
                    format!(
                        "Its state changed while it was being sent, so check it before trusting this answer: {said}"
                    ),
                ),
                Err(why) => (
                    OutboxState::Releasing,
                    format!("The result could not be written down ({why}); it may have gone out. {said}"),
                ),
            };
            let line = if doubt {
                format!("{} tried to send {}: it may have gone out.", by, item.preview)
            } else {
                format!("{} sent {}: {}", by, item.preview, state.as_str())
            };
            self.note(id, WorkEventKind::Note, &line).await;
            done.push(Released { item: item.id, state, said });
        }
        Ok(done)
    }

    /// Refuse, before anything is written, an item that is not this work's: a person's word about an item counts only through the
    /// work it belongs to.
    async fn owned_by(
        store: &Arc<dyn ranzip_core::OutboxStore>,
        tenant: &TenantId,
        work: WorkId,
        item: OutboxId,
    ) -> Result<()> {
        match store.item(tenant, item).await? {
            Some(found) if found.work == work => Ok(()),
            Some(_) => Err(Error::InvalidInput("This item belongs to another work.".into())),
            None => Err(Error::InvalidInput("There is no such item.".into())),
        }
    }

    /// Throw away everything that still waits, when the copy it came from is gone.
    pub(crate) async fn discard_open_items(&self, id: WorkId) {
        let Ok(store) = self.outbox_store() else { return };
        let items = match store.items(self.tenant(), id).await {
            Ok(items) => items,
            Err(why) => {
                tracing::warn!(work = %id, %why, "could not read the outbox to discard what waits for a copy that is gone");
                return;
            }
        };
        for item in items.into_iter().filter(|i| i.state.is_open()) {
            let at = self.now();
            if let Err(why) = store
                .transition(
                    self.tenant(),
                    item.id,
                    &[OutboxState::Pending, OutboxState::Failed],
                    OutboxState::Discarded,
                    "Ranzip",
                    at,
                    None,
                    Some("The copy of the work was removed.".into()),
                )
                .await
            {
                tracing::warn!(work = %id, item = %item.id, %why, "could not discard an item of a copy that is gone");
            }
        }
    }

    /// Choose not to send an item. Only an open one (not yet sent, not being sent) can be thrown away.
    pub async fn discard_item(&self, id: WorkId, item: OutboxId, by: &str) -> Result<OutboxItem> {
        let by = by.trim();
        if by.is_empty() || by.chars().count() > 128 || ranzip_core::access_request::claims_to_be_an_agent(by) {
            return Err(Error::InvalidInput(
                "Say who is discarding this (1 to 128 characters, a person's name).".into(),
            ));
        }
        self.get(id).await?;
        let store = self.outbox_store()?;
        Self::owned_by(&store, self.tenant(), id, item).await?;
        let at = self.now();
        let kept = store
            .transition(
                self.tenant(),
                item,
                &[OutboxState::Pending, OutboxState::Failed],
                OutboxState::Discarded,
                by,
                at,
                None,
                None,
            )
            .await?
            .ok_or_else(|| {
                Error::InvalidInput("This item is not waiting any more, so it cannot be thrown away.".into())
            })?;
        self.note(id, WorkEventKind::Note, &format!("{by} discarded {}.", kept.preview)).await;
        Ok(kept)
    }

    /// An item that was being sent when the program stopped: the person says whether it went out. If it did not, it can be sent again.
    pub async fn settle_in_doubt(&self, id: WorkId, item: OutboxId, was_sent: bool, by: &str) -> Result<OutboxItem> {
        let by = by.trim();
        if by.is_empty() || by.chars().count() > 128 || ranzip_core::access_request::claims_to_be_an_agent(by) {
            return Err(Error::InvalidInput("Say who is answering (1 to 128 characters, a person's name).".into()));
        }
        self.get(id).await?;
        let store = self.outbox_store()?;
        Self::owned_by(&store, self.tenant(), id, item).await?;
        let (to, note) = if was_sent {
            (OutboxState::Sent, Some("The person said it had gone out.".to_string()))
        } else {
            (OutboxState::Failed, Some("The person said it had not gone out.".to_string()))
        };
        let (result, error) = if was_sent { (note, None) } else { (None, note) };
        let kept = store
            .transition(self.tenant(), item, &[OutboxState::Releasing], to, by, self.now(), result, error)
            .await?
            .ok_or_else(|| Error::InvalidInput("This item was not in doubt.".into()))?;
        self.note(
            id,
            WorkEventKind::Note,
            &format!("{by} said {} {}.", kept.preview, if was_sent { "was sent" } else { "was not sent" }),
        )
        .await;
        Ok(kept)
    }
}
