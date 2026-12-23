//! The engine: creates, controls and recovers executions. The loop that drives one execution is in `run.rs`.

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;
use std::time::Duration;

use async_trait::async_trait;
use futures_util::FutureExt;
use futures_util::stream::BoxStream;
use parking_lot::Mutex;
use ranzip_core::PermissionMode;
use ranzip_core::{
    AppSettings, Approval, ApprovalDecision, ApprovalId, ApprovalStatus, Borrowed, ChildResult, Clock, Commit,
    ContextBuilder, ContextSettings, CreateOutcome, DelegateRequest, DelegateTask, DelegationPlanner, Error, EventKind,
    EventPublisher, Execution, ExecutionDetail, ExecutionEngine, ExecutionEvent, ExecutionId, ExecutionRepository,
    ExecutionScheduler, ExecutionState, InvalidTransition, ListFilter, MAX_DEPTH, MAX_DESCENDANTS, ModelGateway,
    NewEvent, NewExecution, NoCalibration, PlanContext, PolicyDecision, PolicyEngine, PolicyRequest, RecoveryReport,
    Replan, ReplanRequest, Replay, ReplayTools, Result, ResultValidator, Retry, SettingsCell, StayReason, SystemClock,
    TenantId, Timestamp, TokenCalibration, ToolCallRecord, ToolCallStatus, ToolRegistry, ToolSpec, Trigger, Usage,
    child_key,
};
use serde_json::{Value, json};
use tokio::task::JoinHandle;
use tokio_util::sync::CancellationToken;

use crate::context::DefaultContextBuilder;
use crate::events::{EventBus, follow};
use crate::policy::DefaultPolicy;
use crate::retry::RetryPolicy;
use crate::run::INTERRUPTED;
use crate::scheduler::LocalScheduler;
use crate::tools::InMemoryToolRegistry;
use crate::validators::{NonEmptyValidator, OutputSchemaValidator};
use ranzip_core::redact;

/// Settings of an [`Engine`].
#[derive(Clone, Debug)]
pub struct EngineConfig {
    /// How many executions run at the same time.
    pub workers: usize,
    /// How long a worker's claim on an execution lasts without a heartbeat, in milliseconds.
    pub lease_ttl_ms: u64,
    /// Waiting between retries of model and tool calls.
    pub retry: RetryPolicy,
    /// How many times one tool call is started when it fails with a temporary error.
    pub max_tool_attempts: u32,
    /// The folder file tools are confined to when an execution does not name its own. `None` means no workspace.
    pub workspace_root: Option<PathBuf>,
    /// The host guarantees no other process uses this store (for example it holds the data folder's lock). Recovery
    /// then drops the leases that crashed processes left behind and takes over their work at once. Leave it off when
    /// several engines may share a store: recovery then skips whatever a live engine still holds.
    pub sole_owner: bool,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            workers: 4,
            lease_ttl_ms: 30_000,
            retry: RetryPolicy::default(),
            max_tool_attempts: 3,
            workspace_root: None,
            sole_owner: false,
        }
    }
}

/// What a worker shares with the API while it drives one execution.
pub(crate) struct RunControl {
    pub cancel: CancellationToken,
    pub reason: Mutex<Option<String>>,
    pub pause: AtomicBool,
    /// Set when the engine lost the execution's lease: the run stops without writing, and the engine that holds it carries on.
    pub lost: AtomicBool,
}

pub(crate) struct Inner {
    pub repository: Arc<dyn ExecutionRepository>,
    pub model: Arc<dyn ModelGateway>,
    pub tools: Arc<dyn ToolRegistry>,
    pub arrivals: Option<Arc<dyn ranzip_core::ToolArrivals>>,
    /// Where a call that waits for the person to send it is kept (ADR-0103).
    pub outbox: Option<Arc<dyn ranzip_core::OutboxSink>>,
    pub policy: Arc<dyn PolicyEngine>,
    pub context: Arc<dyn ContextBuilder>,
    pub calibration: Arc<dyn TokenCalibration>,
    pub settings: SettingsCell,
    pub scheduler: Arc<dyn ExecutionScheduler>,
    pub clock: Arc<dyn Clock>,
    pub bus: EventBus,
    pub live: crate::live::LiveBus,
    pub asks: crate::asks::Asks,
    pub publishers: Vec<Arc<dyn EventPublisher>>,
    pub validators: Vec<Arc<dyn ResultValidator>>,
    pub planner: Option<Arc<dyn DelegationPlanner>>,
    pub config: EngineConfig,
    pub runs: Mutex<HashMap<ExecutionId, Arc<RunControl>>>,
    /// Held from counting a tree's sub-runs until the new ones exist, so runs that delegate at the same time cannot pass the cap
    /// between them.
    pub delegating: tokio::sync::Mutex<()>,
    /// Held while an ended run takes in what its sub-runs spent, so it is added once.
    pub absorbing: tokio::sync::Mutex<()>,
    /// Held while a sub-run works out and takes what its siblings left, so it is taken once.
    pub lending: tokio::sync::Mutex<()>,
    /// The executions a worker of this engine is driving right now: a second worker that picks one up waits for the first to finish.
    pub driving: Mutex<std::collections::HashSet<ExecutionId>>,
    pub shutdown: CancellationToken,
    pub workers: Mutex<Vec<JoinHandle<()>>>,
    pub owner: String,
}

/// Collects the parts of an [`Engine`]. Only the repository and the model are required.
pub struct EngineBuilder {
    repository: Arc<dyn ExecutionRepository>,
    model: Arc<dyn ModelGateway>,
    tools: Option<Arc<dyn ToolRegistry>>,
    arrivals: Option<Arc<dyn ranzip_core::ToolArrivals>>,
    outbox: Option<Arc<dyn ranzip_core::OutboxSink>>,
    policy: Option<Arc<dyn PolicyEngine>>,
    context: Option<Arc<dyn ContextBuilder>>,
    calibration: Option<Arc<dyn TokenCalibration>>,
    scheduler: Option<Arc<dyn ExecutionScheduler>>,
    clock: Option<Arc<dyn Clock>>,
    publishers: Vec<Arc<dyn EventPublisher>>,
    validators: Vec<Arc<dyn ResultValidator>>,
    planner: Option<Arc<dyn DelegationPlanner>>,
    config: EngineConfig,
    settings: Option<SettingsCell>,
}

impl EngineBuilder {
    /// A builder with the defaults: no tools, the default policy and context builder, a local scheduler.
    pub fn new(repository: Arc<dyn ExecutionRepository>, model: Arc<dyn ModelGateway>) -> Self {
        Self {
            repository,
            model,
            tools: None,
            arrivals: None,
            outbox: None,
            policy: None,
            context: None,
            calibration: None,
            settings: None,
            scheduler: None,
            clock: None,
            publishers: Vec::new(),
            validators: Vec::new(),
            planner: None,
            config: EngineConfig::default(),
        }
    }

    /// Where tools are found.
    pub fn tools(mut self, tools: Arc<dyn ToolRegistry>) -> Self {
        self.tools = Some(tools);
        self
    }

    /// Who turns the tasks of a delegate call into executions. Without one, `agents.delegate` fails with a sentence.
    pub fn delegation(mut self, planner: Arc<dyn DelegationPlanner>) -> Self {
        self.planner = Some(planner);
        self
    }

    /// The policy engine.
    pub fn policy(mut self, policy: Arc<dyn PolicyEngine>) -> Self {
        self.policy = Some(policy);
        self
    }

    /// The context builder.
    pub fn context(mut self, context: Arc<dyn ContextBuilder>) -> Self {
        self.context = Some(context);
        self
    }

    /// Whoever may still be bringing tools (the MCP servers). A call to a tool that is not registered yet waits for it.
    pub fn arrivals(mut self, arrivals: Arc<dyn ranzip_core::ToolArrivals>) -> Self {
        self.arrivals = Some(arrivals);
        self
    }

    /// Where a call that would leave the computer waits for the person to send it. Without one, such a call is refused with the reason.
    pub fn outbox(mut self, outbox: Arc<dyn ranzip_core::OutboxSink>) -> Self {
        self.outbox = Some(outbox);
        self
    }

    /// The settings the engine reads while it runs (whether long conversations are summarised). A host passes the cell it also saves
    /// changes to, so they take effect at once. An engine built without one keeps the old behaviour: it leaves old turns out and does not
    /// summarise them.
    pub fn settings(mut self, settings: SettingsCell) -> Self {
        self.settings = Some(settings);
        self
    }

    /// Where token estimates are corrected per model. Without one, estimates are used as they are.
    pub fn calibration(mut self, calibration: Arc<dyn TokenCalibration>) -> Self {
        self.calibration = Some(calibration);
        self
    }

    /// The scheduler.
    pub fn scheduler(mut self, scheduler: Arc<dyn ExecutionScheduler>) -> Self {
        self.scheduler = Some(scheduler);
        self
    }

    /// The clock.
    pub fn clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = Some(clock);
        self
    }

    /// An extra place to publish events, besides the built-in bus.
    pub fn publisher(mut self, publisher: Arc<dyn EventPublisher>) -> Self {
        self.publishers.push(publisher);
        self
    }

    /// An extra check on final answers, besides the built-in ones.
    pub fn validator(mut self, validator: Arc<dyn ResultValidator>) -> Self {
        self.validators.push(validator);
        self
    }

    /// The settings.
    pub fn config(mut self, config: EngineConfig) -> Self {
        self.config = config;
        self
    }

    /// Build the engine and start its workers. Must be called inside a Tokio runtime.
    pub fn build(self) -> Engine {
        let mut validators: Vec<Arc<dyn ResultValidator>> =
            vec![Arc::new(NonEmptyValidator), Arc::new(OutputSchemaValidator)];
        validators.extend(self.validators);
        let inner = Arc::new(Inner {
            repository: self.repository,
            asks: crate::asks::Asks::default(),
            model: self.model,
            tools: self.tools.unwrap_or_else(|| Arc::new(InMemoryToolRegistry::new())),
            arrivals: self.arrivals,
            outbox: self.outbox,
            policy: self.policy.unwrap_or_else(|| Arc::new(DefaultPolicy::default())),
            context: self.context.unwrap_or_else(|| Arc::new(DefaultContextBuilder::new())),
            calibration: self.calibration.unwrap_or_else(|| Arc::new(NoCalibration)),
            settings: self.settings.unwrap_or_else(|| {
                SettingsCell::new(AppSettings {
                    context: ContextSettings { summaries: false },
                    ..AppSettings::default()
                })
            }),
            scheduler: self.scheduler.unwrap_or_else(|| Arc::new(LocalScheduler::new())),
            clock: self.clock.unwrap_or_else(|| Arc::new(SystemClock)),
            bus: EventBus::new(),
            live: crate::live::LiveBus::new(),
            publishers: self.publishers,
            planner: self.planner,
            validators,
            owner: format!("engine-{}", ExecutionId::new()),
            config: self.config,
            runs: Mutex::new(HashMap::new()),
            delegating: Default::default(),
            absorbing: Default::default(),
            lending: Default::default(),
            driving: Mutex::new(std::collections::HashSet::new()),
            shutdown: CancellationToken::new(),
            workers: Mutex::new(Vec::new()),
        });
        let engine = Engine { inner };
        let workers = engine.inner.config.workers.max(1);
        let handles: Vec<JoinHandle<()>> = (0..workers)
            .map(|_| {
                let engine = engine.clone();
                tokio::spawn(async move { engine.worker_loop().await })
            })
            .collect();
        *engine.inner.workers.lock() = handles;
        engine
    }
}

/// Changes to records that travel with an execution update.
#[derive(Default)]
pub(crate) struct Change {
    pub events: Vec<NewEvent>,
    pub tool_calls: Vec<ToolCallRecord>,
    pub approvals: Vec<Approval>,
}

impl Change {
    pub fn events(events: Vec<NewEvent>) -> Self {
        Self { events, ..Self::default() }
    }
}

/// What came of looking at the tasks of a call that failed.
enum Escalation {
    /// Some were started again on a stronger class, or somebody else is doing it: the call waits for them.
    Waiting,
    /// Nothing more is tried. For each task, why a failed one was not tried again.
    Settle(Vec<Option<StayReason>>),
}

/// The execution engine. Cheap to clone: clones share the same workers and state.
#[derive(Clone)]
pub struct Engine {
    pub(crate) inner: Arc<Inner>,
}

impl Engine {
    /// Start building an engine.
    pub fn builder(repository: Arc<dyn ExecutionRepository>, model: Arc<dyn ModelGateway>) -> EngineBuilder {
        EngineBuilder::new(repository, model)
    }

    /// Create an execution and ask for it to run.
    pub async fn submit(&self, new: NewExecution) -> Result<Execution> {
        let tenant = new.tenant.clone().unwrap_or_else(TenantId::local);
        let created = self.create(new).await?;
        self.start(&tenant, created.id).await
    }

    /// Keep the pictures a person attached, by the hash of their bytes (ADR-0107), before the run exists: a picture whose bytes are not
    /// what its reference says, or that cannot be kept, refuses the request, so a run never starts with a picture it cannot show.
    async fn keep_attached_images(&self, new: &NewExecution) -> Result<()> {
        let tenant = new.tenant.clone().unwrap_or_else(TenantId::local);
        for file in &new.request.attachments {
            let (Some(reference), Some(bytes)) = (&file.image, &file.image_data) else { continue };
            let image = ranzip_core::Image::read(bytes.to_vec())
                .map_err(|e| Error::InvalidInput(format!("“{}” cannot be attached: {e}", file.name)))?;
            if image.hash() != reference.hash {
                return Err(Error::InvalidInput(format!("“{}” is not the picture it says it is.", file.name)));
            }
            self.inner.repository.put_image(&tenant, image.stored(), self.now()).await?;
        }
        Ok(())
    }

    /// A readable summary of one execution: model, tools, step timings, usage and outcome.
    pub async fn summary(&self, tenant: &TenantId, id: ExecutionId) -> Result<crate::summary::ExecutionSummary> {
        let detail = self.detail(tenant, id).await?;
        let events = self.events(tenant, id, 0).await?;
        Ok(crate::summary::summarize(&detail, &events))
    }

    /// The event bus, for subscribers that want every execution.
    pub fn bus(&self) -> &EventBus {
        &self.inner.bus
    }

    /// The requests MCP servers make of the person while tools run (ADR-0051): follow them to be asked, and answer them.
    pub fn asks(&self) -> &crate::asks::Asks {
        &self.inner.asks
    }

    /// What the policy this engine runs with answers about a call, for a screen that says what an agent would be allowed to do.
    pub fn evaluate(&self, request: &PolicyRequest<'_>) -> PolicyDecision {
        self.inner.policy.evaluate_tool_call(request)
    }

    /// The tool registry.
    pub fn tools(&self) -> &Arc<dyn ToolRegistry> {
        &self.inner.tools
    }

    /// The current time, from the engine's clock.
    pub fn now(&self) -> Timestamp {
        self.inner.clock.now()
    }

    /// Stop gracefully: workers stop at the next step, leaving executions as they are so that
    /// [`recover`](ExecutionEngine::recover) can continue them later.
    pub async fn shutdown(&self) {
        self.inner.shutdown.cancel();
        self.inner.scheduler.close();
        let handles: Vec<JoinHandle<()>> = std::mem::take(&mut *self.inner.workers.lock());
        for handle in handles {
            let _ = handle.await;
        }
    }

    /// Stop everything at once, as a crash would: no cleanup, no final writes. For tests of recovery.
    pub fn abort(&self) {
        self.inner.shutdown.cancel();
        self.inner.scheduler.close();
        for handle in self.inner.workers.lock().iter() {
            handle.abort();
        }
    }

    pub(crate) fn event(&self, kind: EventKind, payload: Value) -> NewEvent {
        NewEvent::new(kind, self.now(), redact(payload))
    }

    pub(crate) fn publish(&self, events: &[ExecutionEvent]) {
        self.inner.bus.publish(events);
        for publisher in &self.inner.publishers {
            publisher.publish(events);
        }
    }

    pub(crate) async fn commit(&self, commit: Commit) -> Result<ranzip_core::Committed> {
        let done = self.inner.repository.commit(commit).await?;
        self.publish(&done.events);
        self.wake_parent_of(&done.execution);
        Ok(done)
    }

    /// A child that has finished may be the last one its parent waits for. This runs in the background so the child's own commit
    /// is never slowed or failed by it; `recover` finds anything this misses.
    fn wake_parent_of(&self, execution: &Execution) {
        let Some(parent) = execution.parent else { return };
        if !execution.state.is_terminal() {
            return;
        }
        let engine = self.clone();
        tokio::spawn(async move {
            if let Err(error) = engine.reconcile_children(parent).await {
                tracing::warn!(%parent, %error, "could not settle the children of an execution");
            }
        });
    }

    /// The children a suspended run is waiting for, from the record of the call that delegated to them.
    async fn delegated_children(&self, parent_id: ExecutionId) -> Result<Vec<ExecutionId>> {
        let records = self.inner.repository.tool_calls(parent_id).await?;
        Ok(records
            .into_iter()
            .find(|r| r.status == ToolCallStatus::Delegated)
            .and_then(|record| record.result)
            .as_ref()
            .and_then(|result| result["delegated"].as_array())
            .map(|list| list.iter().filter_map(|d| d["child"].as_str().and_then(|s| s.parse().ok())).collect())
            .unwrap_or_default())
    }

    /// Every attempt at every task of the call a suspended run is waiting for: the latest of each and the ones before it.
    async fn delegated_attempts(&self, parent_id: ExecutionId) -> Result<Vec<ExecutionId>> {
        let records = self.inner.repository.tool_calls(parent_id).await?;
        Ok(records
            .into_iter()
            .find(|r| r.status == ToolCallStatus::Delegated)
            .and_then(|record| record.result)
            .as_ref()
            .and_then(|result| result["delegated"].as_array())
            .map(|list| {
                list.iter()
                    .flat_map(|d| match d["attempts"].as_array() {
                        Some(all) if !all.is_empty() => all.iter().collect::<Vec<_>>(),
                        _ => vec![&d["child"]],
                    })
                    .filter_map(|v| v.as_str().and_then(|s| s.parse().ok()))
                    .collect()
            })
            .unwrap_or_default())
    }

    /// The request that repeats a finished run on `model`: the same words, the same agent version, the same permissions,
    /// workspace and limits. It is not part of a conversation and has no parent. The caller creates and starts it.
    pub async fn replay_request(
        &self,
        tenant: &TenantId,
        id: ExecutionId,
        model: &str,
        tools: ReplayTools,
    ) -> Result<NewExecution> {
        let source = self.scoped(tenant, id).await?;
        if !source.state.is_terminal() {
            return Err(Error::InvalidInput("Only a finished run can be replayed.".into()));
        }
        if source.erased {
            return Err(Error::InvalidInput("This run was deleted, so there is nothing to replay.".into()));
        }
        if source.compacted {
            return Err(Error::InvalidInput(
                "This run was compacted, so there is no record of its tool calls to replay.".into(),
            ));
        }
        let mut request = source.request.clone();
        request.model = model.to_string();
        let mut limits = source.limits;
        // What it borrowed from its siblings was theirs, not part of what it was first given.
        limits.max_tool_calls =
            limits.max_tool_calls.saturating_sub(u32::try_from(source.borrowed.tool_calls).unwrap_or(u32::MAX));
        limits.max_total_tokens = limits.max_total_tokens.map(|l| l.saturating_sub(source.borrowed.tokens));
        limits.max_cost_micros = limits.max_cost_micros.map(|l| l.saturating_sub(source.borrowed.cost_micros));
        // What a person freed halfway through was an answer to that run, not part of the version.
        let mut agent = source.agent.clone();
        if let Some(agent) = agent.as_mut() {
            agent.remembered.clear();
        }
        Ok(NewExecution {
            tenant: Some(source.tenant.clone()),
            conversation: None,
            parent: None,
            root: None,
            depth: 0,
            request,
            limits,
            grants: source.grants.clone(),
            workspace: source.workspace.clone(),
            idempotency_key: None,
            memory: source.memory,
            agent,
            ceiling: None,
            replay: Some(Replay { of: source.id, tools }),
            // A repeat of a run never has the autonomy the work it came from was given.
            envelope: None,
        })
    }

    /// Whether freeing this tool for the rest of the run would let this very call through. It is the policy that answers, so a
    /// rule, a worker's level, a bound from above or a tool only a person approves keeps asking, and then there is nothing to
    /// offer.
    pub(crate) fn would_stop_asking(&self, execution: &Execution, tool: &ToolSpec, arguments: &Value) -> bool {
        let mut freed = execution.clone();
        let Some(agent) = freed.agent.as_mut() else { return false };
        agent.remembered.push(tool.id.clone());
        matches!(
            self.inner.policy.evaluate_tool_call(&PolicyRequest { execution: &freed, tool, arguments }),
            PolicyDecision::Allow | PolicyDecision::AllowUnattended { .. }
        )
    }

    /// What the finished sub-runs that `parent` is waiting for did not spend of their shares, minus what has been borrowed
    /// already by any of them. Only sub-runs of the same call share this: earlier calls were added up into the parent when they
    /// finished.
    pub(crate) async fn spare_of_siblings(
        &self,
        tenant: &TenantId,
        parent: ExecutionId,
        me: ExecutionId,
    ) -> Result<Borrowed> {
        let (mut left, mut lent) = (Borrowed::default(), Borrowed::default());
        // Every attempt counts for what it borrowed, the ones that were tried again too: what they took is not there to take again.
        for id in self.delegated_attempts(parent).await? {
            let Some(child) = self.inner.repository.get(tenant, id).await? else { continue };
            lent.tool_calls += child.borrowed.tool_calls;
            lent.tokens += child.borrowed.tokens;
            lent.cost_micros += child.borrowed.cost_micros;
            if id == me || !child.state.is_terminal() {
                continue;
            }
            let unspent = |limit: Option<u64>, used: u64| limit.map_or(0, |limit| limit.saturating_sub(used));
            left.tool_calls +=
                u64::from(child.limits.max_tool_calls).saturating_sub(u64::from(child.tool_calls_requested));
            left.tokens += unspent(child.limits.max_total_tokens, child.usage.total_tokens());
            left.cost_micros += unspent(child.limits.max_cost_micros, child.usage.cost_micros);
        }
        Ok(Borrowed {
            tool_calls: left.tool_calls.saturating_sub(lent.tool_calls),
            tokens: left.tokens.saturating_sub(lent.tokens),
            cost_micros: left.cost_micros.saturating_sub(lent.cost_micros),
        })
    }

    /// Start the children of `parent` that have not been started: the ones just made, or the ones a program that stopped left
    /// behind. A child that cannot be started is cancelled, so its parent is told about it and does not wait for ever.
    pub(crate) async fn start_delegated(&self, tenant: &TenantId, parent_id: ExecutionId) -> Result<()> {
        for id in self.delegated_children(parent_id).await? {
            let Some(child) = self.inner.repository.get(tenant, id).await? else { continue };
            if child.state != ExecutionState::Created {
                continue;
            }
            if let Err(error) = self.start(tenant, id).await {
                tracing::warn!(execution = %id, %error, "a sub-run could not be started");
                self.cancel_one(tenant, id, Some("It could not be started.".into())).await?;
            }
        }
        Ok(())
    }

    /// If `parent` waits for children and every one of them has finished, give the parent their results, add what they used to its
    /// own usage, and queue it. A parent that ended while it waited (cancelled, say) only takes in what they used. Returns whether
    /// it did either. Safe to call at any time and from several places at once.
    pub(crate) async fn reconcile_children(&self, parent_id: ExecutionId) -> Result<bool> {
        let repository = &self.inner.repository;
        let Some(parent) = repository.load(parent_id).await? else { return Ok(false) };
        let over = parent.state.is_terminal();
        if !over && parent.state != ExecutionState::WaitingForChildren {
            return Ok(false);
        }
        let _once = if over { Some(self.inner.absorbing.lock().await) } else { None };
        let Some(record) =
            repository.tool_calls(parent_id).await?.into_iter().find(|r| r.status == ToolCallStatus::Delegated)
        else {
            return Ok(false);
        };
        let ids = self.delegated_children(parent_id).await?;
        let mut children = Vec::with_capacity(ids.len());
        for id in ids {
            match repository.get(&parent.tenant, id).await? {
                // A child that ended while it waited for children of its own has first to take in what they spent.
                Some(child) if child.state.is_terminal() && self.delegated_children(id).await?.is_empty() => {
                    children.push(child)
                }
                _ => return Ok(false),
            }
        }
        let tasks = DelegateRequest::parse(&record.arguments).map(|r| r.tasks).unwrap_or_default();
        // A task that failed on a class of model that was not enough is tried again on a stronger one before anything is settled.
        let mut stays: Vec<Option<StayReason>> = vec![None; children.len()];
        if !over {
            match self.escalate(&parent, &children, &tasks).await? {
                Escalation::Waiting => {
                    self.start_delegated(&parent.tenant, parent_id).await?;
                    return Ok(true);
                }
                Escalation::Settle(reasons) => stays = reasons,
            }
        }
        // The attempts before the last of each task were children too: what they used is the parent's, and they ran one after the other.
        let earlier = self.earlier_attempts(&parent.tenant, &record, children.len()).await?;
        let results: Vec<ChildResult> = children
            .iter()
            .enumerate()
            .map(|(i, child)| {
                let task = tasks.get(i).cloned().unwrap_or_else(|| DelegateTask {
                    agent: child.agent.as_ref().map(|a| a.slug.to_string()).unwrap_or_default(),
                    task: child.request.prompt.clone(),
                    input: None,
                    expected_output: None,
                    context: Vec::new(),
                    files: Vec::new(),
                    ..DelegateTask::default()
                });
                let mut result = ChildResult::of(&task, child);
                if !earlier[i].is_empty() {
                    result.attempts = Some(earlier[i].len() as u32 + 1);
                }
                // Only a reason that says a stronger model was the way out and could not be used is worth recording.
                result.not_escalated = stays[i]
                    .filter(|r| {
                        matches!(
                            r,
                            StayReason::TriedEnough | StayReason::AtTheTop | StayReason::NoRoom | StayReason::NoMoney
                        )
                    })
                    .map(|r| r.code().to_string());
                result
            })
            .collect();
        let mut rolled = Usage::default();
        for child in children.iter().chain(earlier.iter().flatten()) {
            rolled.add(&child.usage);
        }
        // The children ran side by side, so the tree worked for as long as the longest of them, and that is time of the parent's. When
        // some were tried again, that happened only after all of them had ended, so each round of attempts adds the longest in it.
        let rounds = earlier.iter().map(Vec::len).max().unwrap_or(0) + 1;
        let worked = (0..rounds)
            .map(|round| {
                children
                    .iter()
                    .enumerate()
                    .map(|(i, child)| {
                        // The attempt of a task in this round, counted from the first; the last is the one in `children`.
                        earlier[i].get(round).map_or_else(
                            || if round == earlier[i].len() { child.active_ms } else { 0 },
                            |e| e.active_ms,
                        )
                    })
                    .max()
                    .unwrap_or(0)
            })
            .fold(0u64, u64::saturating_add);
        if over {
            let settled = self
                .update(parent_id, |execution, now| {
                    execution.usage.add(&rolled);
                    execution.tool_calls_requested = execution.tool_calls_requested.saturating_add(rolled.tool_calls);
                    execution.active_ms = execution.active_ms.saturating_add(worked);
                    let mut done = record.clone();
                    done.status = ToolCallStatus::Failed;
                    done.result = Some(json!({ "results": results }));
                    done.error = Some("The run ended before it could read the results.".into());
                    done.finished_at = Some(now);
                    let events = results.iter().map(|r| self.settled_event(r)).collect();
                    Ok(Change { events, tool_calls: vec![done], ..Change::default() })
                })
                .await?;
            // Its own parent may now be able to take it in.
            self.wake_parent_of(&settled);
            return Ok(true);
        }
        const ALREADY: &str = "the children were already settled";
        let settled = self
            .update(parent_id, |execution, now| {
                if execution.state != ExecutionState::WaitingForChildren {
                    return Err(Error::InvalidInput(ALREADY.into()));
                }
                execution.apply(Trigger::ChildrenSettled, now)?;
                // What the children used is what the parent used: the next limit check sees it.
                execution.usage.add(&rolled);
                execution.active_ms = execution.active_ms.saturating_add(worked);
                execution.tool_calls_requested = execution.tool_calls_requested.saturating_add(rolled.tool_calls);
                let mut done = record.clone();
                done.status = ToolCallStatus::Succeeded;
                done.result = Some(json!({ "results": results }));
                done.finished_at = Some(now);
                let mut events: Vec<NewEvent> = results.iter().map(|r| self.settled_event(r)).collect();
                events.push(self.event(EventKind::Queued, json!({})));
                Ok(Change { events, tool_calls: vec![done], ..Change::default() })
            })
            .await;
        match settled {
            Ok(_) => {
                self.inner.scheduler.enqueue(parent_id).await?;
                Ok(true)
            }
            Err(Error::InvalidInput(message)) if message == ALREADY => Ok(false),
            Err(other) => Err(other),
        }
    }

    /// The attempts before the latest at each of the `count` tasks of a call that is waiting for its children, oldest first.
    async fn earlier_attempts(
        &self,
        tenant: &TenantId,
        record: &ToolCallRecord,
        count: usize,
    ) -> Result<Vec<Vec<Execution>>> {
        let mut all = vec![Vec::new(); count];
        let entries = record.result.as_ref().and_then(|r| r["delegated"].as_array());
        for (i, entry) in entries.into_iter().flatten().enumerate().take(count) {
            let ids: Vec<ExecutionId> = entry["attempts"]
                .as_array()
                .map(|list| list.iter().filter_map(|a| a.as_str().and_then(|s| s.parse().ok())).collect())
                .unwrap_or_default();
            // The last of the list is the latest, which the caller already has.
            for id in ids.iter().take(ids.len().saturating_sub(1)) {
                if let Some(attempt) = self.inner.repository.get(tenant, *id).await? {
                    all[i].push(attempt);
                }
            }
        }
        Ok(all)
    }

    /// Try again, on a stronger class of model, the tasks of a call that failed in a way a stronger model can change (ADR-0098). The
    /// planner decides and builds the new attempt through the same path as the first, so it is narrowed again by everything above it;
    /// the engine creates it, records it in the call and starts it. Each new attempt has a key of its own, so after a crash the one
    /// already made is found again and not made twice. Only one thing at a time makes children: see `Inner::delegating`.
    async fn escalate(&self, parent: &Execution, children: &[Execution], tasks: &[DelegateTask]) -> Result<Escalation> {
        let settle = |stays: Vec<Option<StayReason>>| Ok(Escalation::Settle(stays));
        let mut stays: Vec<Option<StayReason>> = vec![None; children.len()];
        let Some(planner) = self.inner.planner.clone() else { return settle(stays) };
        if !children.iter().any(|c| c.state == ExecutionState::Failed) {
            return settle(stays);
        }
        let repository = &self.inner.repository;
        let _counting = self.inner.delegating.lock().await;
        // Read again under the lock: somebody else may have escalated while this waited for it.
        let Some(record) =
            repository.tool_calls(parent.id).await?.into_iter().find(|r| r.status == ToolCallStatus::Delegated)
        else {
            return settle(stays);
        };
        let mut entries: Vec<Value> =
            record.result.as_ref().and_then(|r| r["delegated"].as_array()).cloned().unwrap_or_default();
        if entries.len() != children.len() {
            return settle(stays);
        }
        if entries.iter().zip(children).any(|(entry, child)| entry["child"].as_str() != Some(&child.id.to_string())) {
            return Ok(Escalation::Waiting);
        }
        // The parent may have been cancelled while this waited: then nothing is made for it.
        if repository.load(parent.id).await?.is_none_or(|p| p.state != ExecutionState::WaitingForChildren) {
            return Ok(Escalation::Waiting);
        }
        let root = parent.root.unwrap_or(parent.id);
        let existing = repository.descendants(&parent.tenant, root).await?;
        let mut made = 0usize;
        let mut ancestors = Vec::new();
        let mut next = parent.parent;
        while let Some(id) = next {
            if ancestors.len() > MAX_DEPTH as usize + 1 {
                break;
            }
            match repository.load(id).await? {
                Some(above) => {
                    next = above.parent;
                    ancestors.push(above);
                }
                None => break,
            }
        }
        let mut events = Vec::new();
        for (i, failed) in children.iter().enumerate() {
            if failed.state != ExecutionState::Failed {
                continue;
            }
            let attempts: Vec<String> = entries[i]["attempts"]
                .as_array()
                .map(|list| list.iter().filter_map(|a| a.as_str().map(str::to_string)).collect())
                .filter(|list: &Vec<String>| !list.is_empty())
                .unwrap_or_else(|| vec![failed.id.to_string()]);
            let tries = (attempts.len() - 1).min(usize::from(u8::MAX)) as u8;
            let key = format!("{}:e{}", child_key(&parent.id.to_string(), record.call_id.0.as_str(), i), tries + 1);
            // An attempt that an earlier try already made (found again by its key) takes no room of its own.
            let used = existing.iter().filter(|e| e.idempotency_key.as_deref() != Some(key.as_str())).count() + made;
            if used + 1 > MAX_DESCENDANTS {
                stays[i] = Some(StayReason::NoRoom);
                continue;
            }
            let task = tasks.get(i).cloned().unwrap_or_else(|| DelegateTask {
                agent: failed.agent.as_ref().map(|a| a.slug.to_string()).unwrap_or_default(),
                task: failed.request.prompt.clone(),
                ..DelegateTask::default()
            });
            let asked = ReplanRequest {
                context: PlanContext {
                    parent,
                    call_id: record.call_id.0.as_str(),
                    ancestors: ancestors.clone(),
                    descendants: used,
                },
                task: &task,
                index: i,
                failed,
                tries,
                key: &key,
            };
            match planner.replan(asked).await {
                Err(why) => {
                    tracing::info!(execution = %failed.id, %why, "a failed task was not tried again");
                }
                Ok(Replan::Stay(reason)) => stays[i] = Some(reason),
                Ok(Replan::Retry(retry)) => {
                    let Retry { child: mut planned, from, to } = *retry;
                    planned.new.tenant = Some(parent.tenant.clone());
                    planned.new.parent = Some(parent.id);
                    planned.new.root = Some(root);
                    planned.new.depth = parent.depth + 1;
                    planned.new.conversation = None;
                    planned.new.idempotency_key = Some(key.clone());
                    let model = planned.new.request.model.clone();
                    // A new attempt that cannot be made leaves the task failed, as it was: the call settles with what it has.
                    let created = match self.create(planned.new).await {
                        Ok(created) => created,
                        Err(error) => {
                            tracing::warn!(execution = %failed.id, %error, "a failed task could not be started again");
                            continue;
                        }
                    };
                    made += 1;
                    events.push(self.event(
                        EventKind::ChildEscalated,
                        json!({
                            "child": created.id, "from": failed.id, "agent": task.agent, "attempt": tries + 2,
                            "from_class": from, "to_class": to, "from_model": failed.request.model, "to_model": model,
                            "reason": failed.failure.as_ref().map(|f| f.kind),
                        }),
                    ));
                    events.push(self.event(
                        EventKind::ChildStarted,
                        json!({
                            "child": created.id, "agent": task.agent, "depth": created.depth,
                            "task": task.task.chars().take(200).collect::<String>(),
                        }),
                    ));
                    let mut list = attempts;
                    list.push(created.id.to_string());
                    entries[i]["child"] = json!(created.id);
                    entries[i]["attempts"] = json!(list);
                }
            }
        }
        if events.is_empty() {
            return settle(stays);
        }
        let mut changed = record.clone();
        changed.result = Some(json!({ "delegated": entries }));
        const ALREADY: &str = "the children were already settled";
        let done = self
            .update(parent.id, |execution, _| {
                if execution.state != ExecutionState::WaitingForChildren {
                    return Err(Error::InvalidInput(ALREADY.into()));
                }
                Ok(Change { events: events.clone(), tool_calls: vec![changed.clone()], ..Change::default() })
            })
            .await;
        match done {
            Ok(_) => Ok(Escalation::Waiting),
            Err(Error::InvalidInput(message)) if message == ALREADY => Ok(Escalation::Waiting),
            Err(other) => Err(other),
        }
    }

    fn settled_event(&self, result: &ChildResult) -> NewEvent {
        self.event(
            EventKind::ChildSettled,
            json!({
                "child": result.child_id, "agent": result.agent, "state": result.state,
                "steps": result.steps, "tool_calls": result.tool_calls, "cost_micros": result.cost_micros,
                "model": result.model, "class": result.class, "attempts": result.attempts.unwrap_or(1),
                "not_escalated": result.not_escalated,
            }),
        )
    }

    /// Whether anything below `id` waits for a person.
    async fn tree_waits_for_a_person(&self, tenant: &TenantId, id: ExecutionId) -> Result<bool> {
        let below = self.inner.repository.descendants(tenant, id).await?;
        Ok(below.iter().any(|e| e.state == ExecutionState::WaitingForApproval))
    }

    async fn scoped(&self, tenant: &TenantId, id: ExecutionId) -> Result<Execution> {
        self.inner.repository.get(tenant, id).await?.ok_or(Error::NotFound(id))
    }

    /// Read the execution, let `change` modify it, and commit. If somebody else committed in between, read again and
    /// repeat, so a change is never applied to stale data.
    pub(crate) async fn update<F>(&self, id: ExecutionId, mut change: F) -> Result<Execution>
    where
        F: FnMut(&mut Execution, Timestamp) -> Result<Change>,
    {
        for _ in 0..8 {
            let current = self.inner.repository.load(id).await?.ok_or(Error::NotFound(id))?;
            let mut next = current.clone();
            let change = change(&mut next, self.now())?;
            let mut commit = Commit::new(next, current.version);
            commit.events = change.events;
            commit.tool_calls = change.tool_calls;
            commit.approvals = change.approvals;
            match self.commit(commit).await {
                Ok(done) => return Ok(done.execution),
                Err(Error::Conflict(_)) => continue,
                Err(other) => return Err(other),
            }
        }
        Err(Error::Conflict(id))
    }

    async fn worker_loop(self) {
        while let Some(id) = self.inner.scheduler.next().await {
            if std::panic::AssertUnwindSafe(self.drive(id)).catch_unwind().await.is_err() {
                tracing::error!(execution = %id, "a worker panicked; recovery will pick the execution up again");
            }
        }
    }

    /// Wait until the execution is not going anywhere by itself (finished, waiting for a person, paused or not started).
    async fn wait_settled(&self, tenant: &TenantId, id: ExecutionId, limit: Option<Duration>) -> Result<Execution> {
        let mut wake = self.inner.bus.subscribe();
        let deadline = limit.map(|d| tokio::time::Instant::now() + d);
        loop {
            let current = self.scoped(tenant, id).await?;
            let settled = current.state.is_terminal()
                || matches!(
                    current.state,
                    ExecutionState::Created | ExecutionState::WaitingForApproval | ExecutionState::Paused
                )
                // Waiting for children is still working, unless something below waits for a person: then the tree is waiting.
                || (current.state == ExecutionState::WaitingForChildren
                    && self.tree_waits_for_a_person(tenant, id).await.unwrap_or(false));
            if settled || deadline.is_some_and(|d| tokio::time::Instant::now() >= d) {
                return Ok(current);
            }
            tokio::select! {
                _ = wake.recv() => {}
                _ = tokio::time::sleep(Duration::from_millis(250)) => {}
            }
        }
    }
}

#[async_trait]
impl ExecutionEngine for Engine {
    fn price_known(&self, model: &str) -> bool {
        self.inner.model.describe(model).is_none_or(|profile| profile.priced)
    }

    async fn image(&self, tenant: &TenantId, hash: &str) -> Result<Option<ranzip_core::StoredImage>> {
        self.inner.repository.image(tenant, hash).await
    }

    async fn create(&self, mut new: NewExecution) -> Result<Execution> {
        new.validate()?;
        self.keep_attached_images(&new).await?;
        // From here the store holds the bytes: the run keeps the reference, as a store that writes the request would.
        for file in &mut new.request.attachments {
            file.image_data = None;
        }
        let execution = Execution::new(ExecutionId::new(), new, self.now());
        let created = self.event(
            EventKind::Created,
            json!({
                "model": execution.request.model,
                "prompt_chars": execution.request.prompt.chars().count(),
                "conversation": execution.conversation,
                "parent": execution.parent,
                "grants": execution.grants.iter().map(|p| p.to_string()).collect::<Vec<_>>(),
            }),
        );
        match self.inner.repository.create(execution, vec![created]).await? {
            CreateOutcome::Created(done) => {
                self.publish(&done.events);
                Ok(done.execution)
            }
            CreateOutcome::Existing(existing) => Ok(existing),
        }
    }

    async fn start(&self, tenant: &TenantId, id: ExecutionId) -> Result<Execution> {
        let current = self.scoped(tenant, id).await?;
        match current.state {
            ExecutionState::Created => {}
            ExecutionState::Queued
            | ExecutionState::Running
            | ExecutionState::WaitingForModel
            | ExecutionState::WaitingForTool
            | ExecutionState::WaitingForApproval
            | ExecutionState::WaitingForChildren => return Ok(current),
            from => return Err(InvalidTransition { from, trigger: Trigger::Enqueue }.into()),
        }
        let started = self
            .update(id, |execution, now| {
                execution.apply(Trigger::Enqueue, now)?;
                Ok(Change::events(vec![self.event(EventKind::Queued, json!({}))]))
            })
            .await?;
        self.inner.scheduler.enqueue(id).await?;
        Ok(started)
    }

    async fn get(&self, tenant: &TenantId, id: ExecutionId) -> Result<Execution> {
        self.scoped(tenant, id).await
    }

    async fn detail(&self, tenant: &TenantId, id: ExecutionId) -> Result<ExecutionDetail> {
        let execution = self.scoped(tenant, id).await?;
        Ok(ExecutionDetail {
            tool_calls: self.inner.repository.tool_calls(id).await?,
            approvals: self.inner.repository.approvals(id).await?,
            execution,
        })
    }

    async fn list(&self, tenant: &TenantId, filter: &ListFilter) -> Result<Vec<Execution>> {
        self.inner.repository.list(tenant, filter).await
    }

    async fn events(&self, tenant: &TenantId, id: ExecutionId, after_seq: u64) -> Result<Vec<ExecutionEvent>> {
        self.scoped(tenant, id).await?;
        self.inner.repository.events(id, after_seq, 100_000).await
    }

    async fn subscribe(
        &self,
        tenant: &TenantId,
        id: ExecutionId,
        after_seq: u64,
    ) -> Result<BoxStream<'static, ExecutionEvent>> {
        self.scoped(tenant, id).await?;
        Ok(follow(self.inner.repository.clone(), &self.inner.bus, id, after_seq))
    }

    async fn live(&self, tenant: &TenantId, id: ExecutionId) -> Result<BoxStream<'static, ranzip_core::LiveEvent>> {
        self.scoped(tenant, id).await?;
        Ok(self.inner.live.watch(id))
    }

    async fn settle(&self, tenant: &TenantId, id: ExecutionId) -> Result<Execution> {
        self.wait_settled(tenant, id, None).await
    }

    async fn pause(&self, tenant: &TenantId, id: ExecutionId) -> Result<Execution> {
        let current = self.scoped(tenant, id).await?;
        let active = self.inner.runs.lock().get(&id).cloned();
        if let Some(control) = active {
            control.pause.store(true, std::sync::atomic::Ordering::SeqCst);
            return Ok(current);
        }
        self.update(id, |execution, now| {
            execution.apply(Trigger::Pause, now)?;
            Ok(Change::events(vec![self.event(EventKind::Paused, json!({}))]))
        })
        .await
    }

    async fn resume(&self, tenant: &TenantId, id: ExecutionId) -> Result<Execution> {
        self.scoped(tenant, id).await?;
        let resumed = self
            .update(id, |execution, now| {
                execution.apply(Trigger::Resume, now)?;
                Ok(Change::events(vec![
                    self.event(EventKind::Resumed, json!({})),
                    self.event(EventKind::Queued, json!({})),
                ]))
            })
            .await?;
        self.inner.scheduler.enqueue(id).await?;
        Ok(resumed)
    }

    async fn cancel(&self, tenant: &TenantId, id: ExecutionId, reason: Option<String>) -> Result<Execution> {
        let top = self.cancel_one(tenant, id, reason.clone()).await?;
        // Cancelling a run cancels everything it started, top down, so no parent is woken only to find its children gone.
        let because = Some(reason.unwrap_or_else(|| "The execution that asked for this was cancelled.".into()));
        // A sub-run that was delegating when it was stopped may have created more after the list was read, so it is read again.
        // The tree is bounded, and so is this.
        for _ in 0..=MAX_DEPTH {
            let below = self.inner.repository.descendants(tenant, id).await?;
            let live: Vec<ExecutionId> = below.iter().filter(|e| !e.state.is_terminal()).map(|e| e.id).collect();
            if live.is_empty() {
                break;
            }
            for child in live {
                if let Err(error) = self.cancel_one(tenant, child, because.clone()).await {
                    tracing::warn!(execution = %child, %error, "a sub-run could not be cancelled");
                }
            }
        }
        // Sub-runs that had already finished wake nobody, so what the tree spent is added up here, the deepest first.
        let mut ended = self.inner.repository.descendants(tenant, id).await?;
        ended.sort_by_key(|e| std::cmp::Reverse(e.depth));
        for run in ended.iter().map(|e| e.id).chain(std::iter::once(id)) {
            self.reconcile_children(run).await?;
        }
        Ok(self.scoped(tenant, top.id).await?)
    }

    async fn decide(
        &self,
        tenant: &TenantId,
        id: ExecutionId,
        approval: ApprovalId,
        decision: ApprovalDecision,
    ) -> Result<Execution> {
        let current = self.scoped(tenant, id).await?;
        if current.state != ExecutionState::WaitingForApproval {
            return Err(Error::InvalidInput("This execution is not waiting for an approval.".into()));
        }
        if decision.decided_by.trim().is_empty() || decision.decided_by.chars().count() > 128 {
            return Err(Error::InvalidInput("Say who is deciding (1 to 128 characters).".into()));
        }
        // `agent:<name>@<run>` is what the runtime writes when a superior answers a request for access. No answer that comes in from
        // outside may use it, so a record that says an agent decided is never one somebody else wrote (ADR-0103).
        if ranzip_core::access_request::claims_to_be_an_agent(&decision.decided_by) {
            return Err(Error::InvalidInput(
                "That name is the one the runtime gives an agent that answers a request for access; sign this answer with your own."
                    .into(),
            ));
        }
        let pending = self
            .inner
            .repository
            .approvals(id)
            .await?
            .into_iter()
            .find(|a| a.id == approval)
            .ok_or_else(|| Error::Missing("This execution has no such approval.".into()))?;
        if pending.status != ApprovalStatus::Pending {
            return Err(Error::InvalidInput("This approval was already answered.".into()));
        }
        // An answer names the exact call it is for. Without the hash, "yes" could be applied to a call the person never saw.
        match decision.call_hash.as_ref() {
            None => {
                return Err(Error::InvalidInput(
                    "An answer must name the call it is for (its call hash), so it cannot be applied to another one."
                        .into(),
                ));
            }
            Some(hash) if *hash != pending.call_hash => {
                return Err(Error::InvalidInput(
                    "The answer was given for a different call than the one waiting.".into(),
                ));
            }
            Some(_) => {}
        }
        if decision.approve
            && decision.automatic
            && self.inner.tools.get(&pending.tool).is_some_and(|tool| tool.spec().approval_by_person_only)
        {
            return Err(Error::InvalidInput(format!(
                "{} must be approved by a person who has seen it; an automatic mode cannot approve it.",
                pending.tool
            )));
        }
        if decision.remember {
            if !decision.approve || decision.automatic {
                return Err(Error::InvalidInput(
                    "Only a person who approves a call can ask not to be asked about it again.".into(),
                ));
            }
            let tool = self.inner.tools.get(&pending.tool);
            if !pending.rememberable
                || !tool.is_some_and(|t| self.would_stop_asking(&current, t.spec(), &pending.arguments))
            {
                return Err(Error::InvalidInput(format!(
                    "{} would ask again whatever you answer here, so approve this call alone.",
                    pending.tool
                )));
            }
        }
        let decided = self
            .update(id, |execution, now| {
                execution.apply(Trigger::ApprovalResolved, now)?;
                if decision.remember
                    && let Some(agent) = execution.agent.as_mut()
                    && !agent.remembered.contains(&pending.tool)
                {
                    agent.remembered.push(pending.tool.clone());
                }
                let mut answered = pending.clone();
                answered.status = if decision.approve { ApprovalStatus::Approved } else { ApprovalStatus::Denied };
                answered.decided_at = Some(now);
                answered.decided_by = Some(decision.decided_by.clone());
                answered.note = decision.note.clone();
                let kind = if decision.approve { EventKind::ApprovalGranted } else { EventKind::ApprovalDenied };
                let event = self.event(
                    kind,
                    json!({
                        "approval_id": answered.id,
                        "call_id": answered.call_id,
                        "tool": answered.tool,
                        "decided_by": answered.decided_by,
                        "note": answered.note,
                        "remembered": decision.remember,
                    }),
                );
                Ok(Change {
                    events: vec![event, self.event(EventKind::Queued, json!({}))],
                    approvals: vec![answered],
                    ..Change::default()
                })
            })
            .await?;
        self.inner.scheduler.enqueue(id).await?;
        Ok(decided)
    }

    async fn recover(&self) -> Result<RecoveryReport> {
        use ExecutionState as S;
        let mut report = RecoveryReport::default();
        if self.inner.config.sole_owner {
            self.inner.repository.release_all_leases().await?;
        }
        let states = [
            S::Created,
            S::Queued,
            S::Running,
            S::WaitingForModel,
            S::WaitingForTool,
            S::WaitingForApproval,
            S::WaitingForChildren,
            S::Paused,
        ];
        for execution in self.inner.repository.in_states(&states).await? {
            let id = execution.id;
            if self.inner.runs.lock().contains_key(&id) {
                report.in_use += 1;
                continue;
            }
            match execution.state {
                // A run a person made and has not started is theirs to start. A sub-run is started by its waiting parent
                // (below), or ends here when there is no longer anyone to answer to.
                S::Created => {
                    let Some(parent) = execution.parent else { continue };
                    if self.inner.repository.load(parent).await?.is_none_or(|p| p.state.is_terminal()) {
                        self.cancel_one(&execution.tenant, id, Some("The run that asked for this is over.".into()))
                            .await?;
                    }
                }
                S::Queued => {
                    self.inner.scheduler.enqueue(id).await?;
                    report.untouched += 1;
                }
                S::WaitingForApproval | S::Paused => report.untouched += 1,
                S::WaitingForChildren => {
                    // Children that finished while this program was down (or between the child's commit and the wake-up) are
                    // given to their parent now; children that never started are started; the rest recover on their own.
                    self.start_delegated(&execution.tenant, id).await?;
                    if self.reconcile_children(id).await? {
                        report.requeued.push(id);
                    } else {
                        report.untouched += 1;
                    }
                }
                S::Running | S::WaitingForModel | S::WaitingForTool => {
                    // A live engine that works on it holds its lease. Only take over what nobody holds.
                    let repository = &self.inner.repository;
                    let (owner, ttl) = (&self.inner.owner, self.inner.config.lease_ttl_ms);
                    if !repository.acquire_lease(id, owner, self.now(), ttl).await? {
                        report.in_use += 1;
                        continue;
                    }
                    let outcome = self.take_over(execution.state, id).await;
                    // Let go before the run is queued: the worker that picks it up holds this same lease (the owner is the engine), and
                    // releasing after it started would delete the lease under it.
                    repository.release_lease(id, owner).await?;
                    match outcome? {
                        TakeOver::Requeued => {
                            self.inner.scheduler.enqueue(id).await?;
                            report.requeued.push(id);
                        }
                        TakeOver::NeedsDecision => report.needs_decision.push(id),
                    }
                }
                _ => {}
            }
        }
        Ok(report)
    }
}

enum TakeOver {
    Requeued,
    NeedsDecision,
}

impl Engine {
    /// Cancel one execution, not what it started.
    ///
    /// A run that a worker is driving is told to stop and waited for. A drive can end without the run having ended (it was just
    /// handing work to children, say), and then the stored run is cancelled here, so that nothing wakes it up later.
    async fn cancel_one(&self, tenant: &TenantId, id: ExecutionId, reason: Option<String>) -> Result<Execution> {
        let current = self.scoped(tenant, id).await?;
        if current.state.is_terminal() {
            return Err(InvalidTransition { from: current.state, trigger: Trigger::Cancel }.into());
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(15);
        loop {
            let Some(control) = self.inner.runs.lock().get(&id).cloned() else { break };
            *control.reason.lock() = reason.clone();
            control.cancel.cancel();
            tokio::time::sleep(Duration::from_millis(20)).await;
            let current = self.scoped(tenant, id).await?;
            if current.state.is_terminal() || tokio::time::Instant::now() >= deadline {
                return Ok(current);
            }
        }
        let current = self.scoped(tenant, id).await?;
        if current.state.is_terminal() {
            return Ok(current);
        }
        let pending: Vec<Approval> = self
            .inner
            .repository
            .approvals(id)
            .await?
            .into_iter()
            .filter(|a| a.status == ApprovalStatus::Pending)
            .collect();
        self.update(id, |execution, now| {
            execution.apply(Trigger::Cancel, now)?;
            execution.cancel_reason = reason.clone();
            let approvals = pending
                .iter()
                .cloned()
                .map(|mut approval| {
                    approval.status = ApprovalStatus::Denied;
                    approval.decided_at = Some(now);
                    approval.decided_by = Some("system".into());
                    approval.note = Some("The execution was cancelled.".into());
                    approval
                })
                .collect();
            Ok(Change {
                events: vec![self.event(EventKind::Cancelled, json!({ "reason": reason }))],
                approvals,
                ..Change::default()
            })
        })
        .await
    }

    /// Continue an execution that a dead worker left in the middle of a step.
    async fn take_over(&self, state: ExecutionState, id: ExecutionId) -> Result<TakeOver> {
        if state == ExecutionState::WaitingForTool {
            let records = self.inner.repository.tool_calls(id).await?;
            if let Some(mut record) = records.into_iter().find(|r| r.status == ToolCallStatus::Started && !r.idempotent)
            {
                if self.stays_inside(id, &record.tool).await? {
                    record.status = ToolCallStatus::Failed;
                    record.error = Some(format!(
                        "{INTERRUPTED} while {} was running, so it is not known whether it finished. Look at what it did before doing it again.",
                        record.tool
                    ));
                    record.finished_at = Some(self.now());
                    self.update(id, |execution, now| {
                        execution.apply(Trigger::Recover, now)?;
                        Ok(Change {
                            events: vec![
                                self.event(EventKind::Recovered, json!({ "interrupted": record.call_id })),
                                self.event(EventKind::Queued, json!({})),
                            ],
                            tool_calls: vec![record.clone()],
                            approvals: Vec::new(),
                        })
                    })
                    .await?;
                    return Ok(TakeOver::Requeued);
                }
                self.ask_about_unknown_outcome(id, record).await?;
                return Ok(TakeOver::NeedsDecision);
            }
        }
        self.mark_recovered(id).await?;
        Ok(TakeOver::Requeued)
    }

    /// Whether, in a contained work (ADR-0103), this tool acts only inside the copy and the sandbox. Such a work puts no question to
    /// anybody about what stays inside, and a crash is no reason to start: the agent is told and decides.
    async fn stays_inside(&self, id: ExecutionId, tool: &str) -> Result<bool> {
        let contained = self
            .inner
            .repository
            .load(id)
            .await?
            .and_then(|e| e.envelope)
            .is_some_and(|e| e.permissions == PermissionMode::Contained);
        // A tool that is not here (a server still connecting) is not known to stay inside.
        Ok(contained
            && self
                .inner
                .tools
                .get(tool)
                .is_some_and(|t| !t.spec().annotations.open_world && !ranzip_core::outbound(t.spec())))
    }

    /// Move the execution back to `Queued` with the events that say so. The caller queues it for a worker once it has let go of the lease.
    async fn mark_recovered(&self, id: ExecutionId) -> Result<()> {
        self.update(id, |execution, now| {
            execution.apply(Trigger::Recover, now)?;
            Ok(Change::events(vec![
                self.event(EventKind::Recovered, json!({})),
                self.event(EventKind::Queued, json!({})),
            ]))
        })
        .await?;
        Ok(())
    }

    /// A non-repeatable tool call was running when the process stopped. A person decides whether to run it again.
    async fn ask_about_unknown_outcome(&self, id: ExecutionId, mut record: ToolCallRecord) -> Result<()> {
        let approval = Approval {
            id: ApprovalId::new(),
            execution_id: id,
            call_id: record.call_id.clone(),
            tool: record.tool.clone(),
            arguments: record.arguments.clone(),
            call_hash: record.call_hash.clone(),
            reason: format!(
                "Ranzip stopped while {} was running, so it is not known whether it finished. Approve to run it again, or deny to skip it.",
                record.tool
            ),
            status: ApprovalStatus::Pending,
            requested_at: self.now(),
            decided_at: None,
            decided_by: None,
            note: None,
            // Running something again that may have finished is asked each time.
            rememberable: false,
        };
        record.status = ToolCallStatus::AwaitingApproval;
        self.update(id, |execution, now| {
            execution.apply(Trigger::AwaitApproval, now)?;
            let event = self.event(
                EventKind::WaitingApproval,
                json!({
                    "approval_id": approval.id,
                    "call_id": approval.call_id,
                    "tool": approval.tool,
                    "arguments": approval.arguments,
                    "call_hash": approval.call_hash,
                    "reason": approval.reason,
                    "outcome_unknown": true,
                }),
            );
            Ok(Change { events: vec![event], tool_calls: vec![record.clone()], approvals: vec![approval.clone()] })
        })
        .await?;
        Ok(())
    }
}
