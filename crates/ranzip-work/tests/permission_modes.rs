//! The three permission modes of a work (ADR-0102): manual waits for a person, automatic lets the coordinator decide, bypass asks nobody.

mod common;

use std::time::{Duration, Instant};

use common::{World, request, world};
use ranzip_core::{ExecutionEngine, PermissionMode, TenantId, ToolCallStatus, Verdict, Work};
use ranzip_sim::Turn;
use serde_json::json;

/// A call the envelope does not list (it lists `echo`), so the policy holds it for a yes.
fn unlisted() -> Turn {
    Turn::call("exec.run", json!({"program": "pwd", "args": []}))
}

async fn start(w: &World, mode: PermissionMode) -> Work {
    let mut asked = request(w);
    asked.envelope.permissions = mode;
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap()
}

/// Follow the work until `done` says so, reading the state of the `exec.run` call too.
async fn follow(
    w: &World,
    work: &Work,
    done: impl Fn(&Work, Option<ToolCallStatus>) -> bool,
) -> (Work, Option<ToolCallStatus>) {
    let started = Instant::now();
    loop {
        w.service.tick().await;
        let now = w.service.get(work.id).await.unwrap();
        let mut status = None;
        if let Some(execution) = now.rounds.first().and_then(|r| r.execution)
            && let Ok(detail) = w.engine.detail(&TenantId::local(), execution).await
        {
            status = detail.tool_calls.iter().find(|c| c.tool == "exec.run").map(|c| c.status);
        }
        if done(&now, status) {
            return (now, status);
        }
        assert!(started.elapsed() < Duration::from_secs(60), "status {status:?}: {now:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn automatic_lets_the_coordinator_approve_a_local_command_and_records_why() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(vec![
        unlisted(),
        Turn::Say(r#"{"decision": "approve", "reason": "it only prints the folder of the copy"}"#.into()),
        Turn::Say("Done.".into()),
    ])
    .await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, status) = follow(&w, &work, |_, s| s == Some(ToolCallStatus::Succeeded)).await;
    assert_eq!(status, Some(ToolCallStatus::Succeeded), "the command ran after the coordinator approved it");
    let judged = done.judgements.first().expect("the decision is on the record");
    assert_eq!((judged.verdict, judged.tool.as_str()), (Verdict::Approve, "exec.run"));
    assert!(judged.reason.contains("prints the folder"));
    assert!(w.service.approvals_for_person(work.id).await.unwrap().is_empty(), "no person was asked");
    let detail = w.engine.detail(&TenantId::local(), done.rounds[0].execution.unwrap()).await.unwrap();
    let approval = detail.approvals.first().expect("an approval was made");
    assert_eq!(approval.decided_by.as_deref(), Some("coordinator"));
}

#[tokio::test]
async fn automatic_lets_the_coordinator_refuse_with_a_reason_and_the_work_goes_on() {
    let w = world(vec![
        unlisted(),
        Turn::Say(r#"{"decision": "deny", "reason": "not needed for the goal"}"#.into()),
        Turn::Say("Understood.".into()),
    ])
    .await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, status) = follow(&w, &work, |_, s| s == Some(ToolCallStatus::Denied)).await;
    assert_eq!(status, Some(ToolCallStatus::Denied));
    assert_eq!(done.judgements[0].verdict, Verdict::Deny);
    assert!(w.service.approvals_for_person(work.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn automatic_hands_a_call_to_a_person_when_the_coordinator_says_so_and_it_waits() {
    let w =
        world(vec![unlisted(), Turn::Say(r#"{"decision": "person", "reason": "I am not sure it is safe"}"#.into())])
            .await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, status) = follow(&w, &work, |x, _| x.judgements.iter().any(|j| j.verdict == Verdict::Person)).await;
    assert_eq!(status, Some(ToolCallStatus::AwaitingApproval), "the call waits");
    assert_eq!(done.judgements[0].verdict, Verdict::Person);
    let waiting = w.service.approvals_for_person(work.id).await.unwrap();
    assert_eq!(waiting.len(), 1, "a person is asked about it");
    assert_eq!(waiting[0].approval.tool, "exec.run");
}

#[tokio::test]
async fn automatic_refuses_when_the_coordinators_answer_cannot_be_read() {
    let w = world(vec![unlisted(), Turn::Say("sure, go ahead".into()), Turn::Say("Done.".into())]).await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, status) = follow(&w, &work, |_, s| s == Some(ToolCallStatus::Denied)).await;
    assert_eq!(status, Some(ToolCallStatus::Denied), "an unreadable answer opens nothing");
    assert_eq!(done.judgements[0].verdict, Verdict::Deny);
    assert!(done.judgements[0].reason.contains("could not be read"));
}

#[tokio::test]
async fn a_model_that_is_down_while_the_coordinator_decides_is_asked_again_and_the_call_is_not_refused() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(vec![
        unlisted(),
        Turn::Fail(ranzip_sim::Failure::Permanent("the provider is down".into())),
        Turn::Say(r#"{"decision": "approve", "reason": "it only prints the folder of the copy"}"#.into()),
        Turn::Say("Done.".into()),
    ])
    .await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, status) = follow(&w, &work, |now, s| {
        s == Some(ToolCallStatus::Succeeded) || !now.judgements.is_empty() && s == Some(ToolCallStatus::Denied)
    })
    .await;
    assert_eq!(status, Some(ToolCallStatus::Succeeded), "an outage is not an answer: {:?}", done.judgements);
    assert_eq!(done.judgements[0].verdict, Verdict::Approve);
}

#[tokio::test]
async fn a_coordinator_that_cannot_be_reached_hands_the_call_to_a_person_and_never_refuses_it() {
    let down = || Turn::Fail(ranzip_sim::Failure::Permanent("the provider is down".into()));
    let w = world(vec![unlisted(), down(), down(), down(), down(), down(), down(), down(), down(), down()]).await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, status) = follow(&w, &work, |now, s| {
        s == Some(ToolCallStatus::Denied) || now.judgements.iter().any(|j| j.verdict == Verdict::Person)
    })
    .await;
    assert_ne!(status, Some(ToolCallStatus::Denied), "an outage is not a refusal: {:?}", done.judgements);
    assert_eq!(done.judgements[0].verdict, Verdict::Person);
    assert!(done.judgements[0].reason.contains("could not be reached"), "{:?}", done.judgements[0]);
    assert_eq!(w.service.approvals_for_person(work.id).await.unwrap().len(), 1, "it waits for a person");
}

#[tokio::test]
async fn what_the_coordinator_spends_deciding_counts_against_the_envelope() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(vec![
        unlisted(),
        Turn::Say(r#"{"decision": "approve", "reason": "ok"}"#.into()),
        Turn::Say("Done.".into()),
    ])
    .await;
    let work = start(&w, PermissionMode::Automatic).await;
    let (done, _) = follow(&w, &work, |_, s| s == Some(ToolCallStatus::Succeeded)).await;
    let (spent, _, _) = done.spent();
    assert!(done.judging_cost_micros <= spent, "what deciding cost is part of what the work spent");
}

#[tokio::test]
async fn manual_keeps_every_such_call_for_a_person_and_the_coordinator_decides_nothing() {
    let w = world(vec![unlisted(), Turn::Say("Done.".into())]).await;
    let work = start(&w, PermissionMode::Manual).await;
    let (done, status) = follow(&w, &work, |_, s| s == Some(ToolCallStatus::AwaitingApproval)).await;
    assert_eq!(status, Some(ToolCallStatus::AwaitingApproval));
    assert!(done.judgements.is_empty(), "nobody but a person decides in manual mode");
    assert_eq!(w.service.approvals_for_person(work.id).await.unwrap().len(), 1);
}

#[tokio::test]
async fn bypass_runs_a_command_the_envelope_does_not_list_and_asks_nobody() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(vec![unlisted(), Turn::Say("Done.".into())]).await;
    let work = start(&w, PermissionMode::Bypass).await;
    let (done, status) = follow(&w, &work, |_, s| s == Some(ToolCallStatus::Succeeded)).await;
    assert_eq!(status, Some(ToolCallStatus::Succeeded));
    assert!(done.judgements.is_empty(), "nothing was decided by anybody: nothing was asked");
    assert!(w.service.pending_approvals(work.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn an_envelope_written_before_the_modes_reads_as_automatic() {
    let old = r#"{"max_cost_micros":1,"max_active_minutes":1,"max_rounds":1,"max_agents":1,"agents":[],"access":[],"commands":[],"hosts":[],"disk_mb":1}"#;
    let envelope: ranzip_core::Envelope = serde_json::from_str(old).unwrap();
    assert_eq!(envelope.permissions, PermissionMode::Automatic);
    assert_eq!("bypass".parse::<PermissionMode>(), Ok(PermissionMode::Bypass));
    assert_eq!("ignore".parse::<PermissionMode>(), Ok(PermissionMode::Bypass));
    assert!("whatever".parse::<PermissionMode>().is_err());
}
