//! Deleting runs (ADR-0086) on a real database, with runs made by a real engine: nothing a run said or read is left in any table, in the
//! file or in its log; its numbers stay, so totals do not move; what is still going or still needed is left whole and says why.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use ranzip_core::plan::{Plan, PlanDraft, PlanStore};
use ranzip_core::{
    AgentId, AgentSlug, AgentStore, ConversationId, ExecutionEngine, ExecutionId, ExecutionRepository,
    ExecutionState as S, Fired, Grants, KeepReason, LearnChange, LearnedItem, LearningPass, ListFilter, MemoryFilter,
    MemoryKind, MemoryOrigin, MemoryStore, NewExecution, Permission, RetentionMode, RunState, StepKind, StepRun,
    StepState, TaskRequest, TenantId, Then, Timestamp, WaitId, WaitKind, WaitStatus, Workflow, WorkflowRun,
    WorkflowRunId, WorkflowSlug, WorkflowSpec, WorkflowStore, WorkflowWait,
};
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use ranzip_sim::DemoModel;
use ranzip_store::{
    EraseOptions, SqliteAgentStore, SqliteMemoryStore, SqlitePlanStore, SqliteRepository, SqliteRetention,
    SqliteWorkflowStore,
};
use ranzip_tools::{BuiltinConfig, register_builtin};
use rusqlite::Connection;

struct World {
    dir: tempfile::TempDir,
    engine: Engine,
    repository: Arc<SqliteRepository>,
    retention: SqliteRetention,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ranzip.sqlite");
    let registry = Arc::new(InMemoryToolRegistry::new());
    register_builtin(&*registry, &BuiltinConfig { notes_file: dir.path().join("notes.json") }).unwrap();
    let repository = Arc::new(SqliteRepository::open(&path).unwrap());
    let config = EngineConfig { sole_owner: true, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let engine = Engine::builder(repository.clone(), Arc::new(DemoModel::new())).tools(registry).config(config).build();
    let retention = SqliteRetention::open(&path).unwrap();
    World { dir, engine, repository, retention }
}

fn tenant() -> TenantId {
    TenantId::local()
}

fn request(prompt: &str, conversation: Option<&str>) -> NewExecution {
    NewExecution {
        request: TaskRequest { prompt: prompt.into(), model: "demo".into(), ..TaskRequest::default() },
        grants: Grants::none().with(Permission::use_tool("math.evaluate")).with(Permission::use_tool("notes.put")),
        conversation: conversation.map(|c| ConversationId::new(c).unwrap()),
        ..NewExecution::default()
    }
}

/// Start a run and, when it asks to save a note, approve it unless `leave_waiting`.
async fn run(world: &World, new: NewExecution, leave_waiting: bool) -> ranzip_core::Execution {
    let started = world.engine.submit(new).await.unwrap();
    let settle = || async {
        tokio::time::timeout(Duration::from_secs(10), world.engine.settle(&tenant(), started.id))
            .await
            .unwrap()
            .unwrap()
    };
    let waiting = settle().await;
    if waiting.state != S::WaitingForApproval || leave_waiting {
        return waiting;
    }
    let detail = world.engine.detail(&tenant(), started.id).await.unwrap();
    let approval = detail.approvals.iter().find(|a| a.status == ranzip_core::ApprovalStatus::Pending).unwrap().clone();
    let decision = ranzip_core::ApprovalDecision {
        approve: true,
        decided_by: "luis".into(),
        note: None,
        call_hash: Some(approval.call_hash),
        automatic: false,
        remember: false,
    };
    world.engine.decide(&tenant(), started.id, approval.id, decision).await.unwrap();
    settle().await
}

fn db(world: &World) -> Connection {
    Connection::open(world.dir.path().join("ranzip.sqlite")).unwrap()
}

fn count(world: &World, sql: &str) -> i64 {
    db(world).query_row(sql, [], |r| r.get(0)).unwrap()
}

/// Whether the bytes of `text` are anywhere in the database or its log.
fn on_disk(dir: &Path, text: &str) -> bool {
    ["ranzip.sqlite", "ranzip.sqlite-wal"].iter().any(|name| {
        std::fs::read(dir.join(name)).is_ok_and(|bytes| bytes.windows(text.len()).any(|w| w == text.as_bytes()))
    })
}

#[tokio::test]
async fn deleting_a_run_leaves_none_of_its_content_and_all_of_its_numbers() {
    let w = world();
    let marker = "quokka-seventeen-marker";
    let mut new = request(&format!("What is 17*23 and save it as result {marker}"), Some("talk-1"));
    new.request.instructions = Some(format!("Be brief. {marker}"));
    let done = run(&w, new, false).await;
    assert_eq!(done.state, S::Completed);
    let before = w.repository.get(&tenant(), done.id).await.unwrap().unwrap();
    // What only that conversation remembered, its name, and the exchange as a later run recalled it.
    let conn = db(&w);
    conn.execute(
        "INSERT INTO memory_items (id, tenant, scope, scope_key, kind, content, content_hash, status, origin, created_at, updated_at, confirmed_at) VALUES ('018f0000-0000-7000-8000-000000000001','local','conversation','talk-1','fact',?1,'h','active','{}',1,1,1)",
        [format!("remembered {marker}")],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO conversation_titles (tenant, conversation, title) VALUES ('local','talk-1',?1)",
        [marker],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO operations (execution_id, tenant, project, conversation, state, finished_at, text, text_hash, doc) VALUES (?1,'local',NULL,'talk-1','completed',1,?2,'o','{}')",
        [done.id.to_string(), format!("past work {marker}")],
    )
    .unwrap();
    let other = ExecutionId::new();
    conn.execute(
        "INSERT INTO context_snapshots (execution_id, tenant, created_at, doc) VALUES (?1,'local',1,?2)",
        [
            other.to_string(),
            format!(r#"{{"items":[{{"id":"c:{}","text":"{marker}"}},{{"id":"m:x","text":"kept"}}]}}"#, done.id),
        ],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO snapshot_items (execution_id, item) VALUES (?1,?2)",
        [other.to_string(), format!("c:{}", done.id)],
    )
    .unwrap();
    drop(conn);
    assert!(on_disk(w.dir.path(), marker));

    let report = w.retention.erase(&tenant(), &[done.id]).await.unwrap();
    assert_eq!((report.deleted.clone(), report.records, report.kept.len()), (vec![done.id], 1, 0), "{report:?}");

    for table in
        ["events", "checkpoints", "tool_calls", "approvals", "operations", "conversation_titles", "memory_items"]
    {
        assert_eq!(count(&w, &format!("SELECT COUNT(*) FROM {table}")), 0, "{table} should be empty");
    }
    assert!(!on_disk(w.dir.path(), marker), "the text is gone from the file and its log");
    let recalled: String = db(&w)
        .query_row("SELECT doc FROM context_snapshots WHERE execution_id = ?1", [other.to_string()], |r| r.get(0))
        .unwrap();
    assert!(recalled.contains("kept") && recalled.contains("\"scrubbed\":true"), "{recalled}");

    // No list shows it; a total still counts it, to the last micro-dollar.
    assert!(w.repository.list(&tenant(), &ListFilter::default()).await.unwrap().is_empty());
    let totals = w.repository.list(&tenant(), &ListFilter::all_since(Timestamp(0))).await.unwrap();
    assert_eq!(totals.len(), 1);
    let left = &totals[0];
    assert!(left.erased && left.result.is_none() && left.conversation.is_none() && left.request.prompt.is_empty());
    assert_eq!(left.request.model, "demo");
    assert_eq!(
        (left.usage, left.created_at, left.finished_at, left.state),
        (before.usage, before.created_at, before.finished_at, before.state)
    );

    // Asking again says there is no such run.
    let again = w.retention.erase(&tenant(), &[done.id]).await.unwrap();
    assert_eq!(again.kept[0].why, KeepReason::Missing);
}

#[tokio::test]
async fn what_is_still_going_or_still_needed_stays_whole_and_says_why() {
    let w = world();
    let waiting = run(&w, request("What is 17*23 and save it as result", None), true).await;
    assert_eq!(waiting.state, S::WaitingForApproval);
    let parent = run(&w, request("What is 17*23 and save it as result", None), false).await;
    let child = run(&w, request("What is 17*23 and save it as result", None), false).await;
    let step = run(&w, request("What is 17*23 and save it as result", None), false).await;
    let tasked = run(&w, request("What is 17*23 and save it as result", None), false).await;
    let conn = db(&w);
    conn.execute(
        "UPDATE executions SET root = ?1, parent = ?1 WHERE id = ?2",
        [parent.id.to_string(), child.id.to_string()],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO workflow_runs (id, tenant, workflow_id, state, started_at, revision, doc) VALUES ('r1','local','w1','waiting',1,1,?1)",
        [format!(r#"{{"steps":{{"a":{{"execution":"{}"}}}}}}"#, step.id)],
    )
    .unwrap();
    conn.execute(
        "INSERT INTO tasks (id, tenant, project_id, key, state, rank, revision, updated_at, doc) VALUES ('t1','local','p1','OPS-1','in_progress',1,1,1,?1)",
        [format!(r#"{{"runs":[{{"execution":"{}","outcome":"running"}}]}}"#, tasked.id)],
    )
    .unwrap();
    drop(conn);

    let report =
        w.retention.erase(&tenant(), &[waiting.id, child.id, step.id, tasked.id, ExecutionId::new()]).await.unwrap();
    assert!(report.deleted.is_empty(), "{report:?}");
    let why: Vec<KeepReason> = report.kept.iter().map(|k| k.why).collect();
    assert_eq!(
        why,
        [KeepReason::Active, KeepReason::SubRun, KeepReason::Workflow, KeepReason::Task, KeepReason::Missing]
    );
    assert!(count(&w, "SELECT COUNT(*) FROM events") > 0);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM executions WHERE erased = 1"), 0);

    // The tree goes with its top, both rows; another tenant cannot delete it.
    let theirs = w.retention.erase(&TenantId::new("globex").unwrap(), &[parent.id]).await.unwrap();
    assert_eq!(theirs.kept[0].why, KeepReason::Missing);
    let report = w.retention.erase(&tenant(), &[parent.id, parent.id]).await.unwrap();
    assert_eq!((report.deleted.len(), report.records), (1, 2));
    assert_eq!(count(&w, "SELECT COUNT(*) FROM executions WHERE erased = 1"), 2);
}

#[tokio::test]
async fn finished_roots_are_what_delete_all_finished_deletes() {
    let w = world();
    let waiting = run(&w, request("What is 17*23 and save it as result", None), true).await;
    let done = run(&w, request("What is 17*23 and save it as result", None), false).await;
    let ids = w.retention.finished_roots(&tenant()).await.unwrap();
    assert_eq!(ids, vec![done.id]);
    w.retention.erase(&tenant(), &ids).await.unwrap();
    assert!(w.retention.finished_roots(&tenant()).await.unwrap().is_empty());
    assert!(w.repository.get(&tenant(), waiting.id).await.unwrap().is_some_and(|e| !e.erased));
}

#[tokio::test]
async fn deleting_a_conversation_takes_its_runs_and_forgets_what_was_learned_only_when_asked() {
    let w = world();
    let agents = SqliteAgentStore::open(&w.dir.path().join("ranzip.sqlite")).unwrap();
    let talk = ConversationId::new("talk-9").unwrap();
    let first = run(&w, request("What is 17*23 and save it as result", Some("talk-9")), false).await;
    let second = run(&w, request("What is 17*23 and save it as result", Some("talk-9")), false).await;
    let apart = run(&w, request("What is 17*23 and save it as result", Some("talk-10")), false).await;

    // A name is kept for a conversation that exists, and only for the tenant that has it.
    agents.rename_conversation(&tenant(), &talk, Some("Sums")).await.unwrap();
    assert!(agents.rename_conversation(&tenant(), &ConversationId::new("nothing").unwrap(), Some("x")).await.is_err());
    assert!(agents.rename_conversation(&TenantId::new("globex").unwrap(), &talk, Some("x")).await.is_err());

    // What was approved into the agent's memory during the first run, and something a person typed.
    let conn = db(&w);
    for (id, origin) in [
        (
            "018f0000-0000-7000-8000-000000000002",
            format!(
                r#"{{"by":"model","execution_id":"{}","call_id":"c","approval_id":null,"approved_by":"l"}}"#,
                first.id
            ),
        ),
        ("018f0000-0000-7000-8000-000000000003", r#"{"by":"user","name":"cli"}"#.to_string()),
    ] {
        conn.execute(
            "INSERT INTO memory_items (id, tenant, scope, scope_key, kind, content, content_hash, status, origin, created_at, updated_at, confirmed_at) VALUES (?1,'local','global','','fact',?1,?1,'active',?2,1,1,1)",
            [id.to_string(), origin],
        )
        .unwrap();
    }
    drop(conn);

    let ids = w.retention.conversation_roots(&tenant(), Some(&talk), None).await.unwrap();
    assert_eq!(ids, vec![first.id, second.id]);
    let all = w.retention.conversation_roots(&tenant(), None, None).await.unwrap();
    assert_eq!(all, vec![first.id, second.id, apart.id]);
    assert!(
        w.retention.conversation_roots(&tenant(), None, Some(ranzip_core::AgentId::new())).await.unwrap().is_empty()
    );

    // Without asking, deleting keeps what was approved; asking takes it, and never what a person typed.
    let report = w.retention.erase(&tenant(), &[second.id]).await.unwrap();
    assert_eq!(report.forgotten, 0);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM conversation_titles"), 1, "the conversation still has a run");
    let report = w.retention.erase_with(&tenant(), &[first.id], EraseOptions { forget_learned: true }).await.unwrap();
    assert_eq!((report.deleted.len(), report.forgotten), (1, 1));
    assert_eq!(count(&w, "SELECT COUNT(*) FROM memory_items"), 1);
    assert_eq!(count(&w, "SELECT COUNT(*) FROM conversation_titles"), 0);
    assert_eq!(w.retention.conversation_roots(&tenant(), None, None).await.unwrap(), vec![apart.id]);
}

fn workflows(world: &World) -> SqliteWorkflowStore {
    SqliteWorkflowStore::open(&world.dir.path().join("ranzip.sqlite")).unwrap()
}

async fn workflow(store: &SqliteWorkflowStore, slug: &str, text: &str) -> Workflow {
    let mut spec = WorkflowSpec::blank(slug);
    spec.description = text.into();
    spec.steps.push(ranzip_core::Step {
        id: "ask".into(),
        title: "Ask".into(),
        x: 0,
        y: 0,
        kind: StepKind::Agent {
            agent: AgentSlug::new("researcher").unwrap(),
            prompt: text.into(),
            version: None,
            model: None,
            max_cost_micros: None,
        },
    });
    spec.edges.push(ranzip_core::Edge { from: "start".into(), to: "ask".into(), label: None });
    store.create_workflow(&tenant(), WorkflowSlug::new(slug).unwrap(), spec, Timestamp(1)).await.unwrap()
}

/// A run of `workflow` whose one step ran `execution`, saying `text` everywhere a run says something.
async fn workflow_run(
    store: &SqliteWorkflowStore,
    workflow: &Workflow,
    state: RunState,
    execution: Option<ExecutionId>,
    child: Option<WorkflowRunId>,
    parent: Option<WorkflowRunId>,
    text: &str,
) -> WorkflowRun {
    let step = StepRun {
        state: StepState::Done,
        output: Some(serde_json::json!({ "said": text })),
        note: Some(text.into()),
        execution,
        child,
        cost_micros: 700,
        ..StepRun::default()
    };
    let run = WorkflowRun {
        id: WorkflowRunId::new(),
        tenant: tenant(),
        workflow: workflow.id,
        slug: workflow.slug.clone(),
        version: Some(1),
        test: false,
        spec: workflow.draft.clone(),
        fired: Fired {
            step: "start".into(),
            label: text.into(),
            payload: serde_json::json!({ "execution": "e-42", "title": text }),
            at: Timestamp(10),
        },
        state,
        steps: [("ask".to_string(), step)].into(),
        cost_micros: 700,
        error: None,
        chain: 0,
        from_run: parent,
        from_step: parent.map(|_| "ask".to_string()),
        started_at: Timestamp(10),
        finished_at: state.is_final().then_some(Timestamp(20)),
        revision: 0,
    };
    assert!(store.put_run(&tenant(), &run, None).await.unwrap());
    run
}

fn wait_for(run: &WorkflowRun, text: &str) -> WorkflowWait {
    WorkflowWait {
        id: WaitId::new(),
        tenant: run.tenant.clone(),
        run: run.id,
        workflow: run.workflow,
        step: "ask".into(),
        kind: WaitKind::Approval,
        title: "Approve".into(),
        message: text.into(),
        shown: serde_json::json!({ "shown": text }),
        fingerprint: "abc".into(),
        status: WaitStatus::Approved,
        due_at: None,
        then: Then::Refuse,
        default_answer: None,
        remind_at: None,
        reminded: false,
        created_at: Timestamp(11),
        decided_at: None,
        decided_by: None,
        answer: None,
        note: None,
    }
}

#[tokio::test]
async fn deleting_a_workflow_run_takes_what_it_ran_and_keeps_its_cost_and_what_stops_a_second_firing() {
    let w = world();
    let store = workflows(&w);
    let marker = "numbat-forty-marker";
    let done = run(&w, request(&format!("What is 2+2? {marker}"), None), false).await;
    let wf = workflow(&store, "digest", "plain words").await;
    let ran = workflow_run(&store, &wf, RunState::Completed, Some(done.id), None, None, marker).await;
    store.put_wait(&tenant(), &wait_for(&ran, marker)).await.unwrap();

    let report = store.erase_run(&tenant(), ran.id).await.unwrap();
    assert_eq!((report.runs, report.executions, report.kept), (1, 1, None), "{report:?}");
    assert!(!on_disk(w.dir.path(), marker), "the text is gone from the file and its log");
    assert!(store.run(&tenant(), ran.id).await.unwrap().is_none());
    assert!(store.runs(&tenant(), Some(wf.id), 10).await.unwrap().is_empty());
    assert!(store.waits_of(&tenant(), ran.id).await.unwrap().is_empty());
    assert!(w.repository.get(&tenant(), done.id).await.unwrap().unwrap().erased);
    // The budget of its period still sees what it cost, and the event that started it does not start it again.
    let budgeted = store.runs_since(&tenant(), wf.id, Timestamp(0)).await.unwrap();
    assert_eq!((budgeted.len(), budgeted[0].cost_micros, budgeted[0].state), (1, 700, RunState::Completed));
    assert!(store.fired_before(&tenant(), wf.id, "execution", "e-42").await.unwrap());
    assert!(!store.fired_before(&tenant(), wf.id, "execution", "e-43").await.unwrap());
    assert!(!store.fired_before(&TenantId::new("globex").unwrap(), wf.id, "execution", "e-42").await.unwrap());
    assert_eq!(store.erase_run(&tenant(), ran.id).await.unwrap().kept, Some(KeepReason::Missing));
}

#[tokio::test]
async fn a_workflow_run_that_is_going_or_part_of_another_stays_and_a_parent_takes_what_its_steps_started() {
    let w = world();
    let store = workflows(&w);
    let outer = workflow(&store, "outer", "outer words").await;
    let inner = workflow(&store, "inner", "inner words").await;

    let going = workflow_run(&store, &outer, RunState::Waiting, None, None, None, "going").await;
    assert_eq!(store.erase_run(&tenant(), going.id).await.unwrap().kept, Some(KeepReason::Active));
    assert_eq!(store.remove_workflow(&tenant(), outer.id).await.unwrap().kept, Some(KeepReason::Active));
    assert!(store.workflow(&tenant(), outer.id).await.unwrap().is_some());
    assert!(store.run(&tenant(), going.id).await.unwrap().is_some());

    // A run whose step still waits for a run of `inner` keeps that one, and `inner` with it.
    let child = workflow_run(&store, &inner, RunState::Completed, None, None, None, "child").await;
    let mut waiting = store.run(&tenant(), going.id).await.unwrap().unwrap();
    waiting.steps.get_mut("ask").unwrap().child = Some(child.id);
    assert!(store.put_run(&tenant(), &waiting, Some(waiting.revision)).await.unwrap());
    assert_eq!(store.remove_workflow(&tenant(), inner.id).await.unwrap().kept, Some(KeepReason::Workflow));

    let parent = workflow_run(&store, &outer, RunState::Completed, None, None, None, "parent").await;
    let started = workflow_run(&store, &inner, RunState::Completed, None, None, Some(parent.id), "started").await;
    let mut linked = store.run(&tenant(), parent.id).await.unwrap().unwrap();
    linked.steps.get_mut("ask").unwrap().child = Some(started.id);
    assert!(store.put_run(&tenant(), &linked, Some(linked.revision)).await.unwrap());
    assert_eq!(store.erase_run(&tenant(), started.id).await.unwrap().kept, Some(KeepReason::SubRun));
    let report = store.erase_run(&tenant(), parent.id).await.unwrap();
    assert_eq!((report.runs, report.kept), (2, None), "{report:?}");
    assert!(store.run(&tenant(), started.id).await.unwrap().is_none());
}

#[tokio::test]
async fn deleting_a_workflow_leaves_nothing_of_it_and_the_others_alone() {
    let w = world();
    let store = workflows(&w);
    let marker = "bilby-ninety-marker";
    let done = run(&w, request(&format!("What is 3+3? {marker}"), None), false).await;
    let doomed = workflow(&store, "doomed", marker).await;
    let other = workflow(&store, "other", "other words").await;
    let ran = workflow_run(&store, &doomed, RunState::Failed, Some(done.id), None, None, marker).await;
    let kept = workflow_run(&store, &other, RunState::Completed, None, None, None, "kept words").await;
    store.put_wait(&tenant(), &wait_for(&ran, marker)).await.unwrap();
    store.set_meta(&tenant(), &format!("cursor.task.{}.start", doomed.id), marker).await.unwrap();
    store.delivery_seen(&tenant(), doomed.id, marker, Timestamp(5), 1_000).await.unwrap();

    let report = store.remove_workflow(&tenant(), doomed.id).await.unwrap();
    assert_eq!((report.runs, report.executions, report.kept), (1, 1, None), "{report:?}");
    assert!(!on_disk(w.dir.path(), marker), "nothing it held is left in the file or its log");
    for table in ["workflow_runs", "workflows"] {
        assert_eq!(count(&w, &format!("SELECT COUNT(*) FROM {table}")), 1, "{table}");
    }
    for table in ["workflow_waits", "workflow_meta", "workflow_deliveries"] {
        assert_eq!(count(&w, &format!("SELECT COUNT(*) FROM {table}")), 0, "{table}");
    }
    assert!(store.run(&tenant(), kept.id).await.unwrap().is_some());
}

#[tokio::test]
async fn no_old_copy_of_a_deleted_run_is_left_in_the_free_space_of_the_file() {
    // The engine rewrites a run at every step and the next run moves it about: what those writes free has to be overwritten too,
    // not only what the deletion itself removes.
    let w = world();
    let marker = "wombat-sixty-marker";
    let done = run(&w, request(&format!("What is 4+4? {marker}"), None), false).await;
    let after = run(&w, request("What is 5+5?", None), false).await;
    w.retention.erase(&tenant(), &[done.id, after.id]).await.unwrap();
    assert!(!on_disk(w.dir.path(), marker), "the text is gone from the file and its log");
}

#[tokio::test]
async fn deleting_a_run_takes_what_it_proposed_and_what_was_quoted_from_it() {
    let w = world();
    let memory = SqliteMemoryStore::open(&w.dir.path().join("ranzip.sqlite")).unwrap();
    let agent = AgentId::new();
    let marker = "wombat-sixty-marker";
    let done = run(&w, request(&format!("What is 4+4? {marker}"), None), false).await;
    let late = run(&w, request("What is 5+5?", None), false).await;
    let item = |content: &str, quote: Option<&str>| LearnedItem {
        kind: MemoryKind::Fact,
        subject: None,
        content: content.into(),
        quote: quote.map(str::to_string),
        related: Vec::new(),
    };
    let pass = |execution_id, changes| LearningPass {
        execution_id,
        agent,
        model: "test/learner".into(),
        cost_micros: 7,
        error: None,
        changes,
    };
    let changes = vec![
        LearnChange::Add { item: item("Sums are checked twice.", Some(marker)), waiting: false },
        LearnChange::Add { item: item(&format!("Never approved: {marker}"), None), waiting: true },
    ];
    memory.record_learning(&tenant(), pass(done.id, changes), Timestamp(10)).await.unwrap().unwrap();
    assert!(on_disk(w.dir.path(), marker));

    w.retention.erase(&tenant(), &[done.id, late.id]).await.unwrap();

    assert!(!on_disk(w.dir.path(), marker), "neither the quote nor the proposal is left in the file or its log");
    let filter = MemoryFilter { include_inactive: true, ..MemoryFilter::default() };
    let kept = memory.all_memory(&tenant(), &filter, Timestamp(20)).await.unwrap();
    assert_eq!(kept.len(), 1, "what nobody approved went with the run");
    assert_eq!(kept[0].content, "Sums are checked twice.");
    assert!(matches!(&kept[0].origin, MemoryOrigin::Learned { quote: None, .. }));

    // A pass that was still being answered when its run was deleted: paid for, and nothing else.
    let mut slow = pass(late.id, vec![LearnChange::Add { item: item("Too late.", None), waiting: false }]);
    slow.error = Some("the words of the run".into());
    assert!(memory.record_learning(&tenant(), slow, Timestamp(30)).await.unwrap().is_none());
    assert_eq!(memory.all_memory(&tenant(), &filter, Timestamp(40)).await.unwrap().len(), 1);
    let runs = memory.learning_runs(&tenant(), Some(agent), Timestamp(0)).await.unwrap();
    assert_eq!(runs.iter().map(|r| r.cost_micros).sum::<u64>(), 14);
    assert!(runs.iter().all(|r| r.error.is_none()));
}

#[tokio::test]
async fn the_plans_a_run_proposed_go_with_it_and_with_its_conversation() {
    let world = world();
    let path = world.dir.path().join("ranzip.sqlite");
    let plans = SqlitePlanStore::open(&path).unwrap();
    let first = run(&world, request("Plan it", Some("planning")), false).await;
    let second = run(&world, request("Plan again", Some("planning")), false).await;
    let proposed_by = |by: ExecutionId| {
        let draft: PlanDraft = serde_json::from_value(serde_json::json!({
            "title": "A secret garden",
            "steps": [{"operation": {"op": "needs_you", "what": "Water the garden", "place": "settings"}}],
        }))
        .unwrap();
        let conversation = ConversationId::new("planning").unwrap();
        Plan::propose(tenant(), conversation, by, draft, vec![Vec::new()], Timestamp(1))
    };
    let (mine, theirs, loose) = (proposed_by(first.id), proposed_by(second.id), proposed_by(ExecutionId::new()));
    for plan in [&mine, &theirs, &loose] {
        plans.insert_plan(plan).await.unwrap();
    }

    world.retention.erase(&tenant(), &[first.id]).await.unwrap();
    assert!(plans.plan(&tenant(), mine.id).await.unwrap().is_none(), "it held what the run wrote");
    assert!(plans.plan(&tenant(), theirs.id).await.unwrap().is_some());

    world.retention.erase(&tenant(), &[second.id]).await.unwrap();
    assert!(plans.plan(&tenant(), theirs.id).await.unwrap().is_none());
    assert!(plans.plan(&tenant(), loose.id).await.unwrap().is_none(), "the conversation is gone");
}

#[tokio::test]
async fn the_plans_of_runs_that_retention_deletes_are_deleted() {
    let world = world();
    let path = world.dir.path().join("ranzip.sqlite");
    let plans = SqlitePlanStore::open(&path).unwrap();
    let only = run(&world, request("Plan it", None), false).await;
    let draft: PlanDraft = serde_json::from_value(serde_json::json!({
        "title": "Old work",
        "steps": [{"operation": {"op": "needs_you", "what": "Look", "place": "settings"}}],
    }))
    .unwrap();
    let conversation = ConversationId::new("none").unwrap();
    let plan = Plan::propose(tenant(), conversation, only.id, draft, vec![Vec::new()], Timestamp(1));
    plans.insert_plan(&plan).await.unwrap();

    let later = Timestamp(i64::MAX / 2);
    world.retention.apply(&tenant(), later, RetentionMode::Delete).await.unwrap();
    assert!(plans.plan(&tenant(), plan.id).await.unwrap().is_none());
}
