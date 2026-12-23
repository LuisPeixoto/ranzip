//! The allocator of the workforce (ADR-0098) on a real database: the organisation's policy and the worker behind an agent decide the
//! class, the models come from a catalogue, the week's money for the advanced models comes from the ledger, and the same task always
//! gets the same answer.

use std::sync::Arc;

use ranzip_core::delegation::meta;
use ranzip_core::{
    ActivityKind, ActivityProfile, Agent, AgentBinding, AgentId, AgentSlug, AgentSpec, AgentVersion, AllocationPolicy,
    AllocationRequest, Commit, Degree, EventKind, Execution, ExecutionId, ExecutionRepository, LedgerStore,
    ManualClock, ModelAllocator, ModelCatalog, ModelClass, ModelOption, NewEvent, NewExecution, OrgSettings, OrgStore,
    Rank, TaskRequest, TenantId, Timestamp, Usage, Worker, model_allowed,
};
use ranzip_store::{SqliteLedger, SqliteOrgStore, SqliteRepository};
use ranzip_workforce::WorkforceAllocator;
use serde_json::json;

const NOW: i64 = 1_795_003_200_000;

struct Catalogue(Vec<ModelOption>);

impl ModelCatalog for Catalogue {
    fn usable_models(&self, allowed: &[String]) -> Vec<ModelOption> {
        self.0
            .iter()
            .filter(|m| {
                let (provider, name) = m.selector.split_once('/').unwrap();
                allowed.is_empty() || model_allowed(allowed, Some(provider), name)
            })
            .cloned()
            .collect()
    }
}

fn option(selector: &str, class: ModelClass, cost: u64) -> ModelOption {
    ModelOption { selector: selector.into(), class, call_cost_micros: Some(cost) }
}

fn catalogue() -> Arc<Catalogue> {
    Arc::new(Catalogue(vec![
        option("a/tiny", ModelClass::Economy, 1_000),
        option("a/mid", ModelClass::Standard, 20_000),
        option("a/big", ModelClass::Advanced, 200_000),
    ]))
}

fn tenant() -> TenantId {
    TenantId::local()
}

fn slug(name: &str) -> AgentSlug {
    AgentSlug::new(name).unwrap()
}

struct Rig {
    _dir: tempfile::TempDir,
    org: Arc<SqliteOrgStore>,
    repo: SqliteRepository,
    allocator: WorkforceAllocator,
}

fn rig() -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ranzip.sqlite");
    let org = Arc::new(SqliteOrgStore::open(&path).unwrap());
    let ledger: Arc<dyn LedgerStore> = Arc::new(SqliteLedger::open(&path).unwrap());
    let clock = Arc::new(ManualClock::new(Timestamp(NOW)));
    let allocator = WorkforceAllocator::new(org.clone(), ledger, catalogue(), clock);
    Rig { repo: SqliteRepository::open(&path).unwrap(), _dir: dir, org, allocator }
}

impl Rig {
    async fn hire(&self, agent: &str, edit: impl FnOnce(&mut Worker)) {
        let mut worker = Worker::new(tenant(), slug(agent), "Role", "engineering", Timestamp(NOW));
        edit(&mut worker);
        assert!(self.org.put_worker(&tenant(), &worker, None, &[]).await.unwrap());
    }

    async fn policy(&self, change: impl FnOnce(&mut AllocationPolicy)) {
        let mut settings: OrgSettings = self.org.settings(&tenant()).await.unwrap();
        change(&mut settings.allocation);
        self.org.put_settings(&tenant(), &settings, &[]).await.unwrap();
    }

    async fn ask_among(
        &self,
        agent: &str,
        allowed: &[&str],
        profile: ActivityProfile,
        key: &str,
    ) -> Option<ranzip_core::Choice> {
        let (tenant, agent) = (tenant(), slug(agent));
        let allowed: Vec<String> = allowed.iter().map(|a| a.to_string()).collect();
        self.allocator
            .allocate(&AllocationRequest {
                tenant: &tenant,
                agent: &agent,
                agent_default: "a/default",
                allowed: &allowed,
                profile,
                at_least: None,
                share_micros: Some(5_000_000),
                key,
                activity: None,
                rank: None,
                structure_class: None,
                avoid: &[],
            })
            .await
    }

    async fn ask(&self, agent: &str, profile: ActivityProfile, key: &str) -> Option<ranzip_core::Choice> {
        self.ask_among(agent, &["*"], profile, key).await
    }

    /// Record `cost` micros spent on an advanced model this week.
    async fn spend_on_advanced(&self, cost: u64) {
        let mut request = TaskRequest { prompt: "x".into(), model: "a/big".into(), ..TaskRequest::default() };
        request.metadata.insert(meta::CLASS.into(), "advanced".into());
        let spec = AgentSpec::new(slug("boss"), "Boss", "demo");
        let agent = Agent {
            id: AgentId::new(),
            tenant: tenant(),
            slug: slug("boss"),
            current_version: 1,
            archived: false,
            created_at: Timestamp(1),
            updated_at: Timestamp(1),
        };
        let version =
            AgentVersion { agent: agent.id, version: 1, hash: spec.hash(), spec, note: None, created_at: Timestamp(1) };
        let new = NewExecution { request, agent: Some(AgentBinding::of(&agent, &version)), ..NewExecution::default() };
        let run = Execution::new(ExecutionId::new(), new, Timestamp(NOW - 1_000));
        let created = match self.repo.create(run, vec![]).await.unwrap() {
            ranzip_core::CreateOutcome::Created(c) => c.execution,
            ranzip_core::CreateOutcome::Existing(e) => e,
        };
        let usage = Usage { input_tokens: 10, output_tokens: 1, cost_micros: cost, model_calls: 1, ..Usage::default() };
        let mut commit = Commit::new(created.clone(), created.version);
        commit.events = vec![NewEvent::new(
            EventKind::ModelResponded,
            Timestamp(NOW - 500),
            json!({"model": "a/big", "provider": "a", "usage": usage}),
        )];
        self.repo.commit(commit).await.unwrap();
    }
}

fn plan_hard() -> ActivityProfile {
    ActivityProfile { kind: ActivityKind::Plan, complexity: Degree::High, risk: Degree::Medium }
}

fn routine() -> ActivityProfile {
    ActivityProfile { kind: ActivityKind::Operate, complexity: Degree::Low, risk: Degree::Low }
}

#[tokio::test]
async fn the_class_follows_the_workers_rank_and_the_hardness_of_the_task() {
    let r = rig();
    r.hire("lead", |w| w.rank = Some(Rank::Strategic)).await;
    r.hire("clerk", |w| w.rank = Some(Rank::Operational)).await;
    let hard = r.ask("lead", plan_hard(), "k1").await.expect("an allocation");
    assert_eq!((hard.selector.as_str(), hard.class), ("a/big", ModelClass::Advanced));
    let easy = r.ask("clerk", routine(), "k2").await.expect("an allocation");
    assert_eq!((easy.selector.as_str(), easy.class), ("a/tiny", ModelClass::Economy));
    // An agent that is no worker is taken as a specialist: a standard model for ordinary work.
    let plain = r.ask("stranger", ActivityProfile::default(), "k3").await.expect("an allocation");
    assert_eq!(plain.class, ModelClass::Standard);
}

#[tokio::test]
async fn a_workers_own_model_and_class_come_before_the_rank_and_a_policy_that_is_off_allocates_nothing() {
    let r = rig();
    r.hire("lead", |w| {
        w.rank = Some(Rank::Strategic);
        w.model = Some("a/mid".into());
    })
    .await;
    let c = r.ask("lead", plan_hard(), "k").await.unwrap();
    assert_eq!(c.selector, "a/mid", "what the worker prefers");
    r.hire("scribe", |w| w.class = Some(ModelClass::Economy)).await;
    assert_eq!(r.ask("scribe", ActivityProfile::default(), "k").await.unwrap().selector, "a/tiny");
    r.policy(|p| p.enabled = false).await;
    assert!(r.ask("lead", plan_hard(), "k").await.is_none(), "off means the agent's own model");
}

#[tokio::test]
async fn the_week_of_advanced_spend_is_read_from_the_ledger() {
    let r = rig();
    r.hire("lead", |w| w.rank = Some(Rank::Strategic)).await;
    r.policy(|p| p.advanced_weekly_cap_micros = Some(100_000_000)).await;
    assert_eq!(r.ask("lead", plan_hard(), "k").await.unwrap().selector, "a/big");
    r.spend_on_advanced(100_000_000).await;
    let after = r.ask("lead", plan_hard(), "k").await.unwrap();
    assert_ne!(after.selector, "a/big", "the week's money for advanced models is spent");
    assert!(
        after.reasons.iter().any(|w| w.code() == "advanced_budget"),
        "and the answer says why: {:?}",
        after.reasons
    );
}

#[tokio::test]
async fn the_same_task_gets_the_same_answer_and_no_usable_model_leaves_the_agents_own() {
    let r = rig();
    r.hire("lead", |w| w.rank = Some(Rank::Strategic)).await;
    let first = r.ask("lead", plan_hard(), "delegate:p:c:0").await;
    for _ in 0..5 {
        assert_eq!(r.ask("lead", plan_hard(), "delegate:p:c:0").await, first);
    }
    // Nothing the lists allow is a model that can be used: no allocation, so the planner keeps what the agent has.
    assert!(r.ask_among("lead", &["elsewhere/*"], plan_hard(), "k").await.is_none());
    // And the lists narrow what is chosen from: with only the small model allowed, a hard task still gets nothing bigger.
    let narrow = r.ask_among("lead", &["a/tiny"], plan_hard(), "k").await.unwrap();
    assert_eq!(narrow.selector, "a/tiny");
}
