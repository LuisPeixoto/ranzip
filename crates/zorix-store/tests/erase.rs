//! Deleting runs (ADR-0086) on a real database, with runs made by a real engine: nothing a run said or read is left in any table, in the
//! file or in its log; its numbers stay, so totals do not move; what is still going or still needed is left whole and says why.

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use rusqlite::Connection;
use zorix_core::{
    AgentStore, ConversationId, ExecutionEngine, ExecutionId, ExecutionRepository, ExecutionState as S, Grants,
    KeepReason, ListFilter, NewExecution, Permission, TaskRequest, TenantId, Timestamp,
};
use zorix_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use zorix_sim::DemoModel;
use zorix_store::{EraseOptions, SqliteAgentStore, SqliteRepository, SqliteRetention};
use zorix_tools::{BuiltinConfig, register_builtin};

struct World {
    dir: tempfile::TempDir,
    engine: Engine,
    repository: Arc<SqliteRepository>,
    retention: SqliteRetention,
}

fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("zorix.sqlite");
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
async fn run(world: &World, new: NewExecution, leave_waiting: bool) -> zorix_core::Execution {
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
    let approval = detail.approvals.iter().find(|a| a.status == zorix_core::ApprovalStatus::Pending).unwrap().clone();
    let decision = zorix_core::ApprovalDecision {
        approve: true,
        decided_by: "luis".into(),
        note: None,
        call_hash: Some(approval.call_hash),
        automatic: false,
    };
    world.engine.decide(&tenant(), started.id, approval.id, decision).await.unwrap();
    settle().await
}

fn db(world: &World) -> Connection {
    Connection::open(world.dir.path().join("zorix.sqlite")).unwrap()
}

fn count(world: &World, sql: &str) -> i64 {
    db(world).query_row(sql, [], |r| r.get(0)).unwrap()
}

/// Whether the bytes of `text` are anywhere in the database or its log.
fn on_disk(dir: &Path, text: &str) -> bool {
    ["zorix.sqlite", "zorix.sqlite-wal"].iter().any(|name| {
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
    let agents = SqliteAgentStore::open(&w.dir.path().join("zorix.sqlite")).unwrap();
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
        w.retention.conversation_roots(&tenant(), None, Some(zorix_core::AgentId::new())).await.unwrap().is_empty()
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
