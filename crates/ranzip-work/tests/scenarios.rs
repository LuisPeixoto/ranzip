//! The shapes of work the phase was built for, scripted end to end with real services: research with nothing to prove by a command,
//! continuing from where the work stopped, and investigating a failure. What a person sees at each step is read from the record.

mod common;

use std::time::{Duration, Instant};

use common::*;
use ranzip_core::{ExecutionEngine, RoundState, TenantId, WorkKind, WorkStatus};
use ranzip_sim::Turn;
use serde_json::json;

#[tokio::test]
async fn research_with_no_repository_is_handed_over_without_a_command_and_can_be_continued_from_where_it_stopped() {
    let w = world(vec![
        Turn::call(
            "work.deliver",
            json!({"summary": "Recommend the first library: it is the smallest and the best kept.", "evidence": []}),
        ),
        Turn::Say("Handed over.".into()),
        Turn::Hang,
    ])
    .await;
    let mut request = request(&w);
    request.kind = WorkKind::Research;
    request.repository = None;
    request.title = "Compare queue libraries".into();
    let work = w.service.create(request).await.unwrap();
    assert!(work.workspace.is_none(), "research needs no copy");
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    let handed = done.deliverable.as_ref().unwrap();
    assert!(handed.evidence.is_empty() && handed.tip.is_none(), "{handed:?}");

    // "Continue from where we stopped": a new round starts with the record, and what was handed over is not this round's deliverable.
    let again = w.service.resume(work.id).await.unwrap();
    assert_eq!((again.status, again.rounds.len()), (WorkStatus::Running, 2));
    assert!(again.deliverable.is_none());
    let second = w.engine.get(&TenantId::local(), again.rounds[1].execution.unwrap()).await.unwrap();
    assert!(second.request.prompt.contains("Recommend the first library"), "{}", second.request.prompt);
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn a_failed_round_is_recorded_and_the_next_one_is_told_why_so_it_investigates() {
    let w = world(vec![
        Turn::Fail(ranzip_sim::Failure::Permanent("The provider refused the request: quota.".into())),
        Turn::Hang,
    ])
    .await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let begun = Instant::now();
    let failed = loop {
        w.service.tick().await;
        let now = w.service.get(work.id).await.unwrap();
        if now.rounds.first().is_some_and(|r| r.state == RoundState::Failed) {
            break now;
        }
        assert!(begun.elapsed() < Duration::from_secs(60), "{now:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    };
    assert!(failed.rounds[0].failure.as_deref().unwrap().contains("quota"), "{:?}", failed.rounds[0]);
    // The next round, when the backoff is over, is told what went wrong, so that it investigates instead of repeating.
    let next = w.service.round_request(&failed, 2).await.unwrap();
    assert!(next.request.prompt.contains("quota"), "{}", next.request.prompt);
    w.service.stop(work.id).await.unwrap();
}
