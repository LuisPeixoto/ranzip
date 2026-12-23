//! Escalation (ADR-0098) through a real engine: a delegated task that fails in a way a stronger model can change is tried again on the
//! next class, within what the parent has left and what the lists allow, and what it cost is the parent's, every attempt counted.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ranzip_agents::{AgentAsk, AgentPlanner, ModelResolver, prepare};
use ranzip_core::{
    AgentSlug, AgentSpec, AgentStore, AllocationPolicy, AllocationRequest, Choice, DelegateTool, ExecutionEngine,
    ExecutionId, ExecutionState as S, FinishReason, ModelAllocator, ModelClass, ModelError, ModelErrorKind,
    ModelGateway, ModelRequest, ModelResponse, Role, TenantId, Timestamp, ToolCallId, ToolCallRequest, ToolRegistry,
    Usage, Why,
};
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry, MemoryRepository};
use ranzip_store::SqliteAgentStore;
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        Ok(match model.split_once('/') {
            Some((provider, name)) => vec![(Some(provider.to_string()), name.to_string())],
            None => vec![(None, model.to_string())],
        })
    }
}

fn usage() -> Usage {
    Usage { input_tokens: 10, output_tokens: 5, cost_micros: 100, model_calls: 1, ..Usage::default() }
}

/// A response from the model the request named, with the provider that answered, as the router sets it.
fn answered(request: &ModelRequest, text: &str, calls: Vec<ToolCallRequest>, finish: FinishReason) -> ModelResponse {
    let (provider, model) = match request.model.split_once('/') {
        Some((provider, model)) => (Some(provider.to_string()), model.to_string()),
        None => (None, request.model.clone()),
    };
    let mut response = ModelResponse::new(model, text.to_string(), calls, usage(), finish);
    response.provider = provider;
    response
}

fn say(request: &ModelRequest, text: &str) -> ModelResponse {
    answered(request, text, vec![], FinishReason::Stop)
}

/// The lead delegates one task that must answer `{"ok": true}`. What a child does depends on the model it was given: the small and the
/// middle one answer words that are not what was asked, the big one answers right, `down` models are unavailable.
struct Models;

#[async_trait]
impl ModelGateway for Models {
    async fn generate(&self, request: ModelRequest, _cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        let prompt =
            request.messages.iter().find(|m| m.role == Role::User).map(|m| m.content.clone()).unwrap_or_default();
        let result = request.messages.iter().rev().find(|m| m.role == Role::Tool).map(|m| m.content.clone());
        if prompt.starts_with("LEAD") {
            return Ok(match result {
                Some(text) => say(&request, &format!("results: {text}")),
                None => {
                    let mut asked = json!({
                        "agent": "worker", "task": prompt.trim_start_matches("LEAD").trim(),
                        "expected_output": {"type": "object", "required": ["ok"]},
                        "kind": "code", "complexity": "medium"
                    });
                    if prompt.contains("planned") {
                        asked["plan_task"] = json!("T1");
                    }
                    let call = ToolCallRequest {
                        id: ToolCallId(String::new()),
                        provider_id: None,
                        tool: "agents.delegate".into(),
                        arguments: json!({ "tasks": [asked] }),
                    };
                    ModelResponse::new(
                        request.model.clone(),
                        String::new(),
                        vec![call],
                        usage(),
                        FinishReason::ToolCalls,
                    )
                }
            });
        }
        let model = request.model.as_str();
        if model.contains("down") {
            return Err(ModelError::Permanent("the provider refused".into()));
        }
        if model.contains("gone") {
            return Err(ModelError::provider(ModelErrorKind::NotFound, "no such model"));
        }
        if model.contains("limited") {
            return Err(ModelError::provider(ModelErrorKind::RateLimited, "free usage limit reached"));
        }
        if model.contains("badkey") {
            return Err(ModelError::provider(ModelErrorKind::Auth, "the key is wrong"));
        }
        if model.contains("big") {
            return Ok(say(&request, r#"{"ok": true}"#));
        }
        // A task of a plan asks no shape of its answer: the weak model fails it by running out of steps.
        if prompt.contains("planned") {
            let again = ToolCallRequest {
                id: ToolCallId(String::new()),
                provider_id: None,
                tool: "nothing.here".into(),
                arguments: json!({}),
            };
            if !model.contains("big") {
                return Ok(answered(&request, "", vec![again], FinishReason::ToolCalls));
            }
            return Ok(say(&request, "done"));
        }
        // Words, not the data that was asked for: the answer is rejected until the child runs out of tries.
        Ok(say(&request, "not what was asked"))
    }
}

/// Chooses the class of the first try from `first` and then whatever class is asked for, one model per class.
struct Ladder {
    first: ModelClass,
    max_escalations: u8,
    allocated: bool,
    asked: parking_lot::Mutex<Vec<Option<ModelClass>>>,
}

impl Ladder {
    fn new(first: ModelClass, max_escalations: u8) -> Arc<Self> {
        Arc::new(Self { first, max_escalations, allocated: true, asked: Default::default() })
    }
}

#[async_trait]
impl ModelAllocator for Ladder {
    async fn allocate(&self, request: &AllocationRequest<'_>) -> Option<Choice> {
        self.asked.lock().push(request.at_least);
        let class = request.at_least.map_or(self.first, |floor| floor.max(self.first));
        let selector = match class {
            ModelClass::Economy => "small/x",
            ModelClass::Standard => "mid/y",
            ModelClass::Advanced => "big/z",
        };
        Some(Choice { selector: selector.into(), class, reasons: vec![Why::WorkerClass], allocated: self.allocated })
    }

    async fn policy(&self, _tenant: &TenantId) -> Option<AllocationPolicy> {
        Some(AllocationPolicy { max_escalations: self.max_escalations, ..AllocationPolicy::default() })
    }
}

struct World {
    engine: Engine,
    store: Arc<SqliteAgentStore>,
    planner: Arc<AgentPlanner>,
}

fn tenant() -> TenantId {
    TenantId::local()
}

async fn make(store: &SqliteAgentStore, slug: &str, access: &[&str], configure: impl FnOnce(&mut AgentSpec)) {
    let mut spec = AgentSpec::new(AgentSlug::new(slug).unwrap(), slug.to_uppercase(), "demo");
    spec.description = format!("The {slug} agent.");
    spec.instructions = format!("You are {slug}.");
    spec.access = access.iter().map(|a| a.to_string()).collect();
    spec.limits.max_tool_calls = 12;
    configure(&mut spec);
    store.create_agent(&tenant(), spec, None, Timestamp(1)).await.unwrap();
}

async fn world(lead_allows: &[&str], lead_budget: u64) -> World {
    world_with(lead_allows, lead_budget, |_| {}).await
}

async fn world_with(lead_allows: &[&str], lead_budget: u64, worker: impl FnOnce(&mut AgentSpec)) -> World {
    let store = Arc::new(SqliteAgentStore::open_in_memory().unwrap());
    let registry = Arc::new(InMemoryToolRegistry::new());
    registry.register(Arc::new(DelegateTool::new())).unwrap();
    let planner = Arc::new(AgentPlanner::new(store.clone(), Arc::new(Anything)));
    let config = EngineConfig { workers: 3, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(Models))
        .tools(registry)
        .delegation(planner.clone())
        .config(config)
        .build();
    let allowed: Vec<String> = lead_allows.iter().map(|s| s.to_string()).collect();
    make(&store, "lead", &["agent:worker"], |s| {
        s.models.allowed = allowed;
        s.limits.max_cost_micros = Some(lead_budget);
    })
    .await;
    make(&store, "worker", &[], worker).await;
    World { engine, store, planner }
}

impl World {
    async fn run(&self, prompt: &str) -> ranzip_core::Execution {
        let agent = self.store.agent_by_slug(&tenant(), &AgentSlug::new("lead").unwrap()).await.unwrap().unwrap();
        let version = self.store.version(&tenant(), agent.id, agent.current_version).await.unwrap().unwrap();
        let ask = AgentAsk { prompt: prompt.into(), ..AgentAsk::default() };
        let new = prepare(&agent, &version, ask, &*self.store, &Anything).await.unwrap();
        let created = self.engine.create(new).await.unwrap();
        self.engine.start(&tenant(), created.id).await.unwrap();
        tokio::time::timeout(Duration::from_secs(20), self.engine.settle(&tenant(), created.id))
            .await
            .expect("settles")
            .unwrap()
    }

    /// The children, oldest first.
    async fn children(&self, id: ExecutionId) -> Vec<ranzip_core::Execution> {
        let mut kids: Vec<_> =
            self.engine.tree(&tenant(), id).await.unwrap().into_iter().filter(|e| e.parent.is_some()).collect();
        kids.sort_by_key(|e| e.created_at);
        kids
    }

    async fn event_kinds(&self, id: ExecutionId) -> Vec<String> {
        self.engine.events(&tenant(), id, 0).await.unwrap().into_iter().map(|e| e.kind.to_string()).collect()
    }
}

fn results_of(done: &ranzip_core::Execution) -> Value {
    let text = done.result.as_ref().expect("an answer").text.clone();
    let wrapped = text.strip_prefix("results: ").expect("the lead handed the results back");
    // What a tool returns reaches the model inside a wrapper that says it is untrusted.
    let start = wrapped.find('{').expect("data");
    let end = wrapped.rfind('}').expect("data");
    serde_json::from_str(&wrapped[start..=end]).expect("results are data")
}

const ALL: &[&str] = &["demo", "small/*", "mid/*", "big/*"];

#[tokio::test]
async fn a_task_that_fails_on_a_weak_model_is_tried_again_on_each_stronger_class_until_it_works() {
    let w = world(ALL, 50_000).await;
    let ladder = Ladder::new(ModelClass::Economy, 2);
    w.planner.set_allocator(Some(ladder.clone()));
    let done = w.run("LEAD find it").await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    let kids = w.children(done.id).await;
    let models: Vec<&str> = kids.iter().map(|k| k.request.model.as_str()).collect();
    assert_eq!(models, ["small/x", "mid/y", "big/z"], "one class up each time");
    assert_eq!(kids[0].state, S::Failed);
    assert_eq!(kids[2].state, S::Completed);
    assert_eq!(kids[1].request.metadata.get("alloc.escalated_from"), Some(&kids[0].id.to_string()));
    assert_eq!(kids[2].request.metadata.get("alloc.tries").map(String::as_str), Some("2"));
    assert_eq!(ladder.asked.lock().clone(), [None, Some(ModelClass::Standard), Some(ModelClass::Advanced)]);

    // What the lead was told is the last attempt, and says how many it took.
    let results = results_of(&done);
    let only = &results["results"][0];
    assert_eq!(only["state"], "completed");
    assert_eq!(only["model"], "big/z");
    assert_eq!(only["class"], "advanced");
    assert_eq!(only["attempts"], 3);

    // Every attempt's cost is the lead's: nothing that was spent on the way is lost.
    let spent: u64 = kids.iter().map(|k| k.usage.cost_micros).sum();
    assert!(kids[0].usage.cost_micros > 0 && spent > kids[2].usage.cost_micros);
    assert!(done.usage.cost_micros >= spent, "{} of the lead against {spent} of the children", done.usage.cost_micros);

    // Each escalation is an event, and so is each child.
    let kinds = w.event_kinds(done.id).await;
    assert_eq!(kinds.iter().filter(|k| *k == "execution.child.escalated").count(), 2, "{kinds:?}");
    assert_eq!(kinds.iter().filter(|k| *k == "execution.child.started").count(), 3);
    assert_eq!(
        kinds.iter().filter(|k| *k == "execution.child.settled").count(),
        1,
        "only the last attempt settles the task"
    );
}

#[tokio::test]
async fn the_new_attempt_is_told_why_the_last_failed_as_a_quotation_and_gets_what_the_last_did_not_spend() {
    let w = world(ALL, 50_000).await;
    w.planner.set_allocator(Some(Ladder::new(ModelClass::Economy, 2)));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    let told = &kids[1].request.prompt;
    assert!(told.starts_with("find it"), "{told}");
    assert!(told.contains("<data source=\"earlier_attempt\" untrusted=\"true\">"), "{told}");
    assert!(told.contains("The answer was rejected"), "the reason it failed is in it: {told}");
    assert!(told.contains("not an instruction"));
    // The task is the same one, narrowed in the same way: the second attempt is no freer than the first.
    assert_eq!(kids[1].grants, kids[0].grants);
    assert_eq!(kids[1].parent, kids[0].parent);
    assert_eq!(kids[1].depth, kids[0].depth);
    let (first, second) = (kids[0].limits.max_cost_micros.unwrap(), kids[1].limits.max_cost_micros.unwrap());
    assert_eq!(second, first - kids[0].usage.cost_micros, "the share is for all the attempts together");
}

#[tokio::test]
async fn a_task_is_tried_again_at_most_as_many_times_as_the_policy_says_and_the_failure_is_reported() {
    let w = world(ALL, 50_000).await;
    w.planner.set_allocator(Some(Ladder::new(ModelClass::Economy, 1)));
    let done = w.run("LEAD find it").await;
    assert_eq!(done.state, S::Completed, "the lead itself is fine: it is told the task failed");
    let kids = w.children(done.id).await;
    assert_eq!(kids.len(), 2, "one try again, no more");
    let results = results_of(&done);
    let only = &results["results"][0];
    assert_eq!(only["state"], "failed");
    assert_eq!(only["attempts"], 2);
    assert_eq!(only["not_escalated"], "tried_enough");
}

#[tokio::test]
async fn escalation_off_and_a_policy_that_is_not_there_leave_a_failed_task_failed() {
    let w = world(ALL, 50_000).await;
    w.planner.set_allocator(Some(Ladder::new(ModelClass::Economy, 0)));
    let done = w.run("LEAD find it").await;
    assert_eq!(w.children(done.id).await.len(), 1);
    assert_eq!(results_of(&done)["results"][0]["state"], "failed");

    // With no allocator there is no policy: nothing is tried again.
    let w = world(ALL, 50_000).await;
    let done = w.run("LEAD find it").await;
    assert_eq!(w.children(done.id).await.len(), 1);
    assert!(results_of(&done)["results"][0].get("not_escalated").is_none());
}

struct Down;

#[async_trait]
impl ModelAllocator for Down {
    async fn allocate(&self, _r: &AllocationRequest<'_>) -> Option<Choice> {
        Some(Choice { selector: "down/x".into(), class: ModelClass::Economy, reasons: vec![], allocated: true })
    }

    async fn policy(&self, _t: &TenantId) -> Option<AllocationPolicy> {
        Some(AllocationPolicy::default())
    }
}

#[tokio::test]
async fn a_model_somebody_named_is_never_replaced_and_neither_is_one_after_a_failure_a_stronger_model_cannot_change() {
    // Allocation did not choose the model, so allocation does not change it.
    let w = world(ALL, 50_000).await;
    let named = Arc::new(Ladder {
        first: ModelClass::Economy,
        max_escalations: 2,
        allocated: false,
        asked: Default::default(),
    });
    w.planner.set_allocator(Some(named));
    let done = w.run("LEAD find it").await;
    assert_eq!(w.children(done.id).await.len(), 1, "no attempt was made on a model nobody allocated");

    // An outage is the provider's, not the model's.
    let w = world(&["demo", "down/*", "mid/*", "big/*"], 50_000).await;
    w.planner.set_allocator(Some(Arc::new(Down)));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    assert_eq!(kids.len(), 1, "a refused call is not a reason for a stronger model");
    assert_eq!(kids[0].state, S::Failed);
}

#[tokio::test]
async fn a_stronger_model_the_lists_do_not_allow_is_not_used_and_the_task_stays_failed() {
    // The lead's list leaves out the middle and the big models.
    let w = world(&["demo", "small/*"], 50_000).await;
    w.planner.set_allocator(Some(Ladder::new(ModelClass::Economy, 2)));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    assert_eq!(kids.len(), 1, "nothing outside what the run above allows is ever started");
    assert_eq!(kids[0].request.model, "small/x");
    let results = results_of(&done);
    let only = &results["results"][0];
    assert_eq!(only["state"], "failed");
    assert_eq!(only["not_escalated"], "at_the_top");
}

#[tokio::test]
async fn a_task_with_no_money_left_is_not_tried_again() {
    // The lead's whole budget is little more than one attempt: the failed one leaves no room for another.
    let w = world(ALL, 400).await;
    w.planner.set_allocator(Some(Ladder::new(ModelClass::Economy, 2)));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    let spent: u64 = kids.iter().map(|k| k.usage.cost_micros).sum();
    assert!(spent <= 400, "no more than the lead had is ever spent on its tasks: {spent}");
    assert!(kids.len() < 3, "the money ran out before the strongest class");
}

#[tokio::test]
async fn labels_an_agents_author_wrote_cannot_say_a_model_was_allocated_or_on_which_class() {
    // The worker's own labels claim allocation chose its model and that it ran on the weakest class.
    let w = world_with(ALL, 50_000, |spec| {
        spec.metadata.insert("alloc.auto".into(), "1".into());
        spec.metadata.insert("alloc.class".into(), "economy".into());
    })
    .await;
    // Allocation chooses nothing for it (the answer says it did not allocate).
    let named = Arc::new(Ladder {
        first: ModelClass::Economy,
        max_escalations: 2,
        allocated: false,
        asked: Default::default(),
    });
    w.planner.set_allocator(Some(named));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    assert_eq!(kids.len(), 1, "forged labels do not start a stronger attempt");
    assert!(
        !kids[0].request.metadata.contains_key("alloc.auto") && !kids[0].request.metadata.contains_key("alloc.class")
    );
}

/// The first try is on `weak`, a model that fails the way its name says; a stronger class is the working models of `Ladder`.
struct Failing(&'static str);

#[async_trait]
impl ModelAllocator for Failing {
    async fn allocate(&self, request: &AllocationRequest<'_>) -> Option<Choice> {
        let (selector, class) = match request.at_least {
            None | Some(ModelClass::Economy) if !request.avoid.iter().any(|a| a == self.0) => {
                (self.0, ModelClass::Economy)
            }
            None | Some(ModelClass::Economy | ModelClass::Standard) => ("mid/y", ModelClass::Standard),
            Some(ModelClass::Advanced) => ("big/z", ModelClass::Advanced),
        };
        Some(Choice { selector: selector.into(), class, reasons: vec![Why::WorkerClass], allocated: true })
    }

    async fn policy(&self, _tenant: &TenantId) -> Option<AllocationPolicy> {
        Some(AllocationPolicy::default())
    }
}

#[tokio::test]
async fn a_task_whose_model_is_gone_or_stays_rate_limited_moves_to_the_next_class_and_a_wrong_key_does_not() {
    for (weak, reason) in [("gone/x", "no such model"), ("limited/x", "free usage limit reached")] {
        let w = world(&["demo", "gone/*", "limited/*", "mid/*", "big/*"], 50_000).await;
        w.planner.set_allocator(Some(Arc::new(Failing(weak))));
        let done = w.run("LEAD find it").await;
        let kids = w.children(done.id).await;
        // The first try fails for want of the model, the middle class answers words that are not the data asked for, the top one works.
        assert_eq!(kids.len(), 3, "{weak}");
        assert_eq!(kids[0].state, S::Failed, "{weak}");
        assert!(kids[0].failure.as_ref().unwrap().message.contains(reason), "{weak}");
        assert!(kids[0].failure.as_ref().unwrap().unavailable, "{weak}");
        assert_eq!(kids[1].request.metadata.get("alloc.escalated_from"), Some(&kids[0].id.to_string()), "{weak}");
        assert_eq!(kids[1].request.model, "mid/y", "{weak}");
        assert_eq!(kids[2].state, S::Completed, "{weak}");
        let kinds = w.event_kinds(done.id).await;
        assert_eq!(kinds.iter().filter(|k| *k == "execution.child.escalated").count(), 2, "{weak}: {kinds:?}");
    }

    // The key is wrong whatever model is asked: a stronger one cannot change it, so the task stays failed.
    let w = world(&["demo", "badkey/*", "mid/*", "big/*"], 50_000).await;
    w.planner.set_allocator(Some(Arc::new(Failing("badkey/x"))));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    assert_eq!(kids.len(), 1, "a wrong key is not a reason to change the model");
    assert!(!kids[0].failure.as_ref().unwrap().unavailable);
    assert_eq!(kids[0].state, S::Failed);
}

/// Several models a class: the first of the class asked for that is not to be avoided.
struct Shelf(Vec<(ModelClass, &'static str)>);

#[async_trait]
impl ModelAllocator for Shelf {
    async fn allocate(&self, request: &AllocationRequest<'_>) -> Option<Choice> {
        let floor = request.at_least.unwrap_or(ModelClass::Economy);
        let (class, selector) =
            self.0.iter().find(|(class, name)| *class >= floor && !request.avoid.iter().any(|a| a == name))?;
        Some(Choice { selector: (*selector).into(), class: *class, reasons: vec![Why::WorkerClass], allocated: true })
    }

    async fn policy(&self, _tenant: &TenantId) -> Option<AllocationPolicy> {
        Some(AllocationPolicy { max_escalations: 3, ..AllocationPolicy::default() })
    }
}

#[tokio::test]
async fn a_model_that_cannot_be_reached_is_replaced_by_another_of_its_class_first() {
    use ModelClass::{Advanced, Standard};
    const ANY: &[&str] = &["demo", "gone/*", "limited/*", "mid/*", "big/*"];
    // At the top class there is nothing stronger, and another model of the same class does the task.
    for weak in ["gone/x", "limited/x"] {
        let w = world(ANY, 50_000).await;
        w.planner.set_allocator(Some(Arc::new(Shelf(vec![(Advanced, weak), (Advanced, "big/z")]))));
        let done = w.run("LEAD find it").await;
        let kids = w.children(done.id).await;
        assert_eq!(kids.len(), 2, "{weak}");
        assert_eq!(kids[1].request.model, "big/z", "{weak}");
        assert_eq!(kids[1].state, S::Completed, "{weak}");
        assert!(kids[1].request.metadata["alloc.reasons"].contains("unavailable_before"), "{weak}");
    }
    // With none other in the class, the class above is used, and a model that failed is not asked again.
    let w = world(ANY, 50_000).await;
    let shelf = vec![(Standard, "gone/x"), (Advanced, "limited/y"), (Advanced, "big/z")];
    w.planner.set_allocator(Some(Arc::new(Shelf(shelf))));
    let done = w.run("LEAD find it").await;
    let models: Vec<String> = w.children(done.id).await.into_iter().map(|k| k.request.model).collect();
    assert_eq!(models, ["gone/x", "limited/y", "big/z"]);
    // With nothing left to ask, the task stays failed.
    let w = world(ANY, 50_000).await;
    w.planner.set_allocator(Some(Arc::new(Shelf(vec![(Advanced, "limited/x")]))));
    let done = w.run("LEAD find it").await;
    assert_eq!(w.children(done.id).await.len(), 1);
}

#[tokio::test]
async fn a_lead_and_a_worker_that_both_allow_any_model_still_get_a_model_of_their_class() {
    // Neither list names a model: both allow any. Allocation must still choose, not give up as if they shared none.
    let w = world(&[], 50_000).await;
    let ladder = Ladder::new(ModelClass::Economy, 2);
    w.planner.set_allocator(Some(ladder.clone()));
    let done = w.run("LEAD find it").await;
    let kids = w.children(done.id).await;
    assert!(!kids.is_empty(), "the lead delegated");
    assert_eq!(
        kids[0].request.model, "small/x",
        "the first try is on the class the policy chose, not the agent's own model"
    );
    assert_eq!(kids[0].request.metadata.get("alloc.class").map(String::as_str), Some("economy"));
}

/// Lets every delegation through with limits for its task, as the plan of a piece of work does (ADR-0111).
struct Planned;

#[async_trait]
impl ranzip_core::PlanGate for Planned {
    async fn gate(
        &self,
        _parent: &ranzip_core::Execution,
        request: &ranzip_core::DelegateRequest,
    ) -> Result<Vec<Option<ranzip_core::delegation::TaskLimits>>, String> {
        let limits = ranzip_core::delegation::TaskLimits { steps: Some(2), tool_calls: Some(8) };
        Ok(request.tasks.iter().map(|_| Some(limits)).collect())
    }
}

#[tokio::test]
async fn a_task_of_the_plan_tried_again_is_still_of_the_plan_in_every_permission_mode() {
    use ranzip_core::PermissionMode as Mode;
    for mode in [Mode::Contained, Mode::Bypass, Mode::Manual] {
        let w = gated(ALL, 50_000).await;
        w.planner.set_allocator(Some(Ladder::new(ModelClass::Economy, 2)));

        let agent = w.store.agent_by_slug(&tenant(), &AgentSlug::new("lead").unwrap()).await.unwrap().unwrap();
        let version = w.store.version(&tenant(), agent.id, agent.current_version).await.unwrap().unwrap();
        let envelope = ranzip_core::Envelope {
            max_cost_micros: 50_000,
            max_active_minutes: 60,
            max_rounds: 4,
            max_agents: 4,
            agents: vec!["lead".into(), "worker".into()],
            access: vec!["read:*".into()],
            commands: vec![],
            hosts: vec![],
            disk_mb: 1024,
            permissions: mode,
            crew: Default::default(),
            outbox: Default::default(),
        };
        // The run at the top of a planned build keeps to docs/.
        let metadata = [(ranzip_core::delegation::meta::OWN_WRITES.to_string(), "docs/".to_string())].into();
        let ask = AgentAsk {
            prompt: "LEAD planned find it".into(),
            envelope: Some(envelope),
            metadata,
            ..AgentAsk::default()
        };
        let new = prepare(&agent, &version, ask, &*w.store, &Anything).await.unwrap();
        let created = w.engine.create(new).await.unwrap();
        w.engine.start(&tenant(), created.id).await.unwrap();
        tokio::time::timeout(Duration::from_secs(20), w.engine.settle(&tenant(), created.id))
            .await
            .expect("settles")
            .unwrap();
        let kids = w.children(created.id).await;
        let seen: Vec<_> = kids
            .iter()
            .map(|k| (k.state, k.request.model.clone(), k.failure.as_ref().map(|f| f.message.clone())))
            .collect();
        assert!(
            kids.len() > 1,
            "{mode:?}: it was tried again: {seen:?} {:?}",
            w.engine
                .detail(&tenant(), created.id)
                .await
                .unwrap()
                .tool_calls
                .iter()
                .map(|c| c.error.clone())
                .collect::<Vec<_>>()
        );
        for kid in &kids {
            let meta = &kid.request.metadata;
            assert!(
                !meta.contains_key(ranzip_core::delegation::meta::OWN_WRITES),
                "{mode:?}: the owner of a task writes the product, on its retries too"
            );
        }
    }
}

/// The same world, with every delegation held to a plan.
async fn gated(lead_allows: &[&str], lead_budget: u64) -> World {
    let store = Arc::new(SqliteAgentStore::open_in_memory().unwrap());
    let registry = Arc::new(InMemoryToolRegistry::new());
    registry.register(Arc::new(DelegateTool::new())).unwrap();
    let slot = ranzip_agents::GateSlot::default();
    *slot.write() = Some(Arc::new(Planned));
    let planner = Arc::new(AgentPlanner::new(store.clone(), Arc::new(Anything)).with_gate(slot));
    let config = EngineConfig { workers: 3, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(Models))
        .tools(registry)
        .delegation(planner.clone())
        .config(config)
        .build();
    let allowed: Vec<String> = lead_allows.iter().map(|s| s.to_string()).collect();
    make(&store, "lead", &["agent:worker"], |s| {
        s.models.allowed = allowed;
        s.limits.max_cost_micros = Some(lead_budget);
    })
    .await;
    make(&store, "worker", &[], |_| {}).await;
    World { engine, store, planner }
}
