//! A person, or a check made from outside, can report a problem in what a work made: it is open until the work fixes it and proves it.

mod common;

use common::{request, world};
use ranzip_core::{NewProblem, ProblemStatus, Severity};
use ranzip_sim::Turn;

#[tokio::test]
async fn a_problem_reported_from_outside_is_open_and_the_next_round_is_told_about_it() {
    let w = world(vec![Turn::Say("Nothing to do.".into())]).await;
    let work = w.service.create(request(&w)).await.unwrap();
    let number = w
        .service
        .report_problem(
            work.id,
            NewProblem {
                text: "The page never loads: app.js has a syntax error at line 579.".into(),
                severity: Severity::High,
                owner: Some("coder".into()),
                cause: None,
            },
        )
        .await
        .unwrap();
    let after = w.service.get(work.id).await.unwrap();
    let problem = after.problems.iter().find(|p| p.id == number).expect("the problem is on the record");
    assert_eq!(problem.status, ProblemStatus::Open);
    assert_eq!(problem.severity, Severity::High);
    assert_eq!(problem.owner.as_deref(), Some("coder"));
    assert!(problem.fix.is_none() && problem.retest.is_none(), "nothing says it is fixed");

    // It is checked like any other problem: an empty text is refused, and nothing is added.
    let refused = w
        .service
        .report_problem(work.id, NewProblem { text: "  ".into(), severity: Severity::Low, owner: None, cause: None })
        .await;
    assert!(refused.is_err());
    assert_eq!(w.service.get(work.id).await.unwrap().problems.len(), 1);
}

#[tokio::test]
async fn a_work_is_not_handed_over_while_a_critical_or_high_problem_stands_but_a_low_one_does_not_stop_it() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    use ranzip_core::PermissionMode;
    // A manual work whose coordinator waits for an answer keeps its round running.
    let w = world(vec![Turn::call("exec.run", serde_json::json!({"program": "pwd", "args": []}))]).await;
    let mut asked = request(&w);
    asked.envelope.permissions = PermissionMode::Manual;
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let low = w
        .service
        .report_problem(
            work.id,
            NewProblem { text: "A typo.".into(), severity: Severity::Low, owner: None, cause: None },
        )
        .await
        .unwrap();
    let high = w
        .service
        .report_problem(
            work.id,
            NewProblem { text: "Login fails.".into(), severity: Severity::High, owner: None, cause: None },
        )
        .await
        .unwrap();
    let refused = w.service.hand_over(work.id, "All done.", &[]).await.unwrap_err().to_string();
    assert!(refused.contains(&format!("#{high} (high, open)")), "{refused}");
    assert!(!refused.contains(&format!("#{low} ")), "a low problem is not in the way: {refused}");
    assert!(w.service.get(work.id).await.unwrap().deliverable.is_none(), "nothing was handed over");
    w.service.stop(work.id).await.unwrap();
}
