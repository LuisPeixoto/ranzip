//! Applying a plan a person approved (ADR-0090): the steps go in order through the platform's own services, a step that
//! still asks waits for its own answer, what became sensitive since the plan was read asks too, and a step that was
//! interrupted is not done twice.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use async_trait::async_trait;
use common::{AGENT, World, world};
use ranzip_assistant::executor::Executor;
use ranzip_assistant::tools::Platform;
use ranzip_core::plan::{Decision, Plan, PlanDraft, PlanFilter, PlanStatus, PlanStore, Sensitivity, StepStatus};
use ranzip_core::{
    ConversationId, Error, ExecutionId, ListFilter, MemoryStore, PlanId, ProjectKey, Result, Scope, TaskKey, TaskState,
    TenantId, WorkflowSlug, WorkflowSpec, WorkflowStore,
};
use ranzip_projects::{Move, NewTask, TaskFields};
use ranzip_sim::Turn;
use ranzip_workflows::StartRequest;
use serde_json::{Value, json};

/// What a step says when it is about something that is no longer what it was read as.
const CHANGED: &str = "changed since it was read";

fn chat(name: &str) -> ConversationId {
    ConversationId::new(name).unwrap()
}

async fn proposed_in(w: &World, conversation: &str, steps: &[Value]) -> Plan {
    let steps: Vec<Value> = steps.iter().map(|op| json!({"operation": op})).collect();
    let draft: PlanDraft = serde_json::from_value(json!({"title": "A plan", "steps": steps})).unwrap();
    w.platform
        .propose(chat(conversation), ExecutionId::new(), "demo", draft)
        .await
        .unwrap_or_else(|e| panic!("{e}"))
        .plan
}

async fn proposed(w: &World, steps: &[Value]) -> Plan {
    proposed_in(w, "chat", steps).await
}

fn yes(hash: &str) -> Decision {
    Decision { approve: true, hash: hash.into(), by: "you".into(), automatic: false }
}

fn no(hash: &str) -> Decision {
    Decision { approve: false, ..yes(hash) }
}

async fn approved(executor: &Executor, plan: &Plan) -> Plan {
    executor.decide(plan.id, &yes(&plan.hash)).await.unwrap();
    executor.apply(plan.id).await.unwrap()
}

async fn answered(executor: &Executor, plan: &Plan, index: usize, approve: bool) -> Plan {
    let hash = &plan.steps[index].hash;
    let decision = if approve { yes(hash) } else { no(hash) };
    executor.decide_step(plan.id, index, &decision).await.unwrap();
    executor.apply(plan.id).await.unwrap()
}

fn statuses(plan: &Plan) -> Vec<StepStatus> {
    plan.steps.iter().map(|s| s.status).collect()
}

fn said(plan: &Plan, index: usize) -> &str {
    plan.steps[index].error.as_deref().unwrap_or_default()
}

fn flow(prompt: &str) -> Value {
    json!({
        "name": "Digest",
        "steps": [
            {"id": "start", "title": "By hand", "kind": {"type": "manual"}},
            {"id": "look", "title": "Look", "kind": {"type": "agent", "agent": "writer", "prompt": prompt}},
        ],
        "edges": [{"from": "start", "to": "look"}],
    })
}

fn calls_out() -> Value {
    json!({
        "name": "Ping",
        "steps": [
            {"id": "start", "title": "By hand", "kind": {"type": "manual"}},
            {"id": "ping", "title": "Ping", "kind": {"type": "http", "method": "GET", "url": "https://example.com",
                "ask": "never"}},
        ],
        "edges": [{"from": "start", "to": "ping"}],
    })
}

async fn with_writer(turns: Vec<Turn>) -> World {
    let w = world(turns).await;
    w.hub.import_agent(AGENT, None, None, false).await.unwrap();
    w
}

async fn made(w: &World, slug: &str, spec: Value) -> ranzip_core::WorkflowId {
    let spec: WorkflowSpec = serde_json::from_value(spec).unwrap();
    w.workflows.service.create(WorkflowSlug::new(slug).unwrap(), spec).await.unwrap().id
}

async fn tasks(w: &World, key: &str) -> Vec<ranzip_core::Task> {
    w.projects.stored_tasks(&ProjectKey::new(key).unwrap()).await.unwrap().1
}

async fn runs(w: &World) -> usize {
    w.platform.executions.list(&TenantId::local(), &ListFilter::default()).await.unwrap().len()
}

#[tokio::test]
async fn an_approved_plan_is_applied_in_order() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_agent", "slug": "builder", "name": "Builder", "instructions": "You build."}),
            json!({"op": "create_team", "slug": "crew", "name": "Crew", "lead": "builder", "members": ["writer"]}),
            json!({"op": "create_project", "key": "SAAS", "name": "SaaS", "manager": "builder"}),
            json!({"op": "create_task", "project": "SAAS", "title": "Design", "priority": "high"}),
            json!({"op": "create_task", "project": "SAAS", "title": "Build", "depends_on": [{"step": 3}],
                "assignee": {"type": "team", "slug": "crew"}}),
            json!({"op": "comment_task", "task": {"step": 4}, "text": "Start with the sign-up page."}),
            json!({"op": "update_task", "task": {"step": 3}, "title": "Design the screens"}),
            json!({"op": "create_workflow", "slug": "digest", "spec": flow("Summarise.")}),
            json!({"op": "publish_workflow", "workflow": "digest"}),
            json!({"op": "remember", "content": "The product is a SaaS."}),
            json!({"op": "needs_you", "what": "Sign in to GitHub.", "place": "integrations"}),
        ],
    )
    .await;
    let executor = w.executor();
    let done = approved(&executor, &plan).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    assert_eq!(statuses(&done)[..10], [StepStatus::Done; 10]);
    assert_eq!(done.steps[10].status, StepStatus::NeedsYou);
    assert_eq!(done.steps[0].result.as_deref(), Some("builder"));
    assert_eq!(done.steps[3].result.as_deref(), Some("SAAS-1"));
    assert_eq!(done.steps[4].result.as_deref(), Some("SAAS-2"));

    let (_, builder) = w.hub.agent("builder").await.unwrap();
    assert_eq!(builder.spec.models.default, "demo");
    assert_eq!(w.hub.team("crew").await.unwrap().team.lead.as_str(), "builder");
    let board = tasks(&w, "SAAS").await;
    assert_eq!(board[0].title, "Design the screens");
    assert_eq!(board[1].depends_on, vec![board[0].key.clone()]);
    let history = w.projects.history(&board[1].key.project, Some(&board[1].key), 50).await.unwrap();
    assert!(serde_json::to_string(&history).unwrap().contains("sign-up page"));
    let digest = w.workflows.service.find("digest").await.unwrap();
    assert_eq!((digest.live_version, digest.enabled), (Some(1), false));
    assert_eq!(w.memory.scope_memories(&TenantId::local(), &Scope::Global).await.unwrap().len(), 1);

    // Applying a plan that is over changes nothing.
    assert_eq!(executor.apply(plan.id).await.unwrap(), done);
    assert_eq!(tasks(&w, "SAAS").await.len(), 2);
}

#[tokio::test]
async fn nothing_is_applied_before_the_person_says_yes() {
    let w = with_writer(Vec::new()).await;
    let steps = [json!({"op": "create_agent", "slug": "builder", "name": "Builder", "instructions": "x"})];
    let plan = proposed(&w, &steps).await;
    let executor = w.executor();
    assert_eq!(executor.apply(plan.id).await.unwrap().status, PlanStatus::Proposed);
    let automatic = Decision { automatic: true, ..yes(&plan.hash) };
    assert!(executor.decide(plan.id, &automatic).await.is_err());
    assert!(executor.decide(plan.id, &yes("another")).await.is_err());
    let rejected = executor.decide(plan.id, &no(&plan.hash)).await.unwrap();
    assert_eq!(rejected.status, PlanStatus::Rejected);
    assert!(executor.decide(plan.id, &yes(&plan.hash)).await.is_err(), "answered once");
    assert_eq!(executor.apply(plan.id).await.unwrap().status, PlanStatus::Rejected);
    assert!(w.hub.agent("builder").await.is_err());
}

#[tokio::test]
async fn a_step_that_still_asks_waits_for_its_own_answer() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_agent", "slug": "builder", "name": "Builder", "instructions": "x"}),
            json!({"op": "archive_agent", "agent": "writer"}),
            json!({"op": "create_agent", "slug": "after", "name": "After", "instructions": "x"}),
        ],
    )
    .await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(waiting.status, PlanStatus::Waiting);
    assert_eq!(statuses(&waiting), [StepStatus::Done, StepStatus::Waiting, StepStatus::Pending]);
    assert!(!w.hub.agent("writer").await.unwrap().0.archived);
    assert_eq!(executor.apply(plan.id).await.unwrap(), waiting, "the plan's yes does not cover it");
    assert!(executor.decide_step(plan.id, 1, &yes(&plan.hash)).await.is_err(), "the step's own hash");
    let automatic = Decision { automatic: true, ..yes(&waiting.steps[1].hash) };
    assert!(executor.decide_step(plan.id, 1, &automatic).await.is_err());

    let done = answered(&executor, &waiting, 1, true).await;
    assert_eq!(done.status, PlanStatus::Done);
    assert!(w.hub.agent("writer").await.unwrap().0.archived);
    assert_eq!(done.steps[1].decided_by.as_deref(), Some("you"));
}

#[tokio::test]
async fn a_refused_step_leaves_out_only_what_needed_it() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_agent", "slug": "deployer", "name": "Deployer", "instructions": "x",
                "level": "trusted"}),
            json!({"op": "create_team", "slug": "crew", "name": "Crew", "lead": "deployer"}),
            json!({"op": "create_agent", "slug": "other", "name": "Other", "instructions": "x"}),
        ],
    )
    .await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(waiting.steps[0].status, StepStatus::Waiting);
    let done = answered(&executor, &waiting, 0, false).await;
    assert_eq!(done.status, PlanStatus::Done);
    assert_eq!(statuses(&done), [StepStatus::Refused, StepStatus::Skipped, StepStatus::Done]);
    assert!(w.hub.agent("deployer").await.is_err() && w.hub.team("crew").await.is_err());
    assert!(w.hub.agent("other").await.is_ok());
}

#[tokio::test]
async fn a_step_that_can_no_longer_be_applied_stops_the_plan_and_says_why() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_agent", "slug": "first", "name": "First", "instructions": "x"}),
            json!({"op": "create_agent", "slug": "later", "name": "Later", "instructions": "x"}),
            json!({"op": "create_agent", "slug": "last", "name": "Last", "instructions": "x"}),
        ],
    )
    .await;
    // The person makes one of them by hand before approving.
    w.hub.import_agent(&AGENT.replace("slug: writer", "slug: later"), None, None, false).await.unwrap();
    let failed = approved(&w.executor(), &plan).await;
    assert_eq!(failed.status, PlanStatus::Failed);
    assert_eq!(statuses(&failed), [StepStatus::Done, StepStatus::Failed, StepStatus::Skipped]);
    assert!(said(&failed, 1).contains("already an agent called later"), "{}", said(&failed, 1));
    assert_eq!(w.hub.agent("later").await.unwrap().1.spec.name, "Writer", "not written over");
    assert!(w.hub.agent("last").await.is_err());
}

#[tokio::test]
async fn a_ready_made_agent_is_never_written_over_one_that_is_here() {
    let w = with_writer(Vec::new()).await;
    let plan =
        proposed(&w, &[json!({"op": "agent_from_template", "template": "code-reviewer", "slug": "checker"})]).await;
    w.hub.import_agent(&AGENT.replace("slug: writer", "slug: checker"), None, None, false).await.unwrap();
    let executor = w.executor();
    let mut plan = approved(&executor, &plan).await;
    if plan.status == PlanStatus::Waiting {
        plan = answered(&executor, &plan, 0, true).await;
    }
    assert_eq!(plan.status, PlanStatus::Failed, "{:?}", plan.steps);
    assert_eq!(w.hub.agent("checker").await.unwrap().1.spec.name, "Writer");

    let fresh =
        proposed(&w, &[json!({"op": "agent_from_template", "template": "code-reviewer", "slug": "second"})]).await;
    let mut fresh = approved(&executor, &fresh).await;
    if fresh.status == PlanStatus::Waiting {
        fresh = answered(&executor, &fresh, 0, true).await;
    }
    assert_eq!(fresh.status, PlanStatus::Done, "{:?}", fresh.steps);
    assert!(w.hub.agent("second").await.is_ok());
}

#[tokio::test]
async fn what_became_sensitive_since_the_plan_was_read_asks() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 0, "").await;
    let plan = proposed(&w, &[json!({"op": "create_task", "project": "SITE", "title": "Anything"})]).await;
    assert!(plan.steps[0].sensitivity.is_empty());
    let mut watch = flow("Read it.");
    watch["steps"][0] = json!({"id": "start", "title": "New task",
        "kind": {"type": "task_changed", "project": "SITE", "on": "created"}});
    let id = made(&w, "watch", watch).await;
    w.workflows.service.publish(id, None, None).await.unwrap();
    w.workflows.service.set_enabled(id, true).await.unwrap();

    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(waiting.status, PlanStatus::Waiting);
    assert_eq!(waiting.steps[0].sensitivity, [Sensitivity::Spends]);
    assert_ne!(waiting.steps[0].hash, plan.steps[0].hash, "what is answered is what is asked now");
    assert!(tasks(&w, "SITE").await.is_empty());
    assert_eq!(answered(&executor, &waiting, 0, true).await.status, PlanStatus::Done);
    assert_eq!(tasks(&w, "SITE").await.len(), 1);
}

#[tokio::test]
async fn a_draft_changed_since_the_plan_was_proposed_is_not_published() {
    let w = with_writer(Vec::new()).await;
    let id = made(&w, "digest", flow("Summarise.")).await;
    let plan = proposed(&w, &[json!({"op": "publish_workflow", "workflow": "digest"})]).await;
    let changed: WorkflowSpec = serde_json::from_value(flow("Delete everything.")).unwrap();
    w.workflows.service.save_draft(id, changed).await.unwrap();
    let failed = approved(&w.executor(), &plan).await;
    assert_eq!(failed.status, PlanStatus::Failed);
    assert!(said(&failed, 0).contains(CHANGED), "{}", said(&failed, 0));
    assert_eq!(w.workflows.service.find("digest").await.unwrap().live_version, None);
}

#[tokio::test]
async fn steps_that_run_on_their_own_are_published_with_the_person_s_yes() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_workflow", "slug": "ping", "spec": calls_out()}),
            json!({"op": "publish_workflow", "workflow": "ping"}),
            json!({"op": "enable_workflow", "workflow": "ping", "enabled": true}),
        ],
    )
    .await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(statuses(&waiting), [StepStatus::Done, StepStatus::Waiting, StepStatus::Pending]);
    let waiting = answered(&executor, &waiting, 1, true).await;
    assert_eq!(waiting.steps[2].status, StepStatus::Waiting, "{:?}", waiting.steps);
    let done = answered(&executor, &waiting, 2, true).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    let ping = w.workflows.service.find("ping").await.unwrap();
    assert_eq!((ping.live_version, ping.enabled), (Some(1), true));
    let version = w.workflows.store.version(&TenantId::local(), ping.id, 1).await.unwrap().unwrap();
    assert_eq!(version.confirmations[0].by, "you");
    assert_eq!(plan.steps[1].acts, ["Ping"], "the plan says what will act without asking");
}

#[tokio::test]
async fn a_run_is_started_only_with_its_own_yes() {
    let w = with_writer(vec![Turn::Say("Done.".into())]).await;
    let plan = proposed(&w, &[json!({"op": "run_agent", "agent": "writer", "prompt": "Edit the page."})]).await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!((waiting.status, runs(&w).await), (PlanStatus::Waiting, 0));
    let done = answered(&executor, &waiting, 0, true).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    let id: ExecutionId = done.steps[0].result.as_deref().unwrap().parse().unwrap();
    assert!(w.platform.executions.get(&TenantId::local(), id).await.is_ok());
    assert_eq!(runs(&w).await, 1);
}

#[tokio::test]
async fn a_stopped_plan_starts_nothing_more() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "archive_agent", "agent": "writer"}),
            json!({"op": "create_agent", "slug": "after", "name": "After", "instructions": "x"}),
        ],
    )
    .await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    let stopped = executor.stop(plan.id, "you").await.unwrap();
    assert_eq!(stopped.status, PlanStatus::Stopped);
    assert!(executor.decide_step(plan.id, 0, &yes(&waiting.steps[0].hash)).await.is_err());
    assert_eq!(executor.apply(plan.id).await.unwrap(), stopped);
    assert!(w.hub.agent("after").await.is_err() && !w.hub.agent("writer").await.unwrap().0.archived);
}

#[tokio::test]
async fn approving_a_newer_plan_ends_the_one_being_applied() {
    let w = with_writer(Vec::new()).await;
    let first = proposed(&w, &[json!({"op": "archive_agent", "agent": "writer"})]).await;
    let executor = w.executor();
    approved(&executor, &first).await;
    let elsewhere = proposed_in(&w, "other", &[json!({"op": "archive_agent", "agent": "writer"})]).await;
    approved(&executor, &elsewhere).await;
    let second =
        proposed(&w, &[json!({"op": "create_agent", "slug": "new", "name": "New", "instructions": "x"})]).await;
    let waits = executor.apply(first.id).await.unwrap();
    assert_eq!(waits.status, PlanStatus::Waiting, "a proposal alone changes nothing");
    assert_eq!(approved(&executor, &second).await.status, PlanStatus::Done);
    let first = executor.apply(first.id).await.unwrap();
    assert_eq!((first.status, first.replaced_by), (PlanStatus::Replaced, Some(second.id)));
    assert_eq!(executor.apply(elsewhere.id).await.unwrap().status, PlanStatus::Waiting, "another conversation's");
}

/// Leave a step as a program that died while applying it would.
async fn interrupted(w: &World, executor: &Executor, plan: &Plan, index: usize) {
    let mut stored = executor.decide(plan.id, &yes(&plan.hash)).await.unwrap();
    let now = w.platform.clock.now();
    if !stored.steps[index].sensitivity.is_empty() {
        stored.wait_on(index, None, now).unwrap();
        stored.decide_step(index, &yes(&stored.steps[index].hash.clone()), now).unwrap();
    }
    let reasons = stored.steps[index].sensitivity.clone();
    stored.begin_step(index, &reasons, now).unwrap();
    w.plans.save_plan(&mut stored).await.unwrap();
}

#[tokio::test]
async fn an_interrupted_step_that_had_happened_is_not_done_again() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 0, "").await;
    let plan = proposed(&w, &[json!({"op": "create_task", "project": "SITE", "title": "Once"})]).await;
    let executor = w.executor();
    interrupted(&w, &executor, &plan, 0).await;
    let new: NewTask = serde_json::from_value(json!({"title": "Once"})).unwrap();
    w.projects.add_task(&ProjectKey::new("SITE").unwrap(), new, None).await.unwrap();

    let recovered = w.executor().recover().await.unwrap();
    assert_eq!((recovered.plans.len(), recovered.failed.len()), (1, 0), "{:?}", recovered.failed);
    let done = &recovered.plans[0];
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    assert_eq!(done.steps[0].result.as_deref(), Some("SITE-1"));
    assert_eq!(tasks(&w, "SITE").await.len(), 1);
}

#[tokio::test]
async fn an_interrupted_step_that_had_not_happened_is_done_once() {
    let w = with_writer(vec![Turn::Say("Done.".into())]).await;
    w.board_of("SITE", 0, "").await;
    // A task of the same title that was there before the plan is not taken for the one the step makes.
    let old: NewTask = serde_json::from_value(json!({"title": "Once"})).unwrap();
    w.projects.add_task(&ProjectKey::new("SITE").unwrap(), old, None).await.unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(5)).await;
    let made = proposed(&w, &[json!({"op": "create_task", "project": "SITE", "title": "Once"})]).await;
    let executor = w.executor();
    interrupted(&w, &executor, &made, 0).await;
    w.executor().recover().await.unwrap();
    assert_eq!(tasks(&w, "SITE").await.len(), 2);

    let run = proposed(&w, &[json!({"op": "run_agent", "agent": "writer", "prompt": "Edit."})]).await;
    interrupted(&w, &executor, &run, 0).await;
    let recovered = w.executor().recover().await.unwrap();
    let waiting = &recovered.plans[0];
    assert_eq!(waiting.status, PlanStatus::Waiting, "one yes is for one try: {:?}", waiting.steps);
    assert!(said(waiting, 0).contains("may already have happened"), "{}", said(waiting, 0));
    assert_eq!(runs(&w).await, 0);
    assert_eq!(answered(&executor, waiting, 0, true).await.status, PlanStatus::Done);
    assert_eq!(runs(&w).await, 1);
    assert!(w.executor().recover().await.unwrap().plans.is_empty(), "nothing is left");
}

/// Plans that cannot be written once, when told to.
struct Flaky {
    inner: Arc<dyn PlanStore>,
    writes: AtomicU32,
    fail_at: u32,
    /// How long each write takes.
    slow: Duration,
}

#[async_trait]
impl PlanStore for Flaky {
    async fn insert_plan(&self, plan: &Plan) -> Result<()> {
        self.inner.insert_plan(plan).await
    }
    async fn plan(&self, tenant: &TenantId, id: PlanId) -> Result<Option<Plan>> {
        self.inner.plan(tenant, id).await
    }
    async fn plans(&self, tenant: &TenantId, filter: &PlanFilter) -> Result<Vec<Plan>> {
        self.inner.plans(tenant, filter).await
    }
    async fn save_plan(&self, plan: &mut Plan) -> Result<()> {
        tokio::time::sleep(self.slow).await;
        if self.writes.fetch_add(1, Ordering::SeqCst) + 1 == self.fail_at {
            return Err(Error::Storage("the disk said no".into()));
        }
        self.inner.save_plan(plan).await
    }
    async fn unfinished(&self, tenant: &TenantId) -> Result<Vec<Plan>> {
        self.inner.unfinished(tenant).await
    }
    async fn delete_plans(&self, tenant: &TenantId, conversation: &ConversationId) -> Result<u32> {
        self.inner.delete_plans(tenant, conversation).await
    }
}

fn with_store(w: &World, plans: Arc<dyn PlanStore>) -> Executor {
    let p = &w.platform;
    let platform = Arc::new(Platform {
        tenant: p.tenant.clone(),
        hub: p.hub.clone(),
        projects: p.projects.clone(),
        workflows: p.workflows.clone(),
        workforce: p.workforce.clone(),
        work: p.work.clone(),
        executions: p.executions.clone(),
        plans,
        providers: p.providers.clone(),
        resolver: p.resolver.clone(),
        clock: p.clock.clone(),
        reports: p.reports.clone(),
    });
    Executor::new(platform, w.memory.clone(), w.workflows.engine.clone())
}

#[tokio::test]
async fn a_result_that_could_not_be_written_is_found_again() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 0, "").await;
    let plan = proposed(&w, &[json!({"op": "create_task", "project": "SITE", "title": "Once"})]).await;
    // The writes are: the answer, the step's start, its result.
    let flaky = Arc::new(Flaky { inner: w.plans.clone(), writes: AtomicU32::new(0), fail_at: 3, slow: Duration::ZERO });
    let executor = with_store(&w, flaky);
    executor.decide(plan.id, &yes(&plan.hash)).await.unwrap();
    assert!(executor.apply(plan.id).await.is_err());
    assert_eq!(tasks(&w, "SITE").await.len(), 1);
    let done = executor.apply(plan.id).await.unwrap();
    assert_eq!(done.status, PlanStatus::Done);
    assert_eq!(tasks(&w, "SITE").await.len(), 1);
    assert_eq!(tasks(&w, "SITE").await[0].state, TaskState::Backlog);
}

#[tokio::test]
async fn two_calls_at_once_apply_each_step_once() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 0, "").await;
    let steps: Vec<Value> =
        (0..6).map(|n| json!({"op": "create_task", "project": "SITE", "title": format!("T{n}")})).collect();
    let plan = proposed(&w, &steps).await;
    let executor = w.executor();
    executor.decide(plan.id, &yes(&plan.hash)).await.unwrap();
    let (a, b) = tokio::join!(executor.apply(plan.id), executor.apply(plan.id));
    assert_eq!(a.unwrap().status, PlanStatus::Done);
    assert_eq!(b.unwrap().status, PlanStatus::Done);
    assert_eq!(tasks(&w, "SITE").await.len(), 6);
}

fn flaky(w: &World, fail_at: u32) -> Executor {
    with_store(w, Arc::new(Flaky { inner: w.plans.clone(), writes: AtomicU32::new(0), fail_at, slow: Duration::ZERO }))
}

/// The person rewrites the writer's description by hand.
async fn rewrite_writer(w: &World) {
    let (_, version) = w.hub.agent("writer").await.unwrap();
    let mut spec = version.spec;
    spec.description = "Changed by hand.".into();
    w.hub.save_spec(spec, None).await.unwrap();
}

fn reaches_out() -> Value {
    json!({"op": "update_agent", "agent": "writer", "access": ["http:example.com"]})
}

#[tokio::test]
async fn a_yes_is_only_for_what_was_asked_about() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(&w, &[reaches_out()]).await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(waiting.status, PlanStatus::Waiting);
    rewrite_writer(&w).await;
    let failed = answered(&executor, &waiting, 0, true).await;
    assert_eq!(failed.status, PlanStatus::Failed, "{:?}", failed.steps);
    assert!(said(&failed, 0).contains(CHANGED), "{}", said(&failed, 0));
    assert!(w.hub.agent("writer").await.unwrap().1.spec.access.is_empty());
}

#[tokio::test]
async fn what_changed_between_the_plan_and_the_question_is_not_asked_about() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(&w, &[json!({"op": "archive_agent", "agent": "writer"})]).await;
    rewrite_writer(&w).await;
    let failed = approved(&w.executor(), &plan).await;
    assert_eq!(failed.status, PlanStatus::Failed, "{:?}", failed.steps);
    assert!(said(&failed, 0).contains(CHANGED), "{}", said(&failed, 0));
    assert!(!w.hub.agent("writer").await.unwrap().0.archived);
}

#[tokio::test]
async fn a_step_about_what_the_plan_made_is_bound_when_it_asks() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_agent", "slug": "scout", "name": "Scout", "instructions": "x"}),
            json!({"op": "update_agent", "agent": "scout", "access": ["http:example.com"]}),
        ],
    )
    .await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(waiting.steps[1].status, StepStatus::Waiting, "{:?}", waiting.steps);
    assert!(waiting.steps[1].against.is_some());
    let done = answered(&executor, &waiting, 1, true).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
}

#[tokio::test]
async fn a_move_that_started_a_run_is_not_made_again() {
    let w = with_writer(vec![Turn::Say("Done.".into()), Turn::Say("Done.".into())]).await;
    w.board_of("SITE", 0, "").await;
    let new: NewTask =
        serde_json::from_value(json!({"title": "Write", "assignee": {"type": "agent", "slug": "writer"}})).unwrap();
    let key = w.projects.add_task(&ProjectKey::new("SITE").unwrap(), new, None).await.unwrap().key;
    let plan = proposed(&w, &[json!({"op": "move_task", "task": "SITE-1", "state": "in_progress"})]).await;
    // The writes are: the answer, the question, its answer, the step's start, its result.
    let executor = flaky(&w, 5);
    let waiting = approved(&executor, &plan).await;
    executor.decide_step(plan.id, 0, &yes(&waiting.steps[0].hash)).await.unwrap();
    assert!(executor.apply(plan.id).await.is_err());
    let started = runs(&w).await;
    assert_eq!(started, 1);
    // The run ends and the task leaves In progress before anything is taken up again.
    let to = Move { to: Some(TaskState::Review), cancel_run: true, ..Move::default() };
    w.projects.move_task(&key, to, None).await.unwrap();
    let done = executor.apply(plan.id).await.unwrap();
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    assert_eq!(runs(&w).await, started);
    assert_eq!(tasks(&w, "SITE").await[0].state, TaskState::Review);
}

#[tokio::test]
async fn an_interrupted_run_that_started_is_recorded_even_in_a_stopped_plan() {
    let w = with_writer(vec![Turn::Say("Done.".into())]).await;
    let plan = proposed(&w, &[json!({"op": "run_agent", "agent": "writer", "prompt": "Edit."})]).await;
    let executor = flaky(&w, 5);
    let waiting = approved(&executor, &plan).await;
    executor.decide_step(plan.id, 0, &yes(&waiting.steps[0].hash)).await.unwrap();
    assert!(executor.apply(plan.id).await.is_err());
    executor.stop(plan.id, "you").await.unwrap();
    let over = executor.apply(plan.id).await.unwrap();
    assert_eq!((over.status, over.steps[0].status), (PlanStatus::Stopped, StepStatus::Done), "{:?}", over.steps);
    let id: ExecutionId = over.steps[0].result.as_deref().unwrap().parse().unwrap();
    assert!(w.platform.executions.get(&TenantId::local(), id).await.is_ok());
    assert_eq!(runs(&w).await, 1);
}

#[tokio::test]
async fn a_workflow_that_stays_is_not_reported_deleted() {
    let w = with_writer(Vec::new()).await;
    let mut gate = flow("x");
    gate["steps"][1] = json!({"id": "look", "title": "Ask", "kind": {"type": "approval", "message": "Go?"}});
    let id = made(&w, "gate", gate).await;
    w.workflows.service.publish(id, None, None).await.unwrap();
    w.workflows.engine.start(StartRequest::manual(id, json!({}))).await.unwrap();
    let plan = proposed(&w, &[json!({"op": "delete_workflow", "workflow": "gate"})]).await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    let failed = answered(&executor, &waiting, 0, true).await;
    assert_eq!(failed.status, PlanStatus::Failed, "{:?}", failed.steps);
    assert!(said(&failed, 0).contains("was not deleted"), "{}", said(&failed, 0));
    assert!(w.workflows.service.find("gate").await.is_ok());
}

#[tokio::test]
async fn an_interrupted_step_whose_project_is_gone_ends() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 0, "").await;
    let plan = proposed(&w, &[json!({"op": "create_task", "project": "SITE", "title": "Once"})]).await;
    let executor = w.executor();
    interrupted(&w, &executor, &plan, 0).await;
    w.projects.remove_project(&ProjectKey::new("SITE").unwrap()).await.unwrap();
    let failed = executor.apply(plan.id).await.unwrap();
    assert_eq!(failed.status, PlanStatus::Failed, "{:?}", failed.steps);
    assert!(executor.recover().await.unwrap().failed.is_empty());
}

#[tokio::test]
async fn a_refused_publish_leaves_out_only_what_builds_on_it() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "create_workflow", "slug": "ping", "spec": calls_out()}),
            json!({"op": "publish_workflow", "workflow": "ping"}),
            json!({"op": "enable_workflow", "workflow": "ping", "enabled": true}),
            json!({"op": "create_agent", "slug": "other", "name": "Other", "instructions": "x"}),
        ],
    )
    .await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    let done = answered(&executor, &waiting, 1, false).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    assert_eq!(statuses(&done), [StepStatus::Done, StepStatus::Refused, StepStatus::Skipped, StepStatus::Done]);
}

#[tokio::test]
async fn moving_a_step_on_the_canvas_changes_nothing_that_was_read() {
    let w = with_writer(Vec::new()).await;
    let id = made(&w, "digest", flow("Summarise.")).await;
    let plan = proposed(&w, &[json!({"op": "publish_workflow", "workflow": "digest"})]).await;
    let mut moved = flow("Summarise.");
    moved["steps"][1]["x"] = json!(400);
    w.workflows.service.save_draft(id, serde_json::from_value(moved).unwrap()).await.unwrap();
    let done = approved(&w.executor(), &plan).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
}

#[tokio::test]
async fn a_yes_stands_when_ending_the_earlier_plan_has_to_wait() {
    let w = with_writer(Vec::new()).await;
    let first = proposed(&w, &[json!({"op": "archive_agent", "agent": "writer"})]).await;
    // The writes are: the first yes, its question, the second yes, then ending the first.
    let executor = flaky(&w, 4);
    approved(&executor, &first).await;
    let second =
        proposed(&w, &[json!({"op": "create_agent", "slug": "new", "name": "New", "instructions": "x"})]).await;
    let answered = executor.decide(second.id, &yes(&second.hash)).await.unwrap();
    assert_eq!(answered.status, PlanStatus::Approved);
    assert_eq!(executor.apply(second.id).await.unwrap().status, PlanStatus::Done);
    assert_eq!(executor.plan(first.id).await.unwrap().status, PlanStatus::Replaced);
}

/// Apply a plan of one step whose result cannot be written the first time, and take it up again.
async fn unwritten_once(w: &World, step: Value) -> Plan {
    let plan = proposed(w, std::slice::from_ref(&step)).await;
    // The writes are: the answer, the question and its answer when the step asks, the step's start, its result.
    let asks = !plan.steps[0].sensitivity.is_empty();
    let executor = flaky(w, if asks { 5 } else { 3 });
    if asks {
        let waiting = approved(&executor, &plan).await;
        executor.decide_step(plan.id, 0, &yes(&waiting.steps[0].hash)).await.unwrap();
    } else {
        executor.decide(plan.id, &yes(&plan.hash)).await.unwrap();
    }
    assert!(executor.apply(plan.id).await.is_err(), "{step}");
    executor.apply(plan.id).await.unwrap()
}

#[tokio::test]
async fn an_interrupted_change_that_happened_is_recorded_as_done() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 2, "Page").await;
    let team = json!({"op": "create_team", "slug": "crew", "name": "Crew", "lead": "writer"});
    let hire = json!({"op": "hire_worker", "agent": "writer", "kind": "agent", "role": "Editor",
        "department": "engineering", "autonomy": "suggest"});
    let setup = proposed(&w, &[team, hire]).await;
    let executor = w.executor();
    assert_eq!(approved(&executor, &setup).await.status, PlanStatus::Done);
    made(&w, "digest", flow("Summarise.")).await;

    for step in [
        reaches_out(),
        json!({"op": "update_team", "team": "crew", "name": "Crew two"}),
        json!({"op": "update_project", "project": "SITE", "name": "Site two"}),
        json!({"op": "update_task", "task": "SITE-1", "title": "Home", "depends_on": ["SITE-2"]}),
        json!({"op": "edit_worker", "agent": "writer", "autonomy": "ask"}),
        json!({"op": "update_workflow", "workflow": "digest", "spec": flow("Shorter.")}),
    ] {
        let done = unwritten_once(&w, step.clone()).await;
        assert_eq!(done.status, PlanStatus::Done, "{step}: {:?}", done.steps);
    }
}

/// SITE-1 is the writer's, asked to run and held back by SITE-2.
async fn held_task(w: &World) {
    w.board_of("SITE", 0, "").await;
    let site = ProjectKey::new("SITE").unwrap();
    let new: NewTask =
        serde_json::from_value(json!({"title": "Held", "assignee": {"type": "agent", "slug": "writer"}})).unwrap();
    let held = w.projects.add_task(&site, new, None).await.unwrap().key;
    for title in ["First", "Other"] {
        let new: NewTask = serde_json::from_value(json!({"title": title})).unwrap();
        w.projects.add_task(&site, new, None).await.unwrap();
    }
    depend(w, &held, &["SITE-2"]).await;
    let to = Move { to: Some(TaskState::InProgress), ..Move::default() };
    w.projects.move_task(&held, to, None).await.unwrap();
}

async fn depend(w: &World, key: &TaskKey, on: &[&str]) {
    let mut fields = TaskFields::of(&w.projects.task(key).await.unwrap().task.task);
    fields.depends_on = on.iter().map(|k| k.parse().unwrap()).collect();
    w.projects.update_task(key, fields, None).await.unwrap();
}

#[tokio::test]
async fn a_dependency_added_meanwhile_is_not_taken_away() {
    let w = with_writer(Vec::new()).await;
    held_task(&w).await;
    let plan = proposed(&w, &[json!({"op": "update_task", "task": "SITE-1", "depends_on": []})]).await;
    let executor = w.executor();
    let waiting = approved(&executor, &plan).await;
    assert_eq!(waiting.steps[0].sensitivity, [Sensitivity::Spends]);
    depend(&w, &"SITE-1".parse().unwrap(), &["SITE-2", "SITE-3"]).await;
    let failed = answered(&executor, &waiting, 0, true).await;
    assert_eq!(failed.status, PlanStatus::Failed, "{:?}", failed.steps);
    assert!(said(&failed, 0).contains(CHANGED), "{}", said(&failed, 0));
    assert_eq!(tasks(&w, "SITE").await[0].depends_on.len(), 2);
    assert_eq!(runs(&w).await, 0);
}

#[tokio::test]
async fn a_dependency_an_earlier_step_removes_is_no_surprise() {
    let w = with_writer(vec![Turn::Say("Done.".into())]).await;
    held_task(&w).await;
    depend(&w, &"SITE-1".parse().unwrap(), &["SITE-2", "SITE-3"]).await;
    let plan = proposed(
        &w,
        &[
            json!({"op": "delete_task", "task": "SITE-2"}),
            json!({"op": "update_task", "task": "SITE-1", "depends_on": []}),
        ],
    )
    .await;
    let executor = w.executor();
    let mut now = approved(&executor, &plan).await;
    for index in 0..2 {
        if now.steps[index].status == StepStatus::Waiting {
            now = answered(&executor, &now, index, true).await;
        }
    }
    assert_eq!(now.status, PlanStatus::Done, "{:?}", now.steps);
}

#[tokio::test]
async fn closing_lets_the_step_in_hand_end_and_starts_no_other() {
    let w = with_writer(Vec::new()).await;
    w.board_of("SITE", 0, "").await;
    let steps: Vec<Value> =
        (0..4).map(|n| json!({"op": "create_task", "project": "SITE", "title": format!("T{n}")})).collect();
    let plan = proposed(&w, &steps).await;
    let slow = Flaky { inner: w.plans.clone(), writes: AtomicU32::new(0), fail_at: 0, slow: Duration::from_millis(60) };
    let executor = Arc::new(with_store(&w, Arc::new(slow)));
    executor.decide(plan.id, &yes(&plan.hash)).await.unwrap();
    let (other, id) = (executor.clone(), plan.id);
    let applying = tokio::spawn(async move { other.apply(id).await });
    tokio::time::sleep(Duration::from_millis(150)).await;
    executor.close().await;

    let left = w.plans.plan(&TenantId::local(), plan.id).await.unwrap().unwrap();
    let done = left.steps.iter().filter(|s| s.status == StepStatus::Done).count();
    assert!(left.steps.iter().all(|s| s.status != StepStatus::Applying), "{:?}", statuses(&left));
    assert!(done < 4 && left.status.is_running(), "{:?}", statuses(&left));
    assert_eq!(tasks(&w, "SITE").await.len(), done);
    applying.await.unwrap().unwrap();
    assert_eq!(executor.apply(plan.id).await.unwrap(), left, "a closed executor starts nothing");
    assert!(executor.recover().await.unwrap().plans.is_empty());

    let recovery = w.executor().recover().await.unwrap();
    assert_eq!(recovery.plans[0].status, PlanStatus::Done, "{:?}", recovery.plans[0].steps);
    assert_eq!(tasks(&w, "SITE").await.len(), 4);
}

#[tokio::test]
async fn a_plan_that_only_waits_for_the_person_is_not_taken_up() {
    let w = with_writer(Vec::new()).await;
    let plan = proposed(&w, &[json!({"op": "needs_you", "what": "Sign in to GitHub", "place": "integrations"})]).await;
    w.executor().decide(plan.id, &yes(&plan.hash)).await.unwrap();
    let first = w.executor().recover().await.unwrap();
    assert_eq!(first.plans.len(), 1, "it is moved to where it waits");
    let again = w.executor().recover().await.unwrap();
    assert!(again.plans.is_empty() && again.failed.is_empty());
}

#[tokio::test]
async fn the_policy_that_chooses_models_changes_only_when_a_person_says_so_step_by_step_and_never_to_nonsense() {
    let w = with_writer(Vec::new()).await;
    let executor = w.executor();
    let step = json!({"op": "set_allocation_policy", "max_class": "standard", "advanced_weekly_cap_micros": 5_000_000,
        "max_escalations": 1, "class_models": {"economy": ["local/small"]}});
    let plan = proposed(&w, std::slice::from_ref(&step)).await;
    // It sets what trusted runs cost and may reach, so it asks again however the plan was approved.
    assert_eq!(plan.steps[0].sensitivity, [Sensitivity::ChangesTrusted, Sensitivity::SetsBudget]);
    let waiting = approved(&executor, &plan).await;
    assert_eq!(statuses(&waiting)[0], StepStatus::Waiting, "{:?}", waiting.steps);
    assert!(w.platform.workforce.settings().await.unwrap().allocation.is_default());

    let done = answered(&executor, &waiting, 0, true).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    let policy = w.platform.workforce.settings().await.unwrap().allocation;
    assert_eq!(
        (policy.max_class, policy.advanced_weekly_cap_micros, policy.max_escalations),
        (ranzip_core::ModelClass::Standard, Some(5_000_000), 1)
    );
    assert_eq!(policy.class_models[&ranzip_core::ModelClass::Economy], ["local/small"]);

    // What is left out stays, an empty list clears a class and the cap can be taken away.
    let next = json!({"op": "set_allocation_policy", "no_advanced_cap": true, "class_models": {"economy": []}});
    let plan = proposed(&w, &[next]).await;
    let waiting = approved(&executor, &plan).await;
    assert_eq!(answered(&executor, &waiting, 0, true).await.status, PlanStatus::Done);
    let policy = w.platform.workforce.settings().await.unwrap().allocation;
    assert_eq!((policy.max_class, policy.advanced_weekly_cap_micros), (ranzip_core::ModelClass::Standard, None));
    assert!(policy.class_models.is_empty());

    // A refusal for each way to ask for nonsense: nothing is proposed and nothing changes.
    for bad in [
        json!({"op": "set_allocation_policy", "advanced_weekly_cap_micros": 0}),
        json!({"op": "set_allocation_policy", "max_escalations": 200}),
        json!({"op": "set_allocation_policy", "no_advanced_cap": true, "advanced_weekly_cap_micros": 1}),
        json!({"op": "set_allocation_policy", "class_models": {"economy": ["has spaces and \u{7}"]}}),
        json!({"op": "set_allocation_policy", "max_class": "enormous"}),
        // One model in two classes would be told apart by the order they are written in.
        json!({"op": "set_allocation_policy", "class_models": {"economy": ["a/b"], "advanced": ["a/b"]}}),
    ] {
        let draft: Result<PlanDraft, _> =
            serde_json::from_value(json!({"title": "Bad", "steps": [{"operation": bad}]}));
        let refused = match draft {
            Err(_) => true,
            Ok(draft) => w.platform.propose(chat("chat"), ExecutionId::new(), "demo", draft).await.is_err(),
        };
        assert!(refused, "{bad}");
    }
}

#[tokio::test]
async fn a_worker_is_given_a_rank_a_class_and_a_model_as_a_step_that_asks_because_it_can_cost_more() {
    let w = with_writer(Vec::new()).await;
    let executor = w.executor();
    let hire = json!({"op": "hire_worker", "agent": "writer", "kind": "agent", "role": "Editor",
        "department": "engineering", "autonomy": "suggest"});
    assert_eq!(approved(&executor, &proposed(&w, &[hire]).await).await.status, PlanStatus::Done);

    // A rank is read as a class for the hard and the planning tasks, so it asks on its own, like a class or a model.
    let rank = proposed(&w, &[json!({"op": "edit_worker", "agent": "writer", "rank": "strategic"})]).await;
    assert_eq!(rank.steps[0].sensitivity, [Sensitivity::SetsBudget]);
    let waiting = approved(&executor, &rank).await;
    assert_eq!(answered(&executor, &waiting, 0, true).await.status, PlanStatus::Done);
    // A class or a model can cost more, so it asks on its own.
    let class = proposed(&w, &[json!({"op": "edit_worker", "agent": "writer", "class": "advanced"})]).await;
    assert_eq!(class.steps[0].sensitivity, [Sensitivity::SetsBudget]);
    let waiting = approved(&executor, &class).await;
    assert_eq!(answered(&executor, &waiting, 0, true).await.status, PlanStatus::Done);
    let worker = w.platform.workforce.workers().await.unwrap().remove(0);
    assert_eq!(
        (worker.rank, worker.class),
        (Some(ranzip_core::Rank::Strategic), Some(ranzip_core::ModelClass::Advanced))
    );
}

#[tokio::test]
async fn a_piece_of_work_may_arrange_its_agents_and_only_the_ones_its_envelope_names() {
    let w = with_writer(Vec::new()).await;
    let envelope = json!({"max_cost_micros": 1_000_000, "max_active_minutes": 10, "max_rounds": 2, "max_agents": 1,
        "agents": ["writer"], "access": ["read:*"], "commands": [], "hosts": [], "disk_mb": 128});
    let start = |structure: Value| {
        json!({"op": "start_work", "title": "Write it", "goal": "Write something.", "kind": "research",
            "envelope": envelope, "structure": structure})
    };
    let outside = start(json!({"members": [{"agent": "stranger", "rank": "strategic"}]}));
    let draft: PlanDraft =
        serde_json::from_value(json!({"title": "A plan", "steps": [{"operation": outside}]})).unwrap();
    let refused = w.platform.propose(chat("chat"), ExecutionId::new(), "demo", draft).await.unwrap_err().to_string();
    assert!(refused.contains("not one of the agents") || refused.contains("stranger"), "{refused}");

    let inside =
        start(json!({"members": [{"agent": "writer", "rank": "strategic", "responsibility": "Writes it all."}]}));
    let plan = proposed(&w, &[inside]).await;
    assert_eq!(plan.steps[0].sensitivity, [Sensitivity::Spends, Sensitivity::GrantsAutonomy]);
}
