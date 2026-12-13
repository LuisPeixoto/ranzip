//! Proof at hand-over (ADR-0109): a work built from approved requirements is handed over only when each acceptance criterion has a proof
//! that held on the tree being handed over. Commands stand in for the walks through a browser here; those run against a real browser in
//! the tests of the browser crate.

mod common;

use common::*;
use ranzip_core::{DesignBrief, ExecutionEngine, TenantId, ToolCallStatus, Work, WorkStage, WorkStatus};
use ranzip_sim::Turn;
use ranzip_work::{CreateWork, DesignStart};
use serde_json::json;

const REQUIREMENTS: &str = "# Room bookings\n\n## Users and roles\n\n- Staff book rooms; an admin manages them.\n\n## Data\n\n- Rooms, bookings.\n\n\
## Rules\n\n- Two bookings of one room never overlap.\n\n## Requirements\n\n## R1 — Book a room\n\n- R1.1 Staff pick a room and a time.\n\
- R1.2 An overlapping booking is refused with a reason.\n\n## R2 — Manage rooms\n\n- R2.1 The admin adds and removes rooms.\n\n\
## Out of scope\n\n- Payments.\n";
const PLAN: &str = "# Plan\n\nBuild the booking list first, then the overlap rule with tests for R1.2, then the room admin screens, and run the tests.\n";

fn request_without_screens(w: &World) -> CreateWork {
    let mut asked = request(w);
    asked.design = Some(DesignStart {
        brief: DesignBrief {
            summary: "A system to book meeting rooms.".into(),
            users: vec!["Staff".into()],
            roles: vec!["Staff book, the admin manages rooms.".into()],
            data: vec!["Rooms and bookings.".into()],
            rules: vec!["No overlapping bookings.".into()],
            out_of_scope: vec!["Payments.".into()],
            interface: false,
        },
        sources: vec![],
        new_repository: false,
    });
    asked
}

fn write(path: &str, content: &str) -> Turn {
    Turn::call("workspace.write", json!({"path": path, "content": content}))
}

fn prove(criteria: &[&str], args: &[&str]) -> Turn {
    Turn::call("work.prove", json!({"criteria": criteria, "command": {"program": "ls", "args": args}}))
}

async fn statuses(w: &World, work: &Work, round: usize, tool: &str) -> Vec<ToolCallStatus> {
    let execution = work.rounds[round].execution.unwrap();
    let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
    detail.tool_calls.iter().filter(|c| c.tool == tool).map(|c| c.status).collect()
}

#[tokio::test]
async fn a_work_with_approved_requirements_is_handed_over_only_when_every_criterion_has_a_proof_that_holds() {
    if !ranzip_sandbox::confine::enforced().files {
        eprintln!("skipped: this system cannot confine a command, so commands ask and are no proof (ADR-0104)");
        return;
    }
    let mut turns = vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    turns.extend([
        write("src/rooms.rs", "pub fn rooms() -> u32 { 2 }\n"),
        Turn::call("exec.run", json!({"program": "echo", "args": ["it", "runs"]})),
        // No proof at all.
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_2_0"]})),
        // A proof that does not hold: the folder is not there.
        prove(&["R1.1", "R1.2"], &["no-such-folder"]),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_2_0"]})),
        // A proof that holds for two criteria, and the third has none.
        prove(&["R1.1", "R1.2"], &["docs"]),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_2_0"]})),
        // The criteria the requirements do not have are refused, and a program that proves nothing is too.
        Turn::call("work.prove", json!({"criteria": ["R9.9"], "command": {"program": "ls", "args": ["docs"]}})),
        Turn::call("work.prove", json!({"criteria": ["R2.1"], "command": {"program": "echo", "args": ["ok"]}})),
        prove(&["R2.1"], &["docs"]),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_2_0"]})),
        Turn::Say("Handed over.".into()),
    ]);
    let w = world(turns).await;
    let work = w.service.create(request_without_screens(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    assert_eq!(waiting.stage, WorkStage::AwaitingApproval);
    // Nothing to prove yet: the person has not approved the build.
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    let done = until(&w.service, work.id, |x| x.deliverable.is_some() && x.status != WorkStatus::Running).await;

    let deliveries = statuses(&w, &done, 1, "work.deliver").await;
    assert_eq!(
        deliveries,
        [ToolCallStatus::Failed, ToolCallStatus::Failed, ToolCallStatus::Failed, ToolCallStatus::Succeeded],
        "no proof, a failing proof, a missing criterion, then everything proved"
    );
    let proves = statuses(&w, &done, 1, "work.prove").await;
    assert_eq!(proves.len(), 5);
    assert_eq!(
        proves.iter().filter(|s| **s == ToolCallStatus::Failed).count(),
        2,
        "a criterion that is not in the requirements and a command that proves nothing are refused"
    );
    let view = w.service.proofs_view(work.id).await.unwrap();
    assert!(view.required);
    let states: Vec<(&str, &str)> = view.criteria.iter().map(|c| (c.criterion.as_str(), c.status)).collect();
    assert_eq!(states, [("R1.1", "proved"), ("R1.2", "proved"), ("R2.1", "proved")]);
    // The deliverable is on the commit the proofs ran on.
    assert!(done.proofs.iter().all(|p| p.last.as_ref().is_some_and(|r| r.passed)));
    let tip = done.proofs[0].last.as_ref().unwrap().tree.clone();
    assert!(!tip.is_empty());
}

#[tokio::test]
async fn a_criterion_no_machine_can_prove_is_accepted_by_a_person_by_name_and_never_by_an_agent() {
    let w = world(vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
        prove(&["R1.1", "R1.2"], &["docs"]),
        Turn::Hang,
    ])
    .await;
    let work = w.service.create(request_without_screens(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    until(&w.service, work.id, |x| !x.proofs.is_empty()).await;
    assert!(w.service.accept_criterion(work.id, "R2.1", "agent:coder").await.is_err(), "an agent is not a person");
    assert!(w.service.accept_criterion(work.id, "R2.1", " ").await.is_err());
    assert!(w.service.accept_criterion(work.id, "R7.1", "Luis").await.is_err(), "not a criterion of the requirements");
    w.service.accept_criterion(work.id, "R2.1", "Luis").await.unwrap();
    let view = w.service.proofs_view(work.id).await.unwrap();
    let r21 = view.criteria.iter().find(|c| c.criterion == "R2.1").unwrap();
    assert_eq!((r21.status, r21.accepted_by.as_deref()), ("accepted", Some("Luis")));
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn a_work_that_was_not_approved_with_requirements_keeps_the_old_rule_and_has_no_proofs_to_ask_for() {
    if !ranzip_sandbox::confine::enforced().files {
        eprintln!("skipped: this system cannot confine a command, so commands ask and are no proof (ADR-0104)");
        return;
    }
    let w = world(the_round_that_works()).await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.deliverable.is_some() && x.status != WorkStatus::Running).await;
    assert!(done.deliverable.is_some());
    assert!(!w.service.proofs_view(work.id).await.unwrap().required);
}

fn server(body: &str) -> String {
    format!(
        "const http = require('http');\nhttp.createServer((req, res) => {{ res.setHeader('content-type', 'text/html'); res.end(`{body}`); }}).listen(Number(process.env.PORT), process.env.HOST);\n"
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn a_broken_interface_stops_the_hand_over_and_the_fixed_one_goes_through() {
    if !ranzip_sandbox::confine::enforced().loopback
        || ranzip_browser::find_chrome().is_none()
        || ranzip_sandbox::confine::find_program("node", None).is_none()
    {
        eprintln!("skipped: this system cannot run a browser confined to one port, or has no browser or no node");
        return;
    }
    let walk = |expect: &str| {
        Turn::call(
            "work.prove",
            json!({"criteria": ["R1.1", "R1.2", "R2.1"], "browser": {
                "app": {"program": "node", "args": ["src/server.js"]}, "path": "/", "expect": [expect]}}),
        )
    };
    let broken =
        server("<!doctype html><title>Rooms</title><h1>Rooms</h1><script>throw new Error('rooms are broken')</script>");
    let fixed = server("<!doctype html><title>Rooms</title><h1>Rooms</h1><button>Book</button>");
    let w = world(vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
        write("src/server.js", &broken),
        Turn::call("exec.run", json!({"program": "echo", "args": ["it", "runs"]})),
        walk("Rooms"),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_2_0"]})),
        write("src/server.js", &fixed),
        walk("Rooms"),
        Turn::call("work.deliver", json!({"summary": "Done.", "evidence": ["call_2_0"]})),
        Turn::Say("Handed over.".into()),
    ])
    .await;
    let mut asked = request_without_screens(&w);
    asked.envelope.access.push(ranzip_core::BROWSER_ACCESS.into());
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    let done = until(&w.service, work.id, |x| x.deliverable.is_some() && x.status != WorkStatus::Running).await;
    let execution = done.rounds[1].execution.unwrap();
    let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
    let proves: Vec<_> = detail.tool_calls.iter().filter(|c| c.tool == "work.prove").collect();
    let first = proves[0].result.as_ref().unwrap();
    assert_eq!(first["passed"], false, "{first}");
    assert!(first["detail"].to_string().contains("rooms are broken"), "{first}");
    let deliveries: Vec<_> = detail.tool_calls.iter().filter(|c| c.tool == "work.deliver").map(|c| c.status).collect();
    assert_eq!(deliveries, [ToolCallStatus::Failed, ToolCallStatus::Succeeded]);
    let refusal = detail.tool_calls.iter().find(|c| c.tool == "work.deliver").unwrap().error.clone().unwrap();
    assert!(refusal.contains("BROKEN") && refusal.contains("rooms are broken"), "{refusal}");
    // The picture of the page the proof saw is kept for the person.
    let kept = done.proofs[0].last.as_ref().unwrap();
    assert!(kept.passed && !kept.images.is_empty());
    assert!(w.service.proof_picture(work.id, &kept.images[0].hash).unwrap().len() > 500);
    assert!(w.service.proof_picture(work.id, "../../etc/passwd").is_err());
    ranzip_browser::stop_under(&w.service.workspace_dir(&done)).await;
}

#[tokio::test]
async fn a_page_is_not_a_proof_in_a_work_that_was_not_given_the_browser() {
    let w = world(vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
        Turn::call(
            "work.prove",
            json!({"criteria": ["R1.1"], "browser": {
                "app": {"program": "node", "args": ["src/server.js"]}, "path": "/", "expect": ["Rooms"]}}),
        ),
        Turn::Hang,
    ])
    .await;
    let work = w.service.create(request_without_screens(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    let done = until(&w.service, work.id, |x| {
        x.rounds.get(1).and_then(|r| r.execution).is_some() && x.status == WorkStatus::Running
    })
    .await;
    let execution = done.rounds[1].execution.unwrap();
    let call = loop {
        let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
        // Only an ending counts: a call is also seen as asked and as running before it.
        let ended = [ToolCallStatus::Succeeded, ToolCallStatus::Failed, ToolCallStatus::Denied];
        if let Some(call) = detail.tool_calls.into_iter().find(|c| c.tool == "work.prove" && ended.contains(&c.status))
        {
            break call;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    assert_eq!(call.status, ToolCallStatus::Failed);
    assert!(call.error.clone().unwrap_or_default().contains("exec:browser"), "{:?}", call.error);
    assert!(w.service.get(work.id).await.unwrap().proofs.is_empty(), "nothing was recorded or run");
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn the_proofs_follow_the_requirements_the_person_approved_not_what_the_copy_says_now() {
    let w = world(vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
        Turn::Hang,
    ])
    .await;
    let work = w.service.create(request_without_screens(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    let done = until(&w.service, work.id, |x| x.rounds.len() == 2).await;
    // Whatever way the team's hands reach the copy, the requirements are rewritten after approval, to need less proof.
    let copy = std::path::PathBuf::from(&done.workspace.as_ref().unwrap().copy).join("docs/requirements.md");
    std::fs::write(&copy, "# Nothing to prove\n").unwrap();
    let refusal = w.service.proofs_view(done.id).await.expect_err("changed requirements are refused");
    assert!(refusal.to_string().contains("no longer what the person approved"), "{refusal}");
    let accept =
        w.service.accept_criterion(done.id, "R1.1", "Luis").await.expect_err("nor is anything accepted against them");
    assert!(accept.to_string().contains("no longer what the person approved"), "{accept}");
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn an_approved_screen_no_comparison_can_settle_is_accepted_by_a_person_by_its_name() {
    if !ranzip_browser::available() {
        eprintln!("skipped: no browser can be run here confined to one port, so screens are not compared");
        return;
    }
    let screen = "<!doctype html><title>Rooms</title><h1>Rooms</h1><a href=\"index.html\">A note to the reader</a>";
    let index = "| Requirement | Screens |\n|---|---|\n| R1 | index.html |\n| R2 | index.html |\n";
    let w = world(vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
        write("docs/screens/index.html", screen),
        write("docs/screens/index.md", index),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Drawn.".into()),
        Turn::Hang,
    ])
    .await;
    let mut asked = request_without_screens(&w);
    asked.design.as_mut().unwrap().brief.interface = true;
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    // Waiting for the person, not only at the stage: the round that reached it may still be going.
    let waiting =
        until(&w.service, work.id, |x| x.stage == WorkStage::AwaitingApproval && x.status == WorkStatus::WaitingYou)
            .await;
    let hash = waiting.review.clone().unwrap().hash;
    w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    assert!(w.service.accept_criterion(work.id, "other.html", "Luis").await.is_err(), "not an approved screen");
    assert!(
        w.service.accept_criterion(work.id, "index.html", "agent:coder").await.is_err(),
        "an agent is not a person"
    );
    w.service.accept_criterion(work.id, "index.html", "Luis").await.unwrap();
    let view = w.service.proofs_view(work.id).await.unwrap();
    let drawn = view.screens.iter().find(|s| s.screen == "index.html").unwrap();
    assert_eq!((drawn.status, drawn.accepted_by.as_deref()), ("accepted", Some("Luis")));
    // The team asking to prove it is told it was accepted, and nothing is run or changed.
    let app = ranzip_core::AppSpec { program: "node".into(), args: vec![], cwd: None, ready_seconds: None };
    let told = w.service.prove_screen(work.id, "index.html".into(), app, "/".into(), None, vec![]).await.unwrap();
    assert_eq!(told["accepted_by"], "Luis", "{told}");
    assert!(w.service.get(work.id).await.unwrap().screen_proofs.is_empty());
    w.service.stop(work.id).await.unwrap();
}
