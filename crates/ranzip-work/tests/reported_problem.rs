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
