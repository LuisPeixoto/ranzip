//! The history of the calls a work made to models is read from the events of its runs: answers, retries and failures.

mod common;

use common::{request, until, world};
use ranzip_core::{EventKind, ExecutionEngine, ExecutionEvent, TenantId, Timestamp, WorkStatus};
use ranzip_sim::Turn;
use ranzip_work::calls::{CallKind, describe, lines_of};
use serde_json::json;

#[tokio::test]
async fn every_answer_a_retry_and_a_failed_run_is_a_line_of_the_history() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(vec![
        Turn::call("work.progress", json!({"activities": [{"id": 1, "title": "Look", "status": "done"}]})),
        Turn::call("exec.run", json!({"program": "echo", "args": ["ok"]})),
        Turn::call("work.deliver", json!({"summary": "Looked.", "evidence": ["call_2_0"]})),
        Turn::Say("Done.".into()),
    ])
    .await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    let root = done.rounds[0].execution.expect("the round's run");
    let tenant = TenantId::local();
    let run = w.engine.get(&tenant, root).await.unwrap();
    let events = w.engine.events(&tenant, root, 0).await.unwrap();

    let lines = lines_of(&run, &events);
    let answers = lines.iter().filter(|l| l.kind == CallKind::Answer).count();
    assert_eq!(answers, 4, "one for each turn: {lines:#?}");
    assert!(lines.iter().all(|l| l.kind == CallKind::Answer), "nothing failed");
    assert!(lines.iter().all(|l| l.model.is_some()));
    assert!(describe(&lines[0]).contains("answered"), "{}", describe(&lines[0]));

    // A retry is told with why, and a run that failed ends the history with its reason.
    let mut retry = events[0].clone();
    retry = ExecutionEvent {
        kind: EventKind::ModelRetrying,
        at: Timestamp(5),
        payload: json!({"attempt": 1, "delay_ms": 60000, "error": "opencode: too many requests (HTTP 429)"}),
        ..retry
    };
    let mut failed = run.clone();
    failed.failure = Some(ranzip_core::Failure::unavailable("The model failed 3 times in a row."));
    let lines = lines_of(&failed, &[retry]);
    assert_eq!(lines.len(), 2, "{lines:#?}");
    assert_eq!(lines[0].kind, CallKind::Retry);
    assert!(describe(&lines[0]).contains("429"), "{}", describe(&lines[0]));
    assert_eq!(lines[1].kind, CallKind::RunFailed);
    assert!(describe(&lines[1]).contains("failed 3 times"), "{}", describe(&lines[1]));
}
