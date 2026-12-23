//! The router: turns "which model?" into an ordered list of candidates, tries them, and falls back (ADR-0010).
//!
//! It is itself a `ModelGateway`, so the runtime sees one model. The request's `model` is what a person typed:
//! `provider/model`, a short alias, or `route:<name>`.

use std::collections::{BTreeMap, HashMap};
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::{Mutex, RwLock};
use ranzip_core::{
    Clock, EmbeddingRequest, EmbeddingResponse, Message, ModelError, ModelErrorKind, ModelGateway, ModelProfile,
    ModelRequest, ModelResponse, NoSink, RouteAttempt, RouteTrace, StepPhase, SystemClock, TextSink, Timestamp,
};
use tokio_util::sync::CancellationToken;

use crate::catalog::{Catalog, Latency, ModelInfo};
use crate::config::{Capability, Order, ProviderConfig, ProviderKind, ProvidersConfig, Selector};

/// One provider instance the router can use.
#[derive(Clone)]
pub struct ProviderEntry {
    /// Its configuration.
    pub config: ProviderConfig,
    /// The gateway that talks to it.
    pub gateway: Arc<dyn ModelGateway>,
    /// True when it runs on this computer.
    pub local: bool,
    /// How to ask it which models it offers, when it can say.
    pub discover: Option<Arc<dyn crate::adapter::Discover>>,
    /// True when the provider needs a key, is not on this computer and no key can be found for it. Allocation never offers its
    /// models (a call would only fail with an authentication error); a person who names one still gets that error.
    pub missing_key: bool,
}

/// Names the account a call to a provider used. Implemented by the layer that keeps accounts.
pub trait AccountLabels: Send + Sync {
    /// The label of the account calls to `provider` use now, noting that it was used. `None` when the provider has no
    /// saved account (its key comes from the environment).
    fn used(&self, provider: &str) -> Option<String>;
}

/// A candidate: a provider instance and one of its models.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Candidate {
    /// The provider instance.
    pub provider: String,
    /// The model id.
    pub model: String,
    /// The variant named after a `#`, when there is one.
    pub variant: Option<String>,
}

impl Candidate {
    pub fn label(&self) -> String {
        match &self.variant {
            Some(variant) => format!("{}/{}#{variant}", self.provider, self.model),
            None => format!("{}/{}", self.provider, self.model),
        }
    }
}

/// What a selector resolved to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// The candidates, before filtering and ordering.
    pub candidates: Vec<Candidate>,
    /// Required capabilities.
    pub require: Vec<Capability>,
    /// How to order the ones that qualify.
    pub order: Order,
    /// Only providers on this computer.
    pub local_only: bool,
    /// True when a person named exactly one model: no fallback to another model.
    pub explicit: bool,
}

/// What the configuration decides. It is replaced as a whole when the configuration is read again, so a call that is under
/// way finishes with the table it started with.
struct Table {
    providers: HashMap<String, ProviderEntry>,
    config: Arc<ProvidersConfig>,
    catalog: RwLock<Catalog>,
    default_selector: RwLock<Option<String>>,
}

/// Why a model is not asked first for a while.
#[derive(Clone, Copy, Debug)]
struct Rest {
    until: Timestamp,
    /// How many times in a row it was limited: each one doubles the rest, and an answer starts over.
    limited: u32,
}

/// The rest after the first rate limit, when the provider asks for no more.
const LIMIT_REST_MS: u64 = 15_000;
/// The longest a model rests for being limited again and again. A provider that asks for longer is obeyed.
const LONGEST_REST_MS: u64 = 30 * 60 * 1_000;

/// The routing table and the gateways behind it.
pub struct Router {
    accounts: Option<Arc<dyn AccountLabels>>,
    table: RwLock<Arc<Table>>,
    /// What discovery found, kept so a table that replaces this one knows it too.
    discovered: Mutex<BTreeMap<(String, String), ModelInfo>>,
    local_only: bool,
    cooldowns: Mutex<HashMap<(String, String), Rest>>,
    clock: Arc<dyn Clock>,
}

impl Router {
    /// A router over these providers.
    pub fn new(providers: Vec<ProviderEntry>, config: ProvidersConfig, catalog: Catalog) -> Self {
        let table = Table {
            providers: providers.into_iter().map(|p| (p.config.name.clone(), p)).collect(),
            config: Arc::new(config),
            catalog: RwLock::new(catalog),
            default_selector: RwLock::new(None),
        };
        Self {
            accounts: None,
            table: RwLock::new(Arc::new(table)),
            discovered: Mutex::new(BTreeMap::new()),
            local_only: false,
            cooldowns: Mutex::new(HashMap::new()),
            clock: Arc::new(SystemClock),
        }
    }

    /// Say which account answered each call (ADR-0073).
    pub fn with_accounts(mut self, accounts: Arc<dyn AccountLabels>) -> Self {
        self.accounts = Some(accounts);
        self
    }

    fn account_of(&self, provider: &str) -> Option<String> {
        self.accounts.as_ref().and_then(|a| a.used(provider))
    }

    /// What `default` means when the configuration does not say.
    pub fn with_default(self, selector: &str) -> Self {
        *self.table().default_selector.write() = Some(selector.to_string());
        self
    }

    /// Only use providers on this computer, whatever the routes say.
    pub fn local_only(mut self, on: bool) -> Self {
        self.local_only = on;
        self
    }

    /// Use another clock (tests control the cooldowns with it).
    pub fn with_clock(mut self, clock: Arc<dyn Clock>) -> Self {
        self.clock = clock;
        self
    }

    fn table(&self) -> Arc<Table> {
        self.table.read().clone()
    }

    /// Take the providers, the configuration, the catalogue and the default of `fresh`, built from the configuration as it
    /// is now. The next call uses them; one under way finishes as it started. Models discovery found are kept for the
    /// providers that still point at the same place, and every provider gets a new chance after a failure.
    pub fn reload(&self, fresh: Router) {
        let next = fresh.table();
        let before = self.table();
        {
            let mut discovered = self.discovered.lock();
            discovered.retain(|(provider, _), _| match (before.place_of(provider), next.place_of(provider)) {
                (Some(old), Some(new)) => old == new,
                _ => false,
            });
            let mut catalog = next.catalog.write();
            for ((provider, id), model) in discovered.iter() {
                // What the new catalogue already says about a model (a price, that it is turned off) stands.
                if catalog.get(provider, id).is_none() {
                    let _ = catalog.insert(model.clone());
                }
            }
        }
        *self.table.write() = next;
        self.cooldowns.lock().clear();
    }

    /// The provider instances.
    pub fn providers(&self) -> Vec<ProviderEntry> {
        self.table().providers.values().cloned().collect()
    }

    /// One provider instance.
    pub fn provider(&self, name: &str) -> Option<ProviderEntry> {
        self.table().providers.get(name).cloned()
    }

    /// The configuration in use.
    pub fn config(&self) -> Arc<ProvidersConfig> {
        self.table().config.clone()
    }

    /// Learn about models found by discovery. What the configuration says about a model wins over what discovery says, and
    /// so does what the catalogue knows over a listing that only gives a name (assumed numbers, no price).
    pub fn learn(&self, models: Vec<ModelInfo>) {
        let table = self.table();
        let mut discovered = self.discovered.lock();
        let mut catalog = table.catalog.write();
        for model in models {
            if table.config.models.iter().any(|m| m.provider == model.provider && m.id == model.id) {
                continue;
            }
            if model.assumed && catalog.get(&model.provider, &model.id).is_some_and(|known| !known.assumed) {
                continue;
            }
            if catalog.insert(model.clone()).is_ok() {
                discovered.insert((model.provider.clone(), model.id.clone()), model);
            }
        }
    }

    /// What is known about a model.
    pub fn model_info(&self, provider: &str, model: &str) -> Option<ModelInfo> {
        self.table().model_info(provider, model)
    }

    /// What `input_tokens` and `output_tokens` would cost, in millionths of a dollar, on the model a request for `model` would try first. A model on
    /// this computer costs nothing (`Some(0)`); `None` means the price is not known, which is not the same as free.
    pub fn price_of(&self, model: &str, input_tokens: u64, output_tokens: u64) -> Option<u64> {
        let table = self.table();
        let resolved = table.resolve(model, StepPhase::Start, 0).ok()?;
        let candidate = resolved.candidates.first()?;
        let local = table.providers.get(&candidate.provider).is_some_and(|entry| entry.local);
        let usage = ranzip_core::Usage { input_tokens, output_tokens, ..ranzip_core::Usage::default() };
        match table.model_info(&candidate.provider, &candidate.model).and_then(|info| info.price) {
            Some(price) => Some(price.cost_micros(&usage)),
            None => local.then_some(0),
        }
    }

    /// Every model known so far, of the providers that were not removed.
    pub fn known_models(&self) -> Vec<ModelInfo> {
        let table = self.table();
        let catalog = table.catalog.read();
        catalog.list().filter(|m| !table.config.removed.contains(&m.provider)).cloned().collect()
    }

    /// The chat models a task could be given right now, as allocation sees them (ADR-0098): the provider is connected (it has the key it
    /// needs) and on, the policy
    /// and `allowed` let it through, it can use tools, and it is not turned off. Each has a class from its catalogue tier and what a
    /// typical call costs (20 000 tokens in, 2 000 out), which is nothing on this computer and unknown when the price is.
    ///
    /// An empty `allowed` means any model, as everywhere. A caller that has the list two runs share (`shared_models`) must not pass
    /// it when it is empty, because an empty answer there means they share **nothing**: it must give no models at all.
    pub fn usable_models(&self, allowed: &[String]) -> Vec<ranzip_core::ModelOption> {
        let table = self.table();
        let typical =
            ranzip_core::Usage { input_tokens: 20_000, output_tokens: 2_000, ..ranzip_core::Usage::default() };
        let catalog = table.catalog.read();
        let mut out: Vec<ranzip_core::ModelOption> = Vec::new();
        for info in catalog.list() {
            let Some(entry) = table.providers.get(&info.provider) else { continue };
            if !entry.config.enabled
                || entry.missing_key
                || table.config.policy.refuses(&info.provider).is_some()
                || (table.config.local_only && !entry.local)
                || info.disabled
                || info.kind == crate::catalog::ModelKind::Embeddings
                || !info.tools
                || !ranzip_core::model_allowed(allowed, Some(&info.provider), &info.id)
            {
                continue;
            }
            let call_cost_micros = match &info.price {
                Some(price) => Some(price.cost_micros(&typical)),
                None => entry.local.then_some(0),
            };
            let tier = Some(info.tier).filter(|t| *t > 0);
            out.push(ranzip_core::ModelOption {
                selector: format!("{}/{}", info.provider, info.id),
                class: ranzip_core::ModelClass::of_tier(tier),
                call_cost_micros,
            });
        }
        out.sort_by(|a, b| a.selector.cmp(&b.selector));
        out.dedup_by(|a, b| a.selector == b.selector);
        // A model that is resting would fail the task it is given, so it is left out, unless that would leave nothing to try.
        let now = self.clock.now();
        let cooldowns = self.cooldowns.lock();
        let resting = |m: &ranzip_core::ModelOption| {
            m.selector
                .split_once('/')
                .and_then(|(p, id)| cooldowns.get(&(p.to_string(), id.to_string())))
                .is_some_and(|rest| rest.until > now)
        };
        if out.iter().any(|m| !resting(m)) {
            out.retain(|m| !resting(m));
        }
        out
    }

    /// Turn what a person typed into candidates. `phase` picks the route's list for that phase, when it has one.
    pub fn resolve(&self, selector: &str, phase: StepPhase) -> Result<Resolved, String> {
        self.table().resolve(selector, phase, 0)
    }
}

impl Table {
    /// What a provider is and where it is, also when it is turned off.
    fn place_of(&self, provider: &str) -> Option<(ProviderKind, Option<String>)> {
        let of = |config: &ProviderConfig| (config.kind, config.base_url.clone());
        match self.providers.get(provider) {
            Some(entry) => Some(of(&entry.config)),
            None => self.config.instances().iter().find(|p| p.name == provider).map(of),
        }
    }

    fn model_info(&self, provider: &str, model: &str) -> Option<ModelInfo> {
        self.catalog.read().get(provider, model).cloned()
    }

    fn resolve(&self, selector: &str, phase: StepPhase, depth: u8) -> Result<Resolved, String> {
        if depth > 2 {
            return Err(format!("“{selector}” points around in a circle."));
        }
        match Selector::parse(selector)? {
            Selector::Model { provider, model, variant } => {
                if !self.providers.contains_key(&provider) {
                    let known: Vec<&str> = self.providers.keys().map(String::as_str).collect();
                    return Err(format!("There is no provider called “{provider}”. Known: {}.", known.join(", ")));
                }
                Ok(Resolved {
                    candidates: vec![Candidate { provider, model, variant }],
                    require: Vec::new(),
                    order: Order::Listed,
                    local_only: false,
                    explicit: true,
                })
            }
            Selector::Route(name) => {
                let route = self.config.route(&name).ok_or_else(|| format!("There is no route called “{name}”."))?;
                let list = match phase {
                    StepPhase::Start => route.start.as_ref(),
                    StepPhase::Continue => route.continue_.as_ref(),
                    StepPhase::Retry => route.retry.as_ref(),
                }
                .unwrap_or(&route.candidates);
                let mut candidates = Vec::new();
                for entry in list {
                    match Selector::parse(entry)? {
                        Selector::Model { provider, model, variant } => {
                            candidates.push(Candidate { provider, model, variant })
                        }
                        _ => return Err(format!("Route “{name}” lists “{entry}”, which is not a model.")),
                    }
                }
                Ok(Resolved {
                    candidates,
                    require: route.require.clone(),
                    order: route.order,
                    local_only: route.local_only,
                    explicit: false,
                })
            }
            Selector::Alias(name) => {
                if let Some(target) = self.config.alias.get(&name) {
                    return self.resolve(target, phase, depth + 1);
                }
                match name.as_str() {
                    "demo" => self.resolve("sim/demo", phase, depth + 1),
                    "script" => self.resolve("sim/script", phase, depth + 1),
                    "default" => match self.default_selector.read().as_deref() {
                        Some(target) => self.resolve(target, phase, depth + 1),
                        None => Err("No default model is set. Choose one under AI models in the app, name one with --model provider/model, or add `default = \"…\"` under [alias] in providers.toml.".into()),
                    },
                    other => Err(format!("“{other}” is not a model, an alias or a route. Try provider/model, such as anthropic/claude-opus-5-5.")),
                }
            }
        }
    }

    /// Filter and order the candidates for one request. Returns the ones to try and, for the ones left out, why.
    fn plan(&self, local_only: bool, resolved: &Resolved, request: &ModelRequest) -> (Vec<Candidate>, Vec<String>) {
        let local_only = local_only || self.config.local_only || resolved.local_only;
        let mut require = resolved.require.clone();
        if !request.tools.is_empty() && !require.contains(&Capability::Tools) {
            require.push(Capability::Tools);
        }
        let needed = estimate_tokens(request);
        let mut kept: Vec<(Candidate, Option<ModelInfo>)> = Vec::new();
        let mut left_out = Vec::new();
        for candidate in &resolved.candidates {
            let Some(entry) = self.providers.get(&candidate.provider) else {
                left_out.push(format!("{}: no such provider", candidate.label()));
                continue;
            };
            if !entry.config.enabled {
                left_out.push(format!("{}: the provider is turned off", candidate.label()));
                continue;
            }
            if let Some(why) = self.config.policy.refuses(&candidate.provider) {
                left_out.push(format!("{}: {why}", candidate.label()));
                continue;
            }
            if !ranzip_core::model_allowed(&request.allowed_models, Some(&candidate.provider), &candidate.model) {
                left_out.push(format!("{}: this agent may not use it", candidate.label()));
                continue;
            }
            if local_only && !entry.local {
                left_out.push(format!("{}: it is not on this computer (local only)", candidate.label()));
                continue;
            }
            let info = self.model_info(&candidate.provider, &candidate.model);
            if let Some(name) = &candidate.variant
                && let Err(why) = self.variant_for(&candidate.provider, &candidate.model, name, info.as_ref())
            {
                left_out.push(format!("{}: {why}", candidate.label()));
                continue;
            }
            if let Some(info) = &info {
                if info.disabled {
                    left_out.push(format!("{}: the model is turned off", candidate.label()));
                    continue;
                }
                if info.kind == crate::catalog::ModelKind::Embeddings {
                    left_out.push(format!("{}: it is an embeddings model, not a chat model", candidate.label()));
                    continue;
                }
                if require.contains(&Capability::Tools) && !info.tools {
                    left_out.push(format!("{}: it cannot use tools", candidate.label()));
                    continue;
                }
                if require.contains(&Capability::Vision) && !info.vision {
                    left_out.push(format!("{}: it cannot read images", candidate.label()));
                    continue;
                }
                let room = info.context_window.saturating_sub(info.max_output.min(info.context_window / 2));
                if needed > room {
                    left_out.push(format!("{}: the conversation is too long for it", candidate.label()));
                    continue;
                }
            }
            kept.push((candidate.clone(), info));
        }
        match resolved.order {
            Order::Listed => {}
            Order::Cheapest => kept.sort_by(|a, b| price_key(&a.1).total_cmp(&price_key(&b.1))),
            Order::Fastest => kept.sort_by_key(|(_, info)| info.as_ref().map(|i| i.latency).unwrap_or(Latency::Slow)),
            Order::Best => kept.sort_by_key(|(_, info)| std::cmp::Reverse(info.as_ref().map(|i| i.tier).unwrap_or(0))),
        }
        (kept.into_iter().map(|(c, _)| c).collect(), left_out)
    }

    /// The settings of a variant: the built-in effort level of that name, then the provider's variant, then the model's.
    fn variant_for(
        &self,
        provider: &str,
        model: &str,
        name: &str,
        info: Option<&ModelInfo>,
    ) -> Result<crate::catalog::Variant, String> {
        let _ = model;
        let mut found: Option<crate::catalog::Variant> = crate::catalog::Variant::builtin(name);
        let layers = self
            .providers
            .get(provider)
            .map(|entry| entry.config.variants.iter())
            .into_iter()
            .flatten()
            .chain(info.map(|i| i.variants.iter()).into_iter().flatten());
        for layer in layers.filter(|v| v.name == name) {
            found = Some(match found {
                Some(base) => base.overlaid(layer),
                None => layer.clone(),
            });
        }
        found.ok_or_else(|| {
            format!("there is no variant called “{name}” (the built-in ones are low, medium, high, xhigh and max)")
        })
    }

    /// Put a candidate's model and variant into a request.
    fn address(&self, candidate: &Candidate, request: &mut ModelRequest) {
        request.model = candidate.model.clone();
        let info = self.model_info(&candidate.provider, &candidate.model);
        // A model that cannot read images (or one the catalogue knows nothing about) is told they were there, not sent them.
        if !info.as_ref().is_some_and(|i| i.vision) {
            ranzip_core::strip_images(request, "this model cannot read images");
        }
        let Some(name) = &candidate.variant else { return };
        let Ok(variant) = self.variant_for(&candidate.provider, &candidate.model, name, info.as_ref()) else { return };
        if variant.effort.is_some() {
            request.params.effort = variant.effort;
        }
        if variant.thinking_budget.is_some() || !variant.body.is_empty() {
            request.tuning = Some(ranzip_core::Tuning { thinking_budget: variant.thinking_budget, body: variant.body });
        }
    }
}

impl Router {
    fn cooling(&self, candidate: &Candidate) -> bool {
        let now = self.clock.now();
        self.cooldowns
            .lock()
            .get(&(candidate.provider.clone(), candidate.model.clone()))
            .is_some_and(|rest| rest.until > now)
    }

    /// It answered: what was counted against it is forgotten.
    fn rested(&self, candidate: &Candidate) {
        self.cooldowns.lock().remove(&(candidate.provider.clone(), candidate.model.clone()));
    }

    fn cool_down(&self, candidate: &Candidate, error: &ModelError) {
        let (asked_ms, limit) = match error {
            ModelError::Provider { kind: ModelErrorKind::RateLimited, retry_after_ms, .. } => {
                (retry_after_ms.unwrap_or(0), true)
            }
            ModelError::Provider { kind: ModelErrorKind::Unavailable, .. } | ModelError::Transient { .. } => {
                (5_000, false)
            }
            ModelError::Provider { kind: ModelErrorKind::Auth, .. } => (10_000, false),
            _ => return,
        };
        let now = self.clock.now();
        let mut cooldowns = self.cooldowns.lock();
        let rest = cooldowns
            .entry((candidate.provider.clone(), candidate.model.clone()))
            .or_insert(Rest { until: now, limited: 0 });
        let mut wait_ms = asked_ms;
        if limit {
            // Calls that were already on their way when it was limited are the same limit, not one more.
            if rest.until <= now || rest.limited == 0 {
                rest.limited = rest.limited.saturating_add(1);
            }
            let grown = LIMIT_REST_MS.saturating_mul(1 << rest.limited.saturating_sub(1).min(20));
            wait_ms = wait_ms.max(grown.min(LONGEST_REST_MS));
        }
        rest.until = rest.until.max(now.plus_millis(wait_ms));
    }
}

/// A rough count of what a request holds, to leave out models whose window it would not fit.
fn estimate_tokens(request: &ModelRequest) -> u64 {
    let messages: u64 = request.messages.iter().map(Message::estimated_tokens).sum();
    let tools: u64 =
        request.tools.iter().map(|t| (t.description.len() + t.input_schema.to_string().len()) as u64 / 4 + 8).sum();
    messages + tools
}

fn price_key(info: &Option<ModelInfo>) -> f64 {
    info.as_ref().and_then(|i| i.price).map(|p| p.output).unwrap_or(f64::MAX)
}

#[async_trait]
impl ModelGateway for Router {
    /// A batch goes to the first provider the request would be sent to. There is no fallback: a batch is one provider's.
    async fn batch_submit(
        &self,
        requests: Vec<(String, ModelRequest)>,
        cancel: CancellationToken,
    ) -> Result<ranzip_core::BatchHandle, ModelError> {
        let Some((_, first)) = requests.first() else {
            return Err(ModelError::provider(ModelErrorKind::Invalid, "There is nothing to put in a batch."));
        };
        let table = self.table();
        let resolved = table
            .resolve(&first.model, first.phase, 0)
            .map_err(|e| ModelError::provider(ModelErrorKind::Invalid, e))?;
        let (candidates, left_out) = table.plan(self.local_only, &resolved, first);
        let Some(candidate) = candidates.first() else {
            return Err(ModelError::provider(
                ModelErrorKind::Invalid,
                format!("No model can answer this batch: {}.", left_out.join("; ")),
            ));
        };
        let Some(entry) = table.providers.get(&candidate.provider) else {
            return Err(ModelError::provider(ModelErrorKind::Invalid, "The provider is not set up."));
        };
        let requests = requests
            .into_iter()
            .map(|(id, mut request)| {
                table.address(candidate, &mut request);
                (id, request)
            })
            .collect();
        let mut handle = entry.gateway.batch_submit(requests, cancel).await?;
        handle.provider = candidate.provider.clone();
        Ok(handle)
    }

    async fn batch_poll(
        &self,
        batch: &ranzip_core::BatchHandle,
        cancel: CancellationToken,
    ) -> Result<ranzip_core::BatchState, ModelError> {
        let Some(entry) = self.provider(&batch.provider) else {
            return Err(ModelError::provider(
                ModelErrorKind::Invalid,
                format!("The provider {} that holds this batch is not set up any more.", batch.provider),
            ));
        };
        entry.gateway.batch_poll(batch, cancel).await
    }

    async fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        self.generate_live(request, cancel, Arc::new(NoSink)).await
    }

    /// A model that fails after it has started writing leaves its text behind, so the sink is reset before the next try.
    async fn generate_live(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
        sink: Arc<dyn TextSink>,
    ) -> Result<ModelResponse, ModelError> {
        let table = self.table();
        let resolved = table
            .resolve(&request.model, request.phase, 0)
            .map_err(|e| ModelError::provider(ModelErrorKind::Invalid, e))?;
        let (candidates, left_out) = table.plan(self.local_only, &resolved, &request);
        if candidates.is_empty() {
            let why = if left_out.is_empty() { "nothing was listed".to_string() } else { left_out.join("; ") };
            return Err(ModelError::provider(
                ModelErrorKind::Invalid,
                format!("No model can answer this request: {why}."),
            ));
        }
        // Candidates that rested after a recent failure go last: tried only if everything else fails.
        let (ready, resting): (Vec<_>, Vec<_>) = candidates.into_iter().partition(|c| !self.cooling(c));
        let mut attempts: Vec<RouteAttempt> = Vec::new();
        let mut last_error: Option<ModelError> = None;
        for candidate in ready.into_iter().chain(resting) {
            if cancel.is_cancelled() {
                return Err(ModelError::Cancelled);
            }
            let Some(entry) = table.providers.get(&candidate.provider) else { continue };
            let mut attempt_request = request.clone();
            table.address(&candidate, &mut attempt_request);
            match entry.gateway.generate_live(attempt_request, cancel.clone(), sink.clone()).await {
                Ok(mut response) => {
                    self.rested(&candidate);
                    attempts.push(RouteAttempt {
                        provider: candidate.provider.clone(),
                        model: candidate.model.clone(),
                        outcome: "ok".into(),
                    });
                    response.provider = Some(candidate.provider.clone());
                    response.account = self.account_of(&candidate.provider);
                    response.route = Some(RouteTrace { attempts });
                    return Ok(response);
                }
                Err(error) => {
                    sink.reset();
                    let kind = error.kind();
                    attempts.push(RouteAttempt {
                        provider: candidate.provider.clone(),
                        model: candidate.model.clone(),
                        outcome: kind.as_str().into(),
                    });
                    if kind == ModelErrorKind::Cancelled {
                        return Err(error);
                    }
                    self.cool_down(&candidate, &error);
                    if !kind.allows_fallback() || resolved.explicit {
                        return Err(error);
                    }
                    last_error = Some(error);
                }
            }
        }
        let tried: Vec<String> =
            attempts.iter().map(|a| format!("{}/{} ({})", a.provider, a.model, a.outcome)).collect();
        let kind = last_error.as_ref().map(ModelError::kind).unwrap_or(ModelErrorKind::Unavailable);
        let retry_after_ms = match &last_error {
            Some(ModelError::Provider { retry_after_ms, .. }) => *retry_after_ms,
            _ => None,
        };
        let detail = last_error.map(|e| format!(" Last error: {e}")).unwrap_or_default();
        Err(ModelError::Provider {
            kind,
            message: format!("No model could answer. Tried: {}.{detail}", tried.join(", ")),
            retry_after_ms,
        })
    }

    /// Embeddings go to exactly one explicit `provider/model` (or an alias that names one). Never a route, and never a
    /// fallback: vectors of different models cannot be compared (ADR-0014). `local_only` is respected.
    async fn embed(
        &self,
        request: EmbeddingRequest,
        cancel: CancellationToken,
    ) -> Result<EmbeddingResponse, ModelError> {
        let invalid = |message: String| ModelError::provider(ModelErrorKind::Invalid, message);
        let table = self.table();
        let resolved = table.resolve(&request.model, StepPhase::Start, 0).map_err(invalid)?;
        let [candidate] = resolved.candidates.as_slice() else {
            return Err(invalid(
                "Embeddings need one model, such as ollama/all-minilm. A route is not used, because vectors of different models cannot be compared."
                    .into(),
            ));
        };
        let entry = table
            .providers
            .get(&candidate.provider)
            .ok_or_else(|| invalid(format!("There is no provider called “{}”.", candidate.provider)))?;
        if !entry.config.enabled {
            return Err(invalid(format!("The provider “{}” is turned off.", candidate.provider)));
        }
        if (self.local_only || table.config.local_only) && !entry.local {
            return Err(invalid(format!(
                "{} is not on this computer, and only local providers are allowed (local only).",
                candidate.provider
            )));
        }
        let mut asked = request;
        asked.model = candidate.model.clone();
        let mut response = entry.gateway.embed(asked, cancel).await?;
        response.provider = Some(candidate.provider.clone());
        Ok(response)
    }

    fn embedding_profile(&self, model: &str) -> Option<ranzip_core::EmbeddingProfile> {
        let table = self.table();
        let resolved = table.resolve(model, StepPhase::Start, 0).ok()?;
        let [candidate] = resolved.candidates.as_slice() else { return None };
        table.providers.get(&candidate.provider)?.gateway.embedding_profile(&candidate.model)
    }

    fn describe(&self, model: &str) -> Option<ModelProfile> {
        let table = self.table();
        let resolved = table.resolve(model, StepPhase::Start, 0).ok()?;
        let profiles: Vec<ModelProfile> = resolved
            .candidates
            .iter()
            .filter_map(|c| {
                let local = table.providers.get(&c.provider).is_some_and(|entry| entry.local);
                table
                    .model_info(&c.provider, &c.model)
                    .map(|i| ModelProfile { priced: i.profile().priced || local, ..i.profile() })
                    .or_else(|| table.providers.get(&c.provider)?.gateway.describe(&c.model))
            })
            .collect();
        // The smallest window and output limit: whichever candidate answers, the conversation fits.
        let known = profiles.len() == resolved.candidates.len() && !profiles.is_empty();
        known.then(|| ModelProfile {
            context_window: profiles.iter().map(|p| p.context_window).min().unwrap_or(0),
            max_output: profiles.iter().map(|p| p.max_output).min().unwrap_or(0),
            tools: profiles.iter().all(|p| p.tools),
            vision: profiles.iter().all(|p| p.vision),
            priced: profiles.iter().all(|p| p.priced),
        })
    }
}

impl ranzip_core::ModelCatalog for Router {
    fn usable_models(&self, allowed: &[String]) -> Vec<ranzip_core::ModelOption> {
        Router::usable_models(self, allowed)
    }
}
