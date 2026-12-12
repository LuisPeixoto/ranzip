//! Replaying a run against a script (ADR-0061): in the recorded mode nothing runs.

mod common;

use common::*;
use ranzip_core::{Action, ApprovalDecision, ExecutionEngine, ExecutionState as S, Grants, Permission, ReplayTools};
use ranzip_sim::Turn;
use serde_json::json;

fn write(path: &str) -> Turn {
    Turn::call("files.write", json!({"path": path, "content": "x"}))
}

#[tokio::test]
async fn a_recorded_replay_answers_from_the_record_and_runs_nothing_and_asks_nobody() {
    let h = harness(vec![
        // The run being repeated: one write a person approved.
        write("a.txt"),
        Turn::Say("first".into()),
        // The replay: the same write, then a different one that never happened.
        write("a.txt"),
        write("b.txt"),
        Turn::Say("second".into()),
    ]);
    let mut new = request("save it", &["files.write"]);
    new.grants =
        Grants::none().with(Permission::use_tool("files.write")).with(Permission::new(Action::Write, "workspace:*"));
    let started = h.engine.submit(new).await.unwrap();
    wait_for_state(&h.engine, started.id, S::WaitingForApproval).await;
    let approval = pending_approval(&h.engine, started.id).await;
    let yes = ApprovalDecision {
        approve: true,
        decided_by: "me".into(),
        note: None,
        call_hash: Some(approval.call_hash.clone()),
        automatic: false,
        remember: false,
    };
    h.engine.decide(&local(), started.id, approval.id, yes).await.unwrap();
    let source = settled(&h.engine, started.id).await;
    assert_eq!(source.state, S::Completed, "{:?}", source.failure);
    assert_eq!(h.write.count(), 1);

    let again = h.engine.replay_request(&local(), source.id, "sim", ReplayTools::Recorded).await.unwrap();
    assert_eq!(again.grants, source.grants);
    let done = run(&h.engine, again).await;
    assert_eq!(done.state, S::Completed, "{:?}", done.failure);
    assert_eq!(done.result.as_ref().unwrap().text, "second");
    assert_eq!(done.replay.unwrap().of, source.id);
    assert_eq!(h.write.count(), 1, "nothing was written again, and the other file never");
    let detail = h.engine.detail(&local(), done.id).await.unwrap();
    assert!(detail.approvals.is_empty(), "nobody was asked");
    assert_eq!(detail.tool_calls.len(), 2);
    assert_eq!(detail.tool_calls[0].result, Some(json!({"written": "a.txt"})));
    assert!(detail.tool_calls[1].error.as_deref().unwrap().contains("not in the recording"), "{detail:?}");
}

#[tokio::test]
async fn a_live_replay_runs_the_tools_again_and_asks_again() {
    // The first run is cancelled while it waits, so it takes one turn; the replay takes the next.
    let h = harness(vec![write("a.txt"), write("a.txt"), Turn::Say("second".into())]);
    let mut new = request("save it", &["files.write"]);
    new.grants =
        Grants::none().with(Permission::use_tool("files.write")).with(Permission::new(Action::Write, "workspace:*"));
    let started = h.engine.submit(new).await.unwrap();
    wait_for_state(&h.engine, started.id, S::WaitingForApproval).await;
    h.engine.cancel(&local(), started.id, None).await.unwrap();

    let again = h.engine.replay_request(&local(), started.id, "sim", ReplayTools::Live).await.unwrap();
    let live = h.engine.submit(again).await.unwrap();
    wait_for_state(&h.engine, live.id, S::WaitingForApproval).await;
    assert_eq!(h.write.count(), 0);
}

#[tokio::test]
async fn only_a_finished_run_can_be_replayed() {
    let h = harness(vec![Turn::Hang]);
    let started = h.engine.submit(request("wait", &[])).await.unwrap();
    wait_for_state(&h.engine, started.id, S::WaitingForModel).await;
    let refused = h.engine.replay_request(&local(), started.id, "sim", ReplayTools::Recorded).await;
    assert!(refused.unwrap_err().to_string().contains("finished"));
}

#[tokio::test]
async fn a_replay_of_a_run_inside_an_envelope_never_runs_inside_one() {
    let h = harness(vec![Turn::Say("first".into())]);
    let mut new = request("work", &[]);
    new.envelope = Some(ranzip_core::Envelope {
        max_cost_micros: 1_000_000,
        max_active_minutes: 10,
        max_rounds: 2,
        max_agents: 1,
        agents: vec!["coder".into()],
        access: vec!["read:*".into()],
        commands: vec![],
        hosts: vec![],
        disk_mb: 128,
        permissions: Default::default(),
        crew: Default::default(),
        outbox: Default::default(),
    });
    let source = run(&h.engine, new).await;
    assert_eq!(source.state, S::Completed, "{:?}", source.failure);
    assert!(source.envelope.is_some());
    let again = h.engine.replay_request(&local(), source.id, "sim", ReplayTools::Recorded).await.unwrap();
    assert!(again.envelope.is_none(), "a repeat is never freer than the person's own say");
}
