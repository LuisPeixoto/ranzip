//! The usage ledger (ADR-0099) on a real database: every model response is counted once and only once, in the same transaction as its
//! event; a report groups it as asked and leaves evaluation runs out; quality counts only what says something about a class; and what
//! the ledger holds is numbers and ids, so compacting a run keeps it and deleting the run takes it.

use ranzip_core::delegation::meta;
use ranzip_core::{
    Agent, AgentBinding, AgentId, AgentSlug, AgentSpec, AgentVersion, Clock, Commit, EVAL_LABEL, EventKind, Execution,
    ExecutionId, ExecutionRepository, ExecutionState as S, Failure, FailureKind, LedgerStore, NewEvent, NewExecution,
    RetentionMode, Spend, TaskRequest, TenantId, Timestamp, Usage, UsageBy, UsageQuery,
};
use ranzip_store::{SqliteLedger, SqliteRepository, SqliteRetention};
use serde_json::json;

fn tenant() -> TenantId {
    TenantId::local()
}

fn binding(slug: &str, team: Option<&str>) -> AgentBinding {
    let slug = AgentSlug::new(slug).unwrap();
    let spec = AgentSpec::new(slug.clone(), "Agent", "demo");
    let agent = Agent {
        id: AgentId::new(),
        tenant: tenant(),
        slug,
        current_version: 1,
        archived: false,
        created_at: Timestamp(1),
        updated_at: Timestamp(1),
    };
    let version =
        AgentVersion { agent: agent.id, version: 1, hash: spec.hash(), spec, note: None, created_at: Timestamp(1) };
    let mut binding = AgentBinding::of(&agent, &version);
    binding.team = team.map(str::to_string);
    binding
}

struct Db {
    dir: tempfile::TempDir,
    repo: SqliteRepository,
    ledger: SqliteLedger,
}

fn db() -> Db {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ranzip.sqlite");
    Db { repo: SqliteRepository::open(&path).unwrap(), ledger: SqliteLedger::open(&path).unwrap(), dir }
}

impl Db {
    fn path(&self) -> std::path::PathBuf {
        self.dir.path().join("ranzip.sqlite")
    }

    /// Make a run. `parent` makes it a child in the tree of that run.
    async fn make(
        &self,
        agent: &str,
        parent: Option<(ExecutionId, ExecutionId)>,
        meta: &[(&str, &str)],
        at: i64,
    ) -> Execution {
        let mut request = TaskRequest { prompt: "x".into(), model: "big/smart".into(), ..TaskRequest::default() };
        for (k, v) in meta {
            request.metadata.insert((*k).into(), (*v).into());
        }
        let new = NewExecution {
            request,
            agent: Some(binding(agent, Some("platform"))),
            parent: parent.map(|p| p.0),
            root: parent.map(|p| p.1),
            depth: u32::from(parent.is_some()),
            ..NewExecution::default()
        };
        let execution = Execution::new(ExecutionId::new(), new, Timestamp(at));
        match self.repo.create(execution, vec![]).await.unwrap() {
            ranzip_core::CreateOutcome::Created(c) => c.execution,
            ranzip_core::CreateOutcome::Existing(e) => e,
        }
    }

    /// Record one model response for `run`, costing `cost` micros on `model`.
    async fn respond(&self, run: &Execution, model: &str, cost: u64, at: i64) -> Execution {
        let usage =
            Usage { input_tokens: 100, output_tokens: 10, cost_micros: cost, model_calls: 1, ..Usage::default() };
        let mut next = run.clone();
        next.usage.add(&usage);
        let event = NewEvent::new(
            EventKind::ModelResponded,
            Timestamp(at),
            json!({"model": model, "provider": "big", "usage": usage}),
        );
        let mut commit = Commit::new(next, run.version);
        commit.events = vec![event];
        self.repo.commit(commit).await.unwrap().execution
    }

    /// End `run` in `state`, with `failure` when it failed.
    async fn end(&self, run: &Execution, state: S, failure: Option<FailureKind>, at: i64) -> Execution {
        let mut next = run.clone();
        next.state = state;
        next.updated_at = Timestamp(at);
        next.failure = failure.map(|k| Failure::new(k, "It did not work."));
        self.repo.commit(Commit::new(next, run.version)).await.unwrap().execution
    }
}

fn since(ms: i64) -> Timestamp {
    Timestamp(ms)
}

#[tokio::test]
async fn a_model_response_is_counted_once_in_the_same_commit_as_its_event_and_never_again() {
    let d = db();
    let run = d.make("boss", None, &[], 10).await;
    let run = d.respond(&run, "big/smart", 500, 20).await;
    // Later commits that change the run and add no response do not count the old one again.
    let run = d.end(&run, S::Completed, None, 30).await;
    let _ = d.end(&run, S::Completed, None, 31).await;
    let rows = d.ledger.usage(&tenant(), &UsageQuery::new(UsageBy::Model, since(0))).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!((rows[0].key.as_str(), rows[0].calls, rows[0].cost_micros), ("big/smart", 1, 500));
    assert_eq!((rows[0].input_tokens, rows[0].output_tokens, rows[0].approximate), (100, 10, false));
}

#[tokio::test]
async fn a_report_groups_by_agent_team_model_and_work_dearest_first_and_leaves_evaluations_out() {
    let d = db();
    let a = d.make("boss", None, &[("work", "w1"), (meta::ACTIVITY, "act-1")], 10).await;
    let a = d.respond(&a, "big/smart", 900, 20).await;
    let _ = d.respond(&a, "big/cheap", 100, 21).await;
    let b = d.make("scribe", None, &[("work", "w2")], 11).await;
    let _ = d.respond(&b, "big/cheap", 300, 22).await;
    let eval = d.make("scribe", None, &[(EVAL_LABEL, "run-1")], 12).await;
    let _ = d.respond(&eval, "big/smart", 99_999, 23).await;

    let by = |by| UsageQuery::new(by, since(0));
    let models = d.ledger.usage(&tenant(), &by(UsageBy::Model)).await.unwrap();
    let ordered: Vec<(&str, u64)> = models.iter().map(|r| (r.key.as_str(), r.cost_micros)).collect();
    assert_eq!(ordered, [("big/smart", 900), ("big/cheap", 400)], "dearest first, the evaluation left out");
    let agents = d.ledger.usage(&tenant(), &by(UsageBy::Agent)).await.unwrap();
    assert_eq!(
        agents.iter().map(|r| (r.key.as_str(), r.cost_micros)).collect::<Vec<_>>(),
        [("boss", 1000), ("scribe", 300)]
    );
    let teams = d.ledger.usage(&tenant(), &by(UsageBy::Team)).await.unwrap();
    assert_eq!((teams.len(), teams[0].key.as_str(), teams[0].cost_micros), (1, "platform", 1300));
    let works = d.ledger.usage(&tenant(), &by(UsageBy::Work)).await.unwrap();
    assert_eq!(works.iter().map(|r| (r.key.as_str(), r.cost_micros)).collect::<Vec<_>>(), [("w1", 1000), ("w2", 300)]);
    let activities = d.ledger.usage(&tenant(), &by(UsageBy::Activity)).await.unwrap();
    assert_eq!(activities[0].key, "act-1");

    // A filter and a period narrow it, and evaluations come back only when asked.
    let mut only = by(UsageBy::Model);
    only.work = Some("w2".into());
    assert_eq!(d.ledger.usage(&tenant(), &only).await.unwrap()[0].cost_micros, 300);
    assert!(
        d.ledger
            .usage(&tenant(), &UsageQuery::new(UsageBy::Model, since(22)))
            .await
            .unwrap()
            .iter()
            .all(|r| r.key != "big/smart")
    );
    let mut with_eval = by(UsageBy::Model);
    with_eval.include_eval = true;
    assert_eq!(d.ledger.usage(&tenant(), &with_eval).await.unwrap()[0].cost_micros, 100_899);
}

#[tokio::test]
async fn what_a_tree_spent_is_the_agent_at_its_top_and_a_week_of_advanced_models_adds_up() {
    let d = db();
    let boss = d.make("boss", None, &[], 10).await;
    let boss = d.respond(&boss, "big/smart", 100, 20).await;
    let kid = d.make("kid", Some((boss.id, boss.id)), &[(meta::CLASS, "advanced")], 11).await;
    let _ = d.respond(&kid, "big/smart", 700, 21).await;
    let other = d.make("other", None, &[(meta::CLASS, "economy")], 12).await;
    let _ = d.respond(&other, "big/cheap", 50, 22).await;

    let spent = |scope: Spend| {
        let ledger = d.ledger.clone();
        async move { ledger.spent(&tenant(), &scope, since(0)).await.unwrap() }
    };
    // The worker at the top answers for what it delegated, the child's own agent only for what it was the top of.
    assert_eq!(spent(Spend::Agent("boss".into())).await, 800);
    assert_eq!(spent(Spend::Agent("kid".into())).await, 0);
    assert_eq!(spent(Spend::Advanced).await, 700);
    assert_eq!(d.ledger.spent(&tenant(), &Spend::Advanced, since(22)).await.unwrap(), 0, "outside the period");
}

#[tokio::test]
async fn quality_counts_first_tries_and_leaves_out_outages_cancels_retries_and_evaluations() {
    let d = db();
    let boss = d.make("boss", None, &[], 10).await;
    let profile = |class: &'static str| -> Vec<(&'static str, &'static str)> {
        vec![(meta::CLASS, class), (meta::KIND, "code"), (meta::COMPLEXITY, "medium"), (meta::RISK, "low")]
    };
    let child = |agent: &'static str, class: &'static str| {
        let d = &d;
        let boss = boss.id;
        async move { d.make(agent, Some((boss, boss)), &profile(class), 11).await }
    };
    // Economy: one right first time, one failed in a way a stronger model could change, one an outage and one cancelled.
    let ok = child("a", "economy").await;
    d.end(&ok, S::Completed, None, 20).await;
    let weak = child("b", "economy").await;
    d.end(&weak, S::Failed, Some(FailureKind::Validation), 21).await;
    let outage = child("c", "economy").await;
    d.end(&outage, S::Failed, Some(FailureKind::Model), 22).await;
    let cancelled = child("d", "economy").await;
    d.end(&cancelled, S::Cancelled, None, 23).await;
    // The retry on a stronger class that fixed it is the second attempt, so it is not a first try.
    let mut retry = profile("standard");
    retry.push((meta::TRIES, "1"));
    retry.push((meta::ESCALATED_FROM, "x"));
    let fixed = d.make("b", Some((boss.id, boss.id)), &retry, 24).await;
    d.end(&fixed, S::Completed, None, 25).await;
    // An evaluation never teaches anything.
    let mut evaluated = profile("economy");
    evaluated.push((EVAL_LABEL, "run-1"));
    let eval = d.make("e", Some((boss.id, boss.id)), &evaluated, 26).await;
    d.end(&eval, S::Completed, None, 27).await;

    let stats = d.ledger.class_stats(&tenant(), since(0)).await.unwrap();
    assert_eq!(stats.len(), 1, "{stats:?}");
    assert_eq!((stats[0].samples, stats[0].first_try_ok), (2, 1));
    assert_eq!(stats[0].class, ranzip_core::ModelClass::Economy);
    let models = d.ledger.model_stats(&tenant(), since(0)).await.unwrap();
    assert_eq!((models[0].selector.as_str(), models[0].samples, models[0].first_try_ok), ("big/smart", 2, 1));

    let tree = d.ledger.assignments(&tenant(), boss.id).await.unwrap();
    assert_eq!(tree.len(), 6);
    let second = tree.iter().find(|a| a.escalated_from.is_some()).unwrap();
    assert_eq!((second.attempt, second.outcome.as_str(), second.class.as_deref()), (2, "completed", Some("standard")));
    let failed = tree.iter().find(|a| a.agent == "b" && a.attempt == 1).unwrap();
    assert_eq!((failed.outcome.as_str(), failed.failure_kind.as_deref()), ("failed", Some("validation")));
}

#[tokio::test]
async fn a_delegated_task_has_one_row_that_follows_it_to_its_end() {
    let d = db();
    let boss = d.make("boss", None, &[], 10).await;
    let kid = d.make("kid", Some((boss.id, boss.id)), &[(meta::KIND, "research")], 11).await;
    assert_eq!(d.ledger.assignments(&tenant(), boss.id).await.unwrap()[0].outcome, "created");
    let kid = d.respond(&kid, "big/smart", 40, 20).await;
    d.end(&kid, S::Completed, None, 30).await;
    let rows = d.ledger.assignments(&tenant(), boss.id).await.unwrap();
    assert_eq!(rows.len(), 1);
    assert_eq!(
        (rows[0].outcome.as_str(), rows[0].cost_micros, rows[0].ended_at),
        ("completed", 40, Some(Timestamp(30)))
    );
    assert_eq!(rows[0].model.as_deref(), Some("big/smart"));
}

#[tokio::test]
async fn compacting_a_run_keeps_its_ledger_and_deleting_it_takes_it() {
    let later = Timestamp(ranzip_core::SystemClock.now().millis() + 86_400_000);
    for (mode, kept) in [(RetentionMode::Compact, true), (RetentionMode::Delete, false)] {
        let d = db();
        let boss = d.make("boss", None, &[], 10).await;
        let boss = d.respond(&boss, "big/smart", 100, 20).await;
        let kid = d.make("kid", Some((boss.id, boss.id)), &[(meta::KIND, "code")], 21).await;
        d.end(&kid, S::Completed, None, 22).await;
        d.end(&boss, S::Completed, None, 30).await;
        SqliteRetention::open(&d.path()).unwrap().apply(&tenant(), later, mode).await.unwrap();
        let rows = d.ledger.usage(&tenant(), &UsageQuery::new(UsageBy::Model, since(0))).await.unwrap();
        let tree = d.ledger.assignments(&tenant(), boss.id).await.unwrap();
        if kept {
            assert_eq!(rows[0].cost_micros, 100, "the events are gone, the numbers stay");
            assert_eq!(tree.len(), 1);
        } else {
            assert!(rows.is_empty() && tree.is_empty(), "a deleted run leaves no row: {rows:?}");
        }
    }
}

#[tokio::test]
async fn what_a_run_says_about_itself_is_checked_before_the_ledger_keeps_it() {
    let d = db();
    let boss = d.make("boss", None, &[], 10).await;
    let huge = "w".repeat(10_000);
    let hostile: Vec<(&str, &str)> = vec![
        ("work", huge.as_str()),
        ("project", "has space; DROP TABLE"),
        (meta::ACTIVITY, "ok-id_1.2:3"),
        (meta::CLASS, "ADVANCED"),
        (meta::KIND, "Code"),
        (meta::COMPLEXITY, "enormous"),
        (meta::RISK, "Low"),
        (meta::TRIES, "9223372036854775807"),
        (meta::ESCALATED_FROM, "<script>"),
    ];
    let kid = d.make("kid", Some((boss.id, boss.id)), &hostile, 11).await;
    let kid = d.respond(&kid, "big/smart", 5, 12).await;
    d.end(&kid, S::Completed, None, 13).await;

    let tree = d.ledger.assignments(&tenant(), boss.id).await.unwrap();
    let a = &tree[0];
    assert_eq!((a.kind.as_deref(), a.complexity.as_deref(), a.risk.as_deref()), (Some("code"), None, Some("low")));
    assert_eq!(a.class.as_deref(), Some("advanced"), "a word is written the way the enumeration writes it");
    assert_eq!((a.attempt, a.escalated_from.as_deref()), (1001, None), "a count is bounded and an id must be an id");
    let by_work = d.ledger.usage(&tenant(), &UsageQuery::new(UsageBy::Work, since(0))).await.unwrap();
    assert_eq!(by_work[0].key, "", "a work id that is not an id is not kept");
    let by_project = d.ledger.usage(&tenant(), &UsageQuery::new(UsageBy::Project, since(0))).await.unwrap();
    assert_eq!(by_project[0].key, "");
    let by_activity = d.ledger.usage(&tenant(), &UsageQuery::new(UsageBy::Activity, since(0))).await.unwrap();
    assert_eq!(by_activity[0].key, "ok-id_1.2:3");
}

#[tokio::test]
async fn a_persons_erase_takes_what_a_run_was_for_and_keeps_its_numbers() {
    let d = db();
    let boss = d.make("boss", None, &[("work", "w1")], 10).await;
    let kid_meta = [("work", "w1"), (meta::ACTIVITY, "a1"), (meta::KIND, "code"), (meta::CLASS, "economy")];
    let kid = d.make("kid", Some((boss.id, boss.id)), &kid_meta, 11).await;
    let kid = d.respond(&kid, "big/cheap", 40, 12).await;
    d.end(&kid, S::Completed, None, 13).await;
    d.end(&boss, S::Completed, None, 14).await;
    SqliteRetention::open(&d.path()).unwrap().erase(&tenant(), &[boss.id]).await.unwrap();

    let works = d.ledger.usage(&tenant(), &UsageQuery::new(UsageBy::Work, since(0))).await.unwrap();
    assert_eq!(
        works.iter().map(|r| (r.key.as_str(), r.cost_micros)).collect::<Vec<_>>(),
        [("", 40)],
        "spend does not move"
    );
    let tree = d.ledger.assignments(&tenant(), boss.id).await.unwrap();
    assert_eq!(tree.len(), 1);
    assert_eq!((tree[0].kind.clone(), tree[0].escalated_from.clone(), tree[0].cost_micros), (None, None, 40));
    assert!(
        d.ledger.class_stats(&tenant(), since(0)).await.unwrap().is_empty(),
        "what it was for is gone, so it teaches nothing"
    );
}

#[tokio::test]
async fn running_out_of_money_or_time_and_a_retry_with_no_count_are_not_evidence_about_a_class() {
    let d = db();
    let boss = d.make("boss", None, &[], 10).await;
    let tagged = |extra: &[(&'static str, &'static str)]| {
        let mut all = vec![(meta::CLASS, "economy"), (meta::KIND, "code"), (meta::COMPLEXITY, "low")];
        all.extend_from_slice(extra);
        all
    };
    let limit = |kind: ranzip_core::LimitKind| {
        let mut f = Failure::new(FailureKind::LimitExceeded, "A limit was reached.");
        f.limit = Some(kind);
        f
    };
    let run = |extra: Vec<(&'static str, &'static str)>, failure: Option<Failure>| {
        let (d, boss) = (&d, boss.id);
        async move {
            let child = d.make("kid", Some((boss, boss)), &extra, 11).await;
            let mut next = child.clone();
            next.state = if failure.is_some() { S::Failed } else { S::Completed };
            next.failure = failure;
            d.repo.commit(Commit::new(next, child.version)).await.unwrap();
        }
    };
    run(tagged(&[]), Some(limit(ranzip_core::LimitKind::Iterations))).await;
    run(tagged(&[]), Some(limit(ranzip_core::LimitKind::ToolCalls))).await;
    run(tagged(&[]), Some(limit(ranzip_core::LimitKind::Cost))).await;
    run(tagged(&[]), Some(limit(ranzip_core::LimitKind::ActiveTime))).await;
    // A retry that says where it came from but not how many times it was tried is still a retry.
    run(tagged(&[(meta::ESCALATED_FROM, "earlier")]), None).await;
    let stats = d.ledger.class_stats(&tenant(), since(0)).await.unwrap();
    assert_eq!(
        (stats[0].samples, stats[0].first_try_ok),
        (2, 0),
        "only the two limits a stronger model could change: {stats:?}"
    );
}

#[tokio::test]
async fn a_task_reads_as_its_first_try_with_what_trying_again_cost_and_leaves_out_what_says_nothing_about_a_model() {
    let d = db();
    let boss = d.make("boss", None, &[], 10).await;
    let profile = |class: &'static str| -> Vec<(&'static str, &'static str)> {
        vec![(meta::CLASS, class), (meta::KIND, "code"), (meta::COMPLEXITY, "high"), (meta::RISK, "low")]
    };
    // Economy failed, standard failed, advanced did it: one task, two escalations.
    let first = d.make("a", Some((boss.id, boss.id)), &profile("economy"), 11).await;
    let first_done = d.respond(&first, "small/fast", 100, 12).await;
    d.end(&first_done, S::Failed, Some(FailureKind::Validation), 13).await;
    let id = first.id.to_string();
    let mut second = profile("standard");
    second.extend([(meta::TRIES, "1"), (meta::ESCALATED_FROM, id.as_str())]);
    let second = d.make("a", Some((boss.id, boss.id)), &second, 14).await;
    let second_done = d.respond(&second, "mid/model", 300, 15).await;
    d.end(&second_done, S::Failed, Some(FailureKind::Tool), 16).await;
    let id = second.id.to_string();
    let mut third = profile("advanced");
    third.extend([(meta::TRIES, "2"), (meta::ESCALATED_FROM, id.as_str())]);
    let third = d.make("a", Some((boss.id, boss.id)), &third, 17).await;
    let third_done = d.respond(&third, "big/smart", 900, 18).await;
    d.end(&third_done, S::Completed, None, 19).await;
    // A task that worked the first time, an outage and an evaluation.
    let easy = d.make("b", Some((boss.id, boss.id)), &profile("economy"), 20).await;
    let easy_done = d.respond(&easy, "small/fast", 50, 21).await;
    d.end(&easy_done, S::Completed, None, 22).await;
    let outage = d.make("c", Some((boss.id, boss.id)), &profile("economy"), 23).await;
    d.end(&outage, S::Failed, Some(FailureKind::Model), 24).await;
    let mut evaluated = profile("economy");
    evaluated.push((EVAL_LABEL, "run-1"));
    let eval = d.make("e", Some((boss.id, boss.id)), &evaluated, 25).await;
    d.end(&eval, S::Completed, None, 26).await;

    let tasks = d.ledger.tasks(&tenant(), since(0), 100).await.unwrap();
    assert_eq!(tasks.len(), 2, "{tasks:?}");
    // Newest first.
    assert_eq!((tasks[0].first_try_ok, tasks[0].escalations, tasks[0].total_micros()), (true, 0, 50));
    let hard = &tasks[1];
    assert!(!hard.first_try_ok);
    assert_eq!((hard.escalations, hard.cost_micros, hard.extra_micros), (2, 100, 1200));
    assert_eq!(
        (hard.class, hard.kind, hard.complexity),
        (
            Some(ranzip_core::ModelClass::Economy),
            Some(ranzip_core::ActivityKind::Code),
            Some(ranzip_core::Degree::High)
        )
    );
    assert_eq!(hard.model.as_deref(), Some("big/smart"));
    // A window and a limit are respected.
    assert_eq!(d.ledger.tasks(&tenant(), since(15), 100).await.unwrap().len(), 1);
    assert_eq!(d.ledger.tasks(&tenant(), since(0), 1).await.unwrap().len(), 1);
    assert!(d.ledger.tasks(&TenantId::new("someone-else").unwrap(), since(0), 100).await.unwrap().is_empty());
}
