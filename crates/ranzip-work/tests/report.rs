//! The report of a piece of work is made from records only, and text that came from a model cannot break its tables.

mod common;

use common::{request, until, world};
use ranzip_core::{Assignment, Timestamp, UsageRow, WorkStatus};
use ranzip_sim::Turn;
use ranzip_work::report::{ReportData, render};
use serde_json::json;

fn row(key: &str, calls: u64, cost: u64) -> UsageRow {
    UsageRow {
        key: key.into(),
        calls,
        input_tokens: calls * 100,
        output_tokens: calls * 10,
        cost_micros: cost,
        approximate: false,
    }
}

#[tokio::test]
async fn the_report_tells_the_goal_the_problems_the_proof_the_cost_and_the_tries_from_the_records() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(vec![
        Turn::call(
            "work.problem",
            json!({"action": "record", "text": "Login | accepts\nany password", "severity": "critical", "owner": "coder"}),
        ),
        Turn::call("work.problem", json!({"action": "record", "text": "Slow list", "severity": "low"})),
        Turn::call("work.problem", json!({"action": "update", "id": 1, "fix": "Compare hashes", "status": "fixed"})),
        Turn::call("exec.run", json!({"program": "echo", "args": ["retest"]})),
        Turn::call("work.problem", json!({"action": "update", "id": 1, "status": "verified", "retest_call": "call_4_0"})),
        Turn::call("work.deliver", json!({"summary": "Fixed the login.", "evidence": ["call_4_0"]})),
        Turn::Say("Done.".into()),
    ])
    .await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    let events = w.service.events(work.id, 0, 200).await.unwrap();

    let attempt = |attempt: u32, outcome: &str, failure: Option<&str>| Assignment {
        child: format!("c{attempt}"),
        parent: "p".into(),
        agent: "coder".into(),
        kind: Some("code".into()),
        complexity: None,
        risk: None,
        class: Some("economy".into()),
        model: Some(format!("go/model-{attempt}")),
        attempt,
        outcome: outcome.into(),
        failure_kind: failure.map(str::to_string),
        escalated_from: (attempt > 1).then(|| "c1".to_string()),
        cost_micros: 1_500_000,
        started_at: Timestamp(1),
        ended_at: Some(Timestamp(2)),
    };
    let report = render(&ReportData {
        work: &done,
        by_agent: vec![row("coder", 3, 2_000_000)],
        by_model: vec![row("go/model-1", 2, 500_000), row("go/model-2", 1, 1_500_000)],
        by_provider: vec![row("go", 3, 2_000_000)],
        assignments: vec![attempt(1, "failed", Some("validation")), attempt(2, "completed", None)],
        events,
    });

    for must in [
        "# Report of the work:",
        "## Goal",
        "## Organisation",
        "## Rounds",
        "## Problems found",
        "2 found (critical 1, high 0, medium 0, low 1); 1 verified by a command that passed after the fix; 1 not closed.",
        "`echo retest` exit 0",
        "## Proof",
        "| `echo retest` | 0 | `call_4_0` |",
        "### By model",
        "| **Total** | **3** | | | **$2.0000** |",
        "2 attempts, 1 of them a second try or later (escalations), 1 ended in a failure.",
        "| coder | code | economy | go/model-2 | 2 | completed |",
        "## Journal",
    ] {
        assert!(report.contains(must), "{must} in:\n{report}");
    }
    // A bar or a line break in what a model wrote cannot start a new column or row.
    assert!(report.contains("Login accepts any password"), "{report}");
    assert!(!report.contains("Login |"), "{report}");
}
