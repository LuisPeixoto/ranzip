//! The reviewer is never the author (ADR-0110): a work built from approved requirements is handed over only with an approving review of
//! the tree being handed over, by an agent that wrote none of it, who read the diff the platform prepared.

mod common;

use common::*;
use ranzip_core::{Envelope, ExecutionEngine, PermissionMode, TenantId, ToolCallStatus, WorkKind, WorkStatus};
use ranzip_sim::Turn;
use ranzip_work::{CreateWork, DesignStart};
use serde_json::json;

const REQUIREMENTS: &str = "# Room bookings\n\n## Users and roles\n\n- Staff book rooms.\n\n## Data\n\n- Rooms, bookings.\n\n\
## Rules\n\n- Two bookings of one room never overlap.\n\n## Requirements\n\n## R1 — Book a room\n\n- R1.1 Staff pick a room and a time.\n\
- R1.2 An overlapping booking is refused with a reason.\n\n## Out of scope\n\n- Payments.\n";
const PLAN: &str =
    "# Plan\n\nBuild the booking list first, then the overlap rule with tests for R1.2, and run the tests.\n";

fn crew_envelope() -> Envelope {
    Envelope {
        max_cost_micros: 5_000_000,
        max_active_minutes: 30,
        max_rounds: 3,
        max_agents: 2,
        agents: vec!["coder".into(), "reviewer".into()],
        access: vec![
            "read:*".into(),
            "write:src/*".into(),
            "write:docs/*".into(),
            "exec:workspace".into(),
            "review:code".into(),
        ],
        disk_mb: 512,
        permissions: PermissionMode::Contained,
        crew: [
            (
                "coder".to_string(),
                vec!["read:*".to_string(), "write:src/*".into(), "exec:workspace".into(), "review:code".into()],
            ),
            ("reviewer".to_string(), vec!["read:*".to_string(), "review:code".into()]),
        ]
        .into(),
        ..Envelope::default()
    }
}

fn write(path: &str, content: &str) -> Turn {
    Turn::call("workspace.write", json!({"path": path, "content": content}))
}

fn delegate(agent: &str, task: &str) -> Turn {
    Turn::call("agents.delegate", json!({"tasks": [{"agent": agent, "task": task}]}))
}

fn build(agent: &str, task: &str, plan_task: &str) -> Turn {
    Turn::call("agents.delegate", json!({"tasks": [{"agent": agent, "task": task, "plan_task": plan_task}]}))
}

fn check(agent: &str, task: &str) -> Turn {
    Turn::call("agents.delegate", json!({"tasks": [{"agent": agent, "task": task, "kind": "review"}]}))
}

fn verdict(kind: &str, findings: serde_json::Value) -> Turn {
    Turn::call("review.verdict", json!({"verdict": kind, "summary": "Read the diff.", "findings": findings}))
}

#[tokio::test(flavor = "multi_thread")]
async fn a_hand_over_needs_an_approving_review_of_this_tree_by_an_agent_that_wrote_none_of_it() {
    if !ranzip_sandbox::confine::enforced().files {
        eprintln!("skipped: this system cannot confine a command, so commands ask (ADR-0104)");
        return;
    }
    let mut turns = vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    // These requirements have one requirement, so the tasks cover only it.
    turns.extend(architecture_round_with(&TASKS.replace(r#","R2.1""#, "")));
    turns.extend([
        Turn::Say("Planned.".into()),
        // The build round.
        build("coder", "Write src/rooms.rs.", "T1"),
        write("src/rooms.rs", "pub fn rooms() -> u32 { 2 }\n"),
        Turn::Say("Written.".into()),
        Turn::call("work.progress", json!({"activities": [{"id": 1, "title": "Keep", "status": "done"}]})),
        build("coder", "Write the server.", "T2"),
        write("src/server.rs", "pub fn serve() {}\n"),
        Turn::Say("Written.".into()),
        Turn::call("work.progress", json!({"activities": [{"id": 2, "title": "Book", "status": "done"}]})),
        Turn::call("exec.run", json!({"program": "echo", "args": ["it", "runs"]})),
        Turn::call("work.prove", json!({"criteria": ["R1.1", "R1.2"], "command": {"program": "ls", "args": ["docs"]}})),
        // No review yet.
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_5_0"]})),
        // The author cannot review its own work.
        check("coder", "Review what was built."),
        Turn::call("review.diff", json!({})),
        verdict("approve", json!([])),
        Turn::Say("Reviewed.".into()),
        // A reviewer that did not read the work gives no verdict on it.
        delegate("reviewer", "Review without reading."),
        verdict("approve", json!([])),
        Turn::Say("Gave it without reading.".into()),
        // Someone who wrote none of it, and read it, can.
        delegate("reviewer", "Review what was built."),
        Turn::call("review.diff", json!({})),
        verdict(
            "approve",
            json!([{"severity": "low", "file": "src/rooms.rs", "line": 1, "text": "Name the constant."}]),
        ),
        Turn::Say("Reviewed.".into()),
        // The tree changes after the review: the review is of an older commit.
        build("coder", "Add what is missing.", "T2"),
        write("src/late.rs", "pub fn late() {}\n"),
        Turn::Say("Added.".into()),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_5_0"]})),
        delegate("reviewer", "Review it again."),
        Turn::call("review.diff", json!({})),
        verdict("approve", json!([])),
        Turn::Say("Reviewed.".into()),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_5_0"]})),
        Turn::Say("Handed over.".into()),
    ]);
    let w = world_design(turns).await;
    let mut asked: CreateWork = request(&w);
    asked.kind = WorkKind::Software;
    asked.design = Some(DesignStart {
        brief: ranzip_core::DesignBrief {
            summary: "A system to book meeting rooms.".into(),
            users: vec!["Staff".into()],
            roles: vec!["Staff book.".into()],
            data: vec!["Rooms and bookings.".into()],
            rules: vec!["No overlapping bookings.".into()],
            out_of_scope: vec!["Payments.".into()],
            interface: false,
        },
        sources: vec![],
        new_repository: false,
        project: None,
    });
    asked.envelope = crew_envelope();
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    let done = until(&w.service, work.id, |x| x.deliverable.is_some() && x.status != WorkStatus::Running).await;

    let tree = w.engine.tree(&TenantId::local(), done.rounds[2].execution.unwrap()).await.unwrap();
    let mut deliveries = Vec::new();
    let mut verdicts = Vec::new();
    let mut diffs = Vec::new();
    for run in &tree {
        let who = run.agent.as_ref().map_or("coordinator".to_string(), |a| a.slug.to_string());
        let detail = w.engine.detail(&TenantId::local(), run.id).await.unwrap();
        for call in detail.tool_calls {
            match call.tool.as_str() {
                "work.deliver" => deliveries.push((call.status, call.error.unwrap_or_default())),
                "review.verdict" => verdicts.push((who.clone(), call.status, call.error.unwrap_or_default())),
                "review.diff" => diffs.push((who.clone(), call.status, call.result)),
                _ => {}
            }
        }
    }
    assert_eq!(deliveries.len(), 3, "{deliveries:?}");
    assert_eq!(deliveries[0].0, ToolCallStatus::Failed);
    assert!(deliveries[0].1.contains("without a review") && deliveries[0].1.contains("nobody"), "{}", deliveries[0].1);
    assert_eq!(deliveries[1].0, ToolCallStatus::Failed);
    assert!(deliveries[1].1.contains("older commit"), "{}", deliveries[1].1);
    assert_eq!(deliveries[2].0, ToolCallStatus::Succeeded, "{}", deliveries[2].1);

    let coder = verdicts.iter().find(|(who, ..)| who == "coder").expect("the coder tried to give a verdict");
    assert_eq!(coder.1, ToolCallStatus::Failed);
    assert!(coder.2.contains("wrote part of this work"), "{}", coder.2);
    let unread = verdicts.iter().find(|(who, ..)| who == "reviewer").expect("the reviewer tried before reading");
    assert_eq!(unread.1, ToolCallStatus::Failed);
    assert!(unread.2.contains("Read the work first"), "{}", unread.2);
    let coder_diff = diffs.iter().find(|(who, ..)| who == "coder").unwrap();
    assert_eq!(coder_diff.1, ToolCallStatus::Failed, "an author is not shown the diff to review either");
    let reviewer_diff = diffs.iter().find(|(who, ..)| who == "reviewer").unwrap();
    let shown = reviewer_diff.2.clone().unwrap();
    assert!(shown["diff"].as_str().unwrap().contains("src/rooms.rs"), "{shown}");
    assert!(shown["files"].as_array().unwrap().iter().any(|f| f["path"] == "src/rooms.rs"));

    // Only the reviewer's reviews are kept, the last of them on the commit that was handed over, and what it found became a problem.
    assert!(done.reviews.iter().all(|r| r.reviewer == "reviewer"), "{:?}", done.reviews);
    let tip = done.deliverable.as_ref().unwrap().tip.clone().unwrap();
    assert!(done.reviews.iter().any(|r| r.tree == tip && r.approved));
    assert!(
        done.problems.iter().any(|p| p.text.contains("Review by reviewer (src/rooms.rs:1)")),
        "{:?}",
        done.problems
    );
}
