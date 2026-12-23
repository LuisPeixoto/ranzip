//! A whole piece of work through real services: a copy of a repository, a scripted coordinator that plans, edits, runs a command in the
//! operating system's sandbox and hands over, a service that follows the round to its end, and a branch that reaches the person's
//! repository only when asked (ADR-0092, ADR-0093, ADR-0094).

mod common;

#[cfg(not(windows))]
use std::path::Path;

use common::*;
#[cfg(not(windows))]
use ranzip_core::ExecutionEngine;
#[cfg(not(windows))]
use ranzip_core::HeldWhy;
use ranzip_core::{RoundState, WorkStatus};
use ranzip_sim::Turn;
use serde_json::json;

// A new project: the repository has no commit yet.
#[cfg(not(windows))]
#[tokio::test]
async fn a_piece_of_work_can_start_in_a_new_repository_that_has_no_commit_and_deliver_its_first_commits_as_a_branch() {
    let w = world(the_round_that_works()).await;
    let fresh = w.original.parent().unwrap().join("fresh");
    std::fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "--quiet", "--initial-branch=main"]);
    let mut asked = request(&w);
    asked.repository = Some(fresh.clone());
    let work = w.service.create(asked).await.unwrap();
    let space = work.workspace.clone().unwrap();
    assert!(Path::new(&space.copy).join(".git").exists(), "the copy is made");
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    let deliverable = done.deliverable.as_ref().unwrap();
    assert_eq!((deliverable.files_changed, deliverable.added), (1, 1));
    assert_eq!(w.service.deliver_branch(work.id).await.unwrap(), space.branch);
    assert_eq!(git(&fresh, &["rev-parse", &space.branch]).len(), 40);
    assert!(!fresh.join("src/two.rs").exists(), "the person's folder is as it was");
}

// Windows cannot hold a command in its sandbox, so there it asks: the test after this one.
#[cfg(not(windows))]
#[tokio::test]
async fn a_piece_of_work_is_done_in_a_round_and_its_proof_is_read_from_the_record_of_the_runs() {
    let w = world(the_round_that_works()).await;
    let work = w.service.create(request(&w)).await.unwrap();
    assert_eq!(work.status, WorkStatus::Planned);
    let space = work.workspace.clone().unwrap();
    assert!(Path::new(&space.copy).join("src/lib.rs").exists(), "the copy is made");
    assert!(space.branch.starts_with("ranzip/work-add-two-"));
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;

    // What the platform recorded, not what the model said.
    let proof = &done.deliverable.as_ref().unwrap().evidence;
    assert_eq!(proof.len(), 1);
    assert_eq!(
        (proof[0].command.clone(), proof[0].exit_code),
        (vec!["echo".to_string(), "it".into(), "runs".into()], 0)
    );
    let deliverable = done.deliverable.as_ref().unwrap();
    assert_eq!((deliverable.files_changed, deliverable.added), (1, 1));
    assert!(deliverable.tip.as_deref().is_some_and(|t| t.len() == 40));
    assert_eq!(done.activities.len(), 1);
    assert_eq!((done.rounds.len(), done.rounds[0].state, done.rounds[0].progress), (1, RoundState::Done, true));
    assert!(done.rounds[0].summary.as_deref().unwrap().contains("src/two.rs"));
    // The copy has the change committed on the work's branch; the person's repository has nothing of it yet.
    assert_eq!(
        std::fs::read_to_string(Path::new(&space.copy).join("src/two.rs")).unwrap(),
        "pub fn two() -> u32 { 2 }\n"
    );
    assert_eq!(git(Path::new(&space.copy), &["log", "-1", "--format=%an|%s"]), "Ranzip|Round 1: Add two");
    assert_eq!(git(&w.original, &["branch", "--format=%(refname:short)"]), "main");
    assert!(!w.original.join("src/two.rs").exists());
    // The journal tells it.
    let kinds: Vec<_> = w.service.events(work.id, 0, 100).await.unwrap().into_iter().map(|e| e.kind).collect();
    use ranzip_core::WorkEventKind as K;
    for wanted in [K::Created, K::CopyMade, K::RoundStarted, K::Activities, K::Delivered, K::RoundEnded, K::Done] {
        assert!(kinds.contains(&wanted), "{wanted:?} in {kinds:?}");
    }
    // The branch reaches the repository only when asked, and as a new branch.
    assert_eq!(w.service.deliver_branch(work.id).await.unwrap(), space.branch, "a person is told the branch's name");
    let tip = git(&w.original, &["rev-parse", &space.branch]);
    assert_eq!(git(&w.original, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert!(!w.original.join("src/two.rs").exists(), "the person's files are as they were");
    let kept = w.service.get(work.id).await.unwrap();
    assert!(kept.deliverable.unwrap().delivered_at.is_some());
    assert_eq!(kept.delivered.as_deref(), Some(tip.as_str()), "what a later hand-over may move on from");
    assert!(w.service.deliver_branch(work.id).await.is_err(), "not twice");
}

// The one thing that changes the person's repository is the branch delivery adds, and a person can take exactly that back.
#[cfg(not(windows))]
#[tokio::test]
async fn a_delivery_is_taken_back_by_a_person_only_while_the_branch_is_what_was_delivered() {
    let w = world(the_round_that_works()).await;
    let work = w.service.create(request(&w)).await.unwrap();
    let space = work.workspace.clone().unwrap();
    w.service.start_round(work.id).await.unwrap();
    until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    // Nothing delivered, nothing to take back; and an agent's name is not a person's.
    let none = w.service.undo_delivery(work.id, "Luis").await.unwrap_err().to_string();
    assert!(none.contains("nothing to take back"), "{none}");
    w.service.deliver_branch(work.id).await.unwrap();
    let tip = git(&w.original, &["rev-parse", &space.branch]);
    assert!(w.service.undo_delivery(work.id, "agent:coordinator@x").await.is_err());
    assert!(w.service.undo_delivery(work.id, "  ").await.is_err());
    assert_eq!(git(&w.original, &["rev-parse", &space.branch]), tip, "still there");

    // The person went on from the branch: it is theirs now, and kept.
    git(&w.original, &["checkout", "--quiet", &space.branch]);
    std::fs::write(w.original.join("mine.txt"), "mine\n").unwrap();
    git(&w.original, &["add", "mine.txt"]);
    git(&w.original, &["commit", "--quiet", "-m", "Mine"]);
    git(&w.original, &["checkout", "--quiet", "main"]);
    let moved = w.service.undo_delivery(work.id, "Luis").await.unwrap_err().to_string();
    assert!(moved.contains("has moved since it was delivered"), "{moved}");
    assert!(
        w.service.get(work.id).await.unwrap().deliverable.unwrap().delivered_at.is_some(),
        "the record still says delivered"
    );
    git(&w.original, &["branch", "-f", &space.branch, &tip]);

    // Taken back, the repository has what it had, the work still has its copy, and it can be delivered again.
    let branch = w.service.undo_delivery(work.id, "Luis").await.unwrap();
    assert_eq!(branch, space.branch);
    assert_eq!(git(&w.original, &["branch", "--format=%(refname:short)"]), "main");
    let back = w.service.get(work.id).await.unwrap();
    assert!(back.deliverable.unwrap().delivered_at.is_none() && back.delivered.is_none());
    w.service.deliver_branch(work.id).await.unwrap();
    assert_eq!(git(&w.original, &["rev-parse", &space.branch]), tip);
    // The person removed the branch by hand: taking it back is still answered, and the record stops saying "delivered".
    git(&w.original, &["branch", "--quiet", "-D", &space.branch]);
    let gone = w.service.undo_delivery(work.id, "Luis").await.expect("a branch that is already gone is taken back");
    assert_eq!(gone, space.branch);
    assert!(w.service.get(work.id).await.unwrap().deliverable.unwrap().delivered_at.is_none());
    assert!(w.service.undo_delivery(work.id, &"x".repeat(129)).await.is_err(), "who is bounded like everywhere else");
    w.service.deliver_branch(work.id).await.unwrap();
    assert_eq!(git(&w.original, &["rev-parse", &space.branch]), tip);
    let journal: Vec<String> = w.service.events(work.id, 0, 100).await.unwrap().into_iter().map(|e| e.text).collect();
    assert!(journal.iter().any(|t| t.contains("Luis took the branch") && t.contains("back out")), "{journal:?}");
}

#[cfg(windows)]
#[tokio::test]
#[ignore = "known gap: on Windows the envelope covers the command but the sandbox refuses to run it (ADR-0104), so the round fails instead of asking; the premise of this test is out of date"]
async fn on_windows_a_command_waits_for_a_person_even_inside_the_envelope() {
    use ranzip_core::{ExecutionEngine, ExecutionState};

    let w = world(the_round_that_works()).await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let started = std::time::Instant::now();
    loop {
        w.service.tick().await;
        let now = w.service.get(work.id).await.unwrap();
        let run = w.engine.get(&now.tenant, now.rounds[0].execution.unwrap()).await.unwrap();
        if run.state == ExecutionState::WaitingForApproval {
            assert_eq!(now.status, WorkStatus::Running);
            assert!(now.deliverable.is_none());
            break;
        }
        assert!(!run.state.is_terminal(), "the round ended without asking: {:?}", run.state);
        assert!(started.elapsed() < std::time::Duration::from_secs(60), "nothing asked: {:?}", run.state);
        tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    }
}

#[tokio::test]
async fn a_deliverable_that_names_a_call_that_is_not_a_command_of_this_round_is_refused_and_the_work_goes_on_asking() {
    let w = world(vec![
        Turn::call("work.deliver", json!({"summary": "Done, trust me.", "evidence": ["call_9_9"]})),
        Turn::call("work.deliver", json!({"summary": "Done, with no proof.", "evidence": []})),
        Turn::Say("I could not hand it over.".into()),
    ])
    .await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let after = until(&w.service, work.id, |x| x.rounds.first().is_some_and(|r| r.state != RoundState::Running)).await;
    assert!(after.deliverable.is_none(), "nothing was accepted: {:#?}", after.deliverable);
    let said = w.service.get(work.id).await.unwrap();
    assert_ne!(said.status, WorkStatus::Done);
}

#[cfg(not(windows))] // Its proof is a command, which the sandbox refuses there (ADR-0104).
#[tokio::test]
async fn a_work_that_holds_test_accounts_is_neither_handed_over_nor_delivered_until_a_person_accepts_the_file() {
    let users = r#"[{"email":"ana@example.com","password":"Test-1234"}]"#;
    let deliver = |call: &str| Turn::call("work.deliver", json!({"summary": "Done.", "evidence": [call]}));
    let w = world(vec![
        Turn::call("workspace.write", json!({"path": "src/users.json", "content": users})),
        Turn::call("exec.run", json!({"program": "echo", "args": ["it", "runs"]})),
        deliver("call_2_0"),
        Turn::call("work.ask", json!({"question": "Keep the account?", "options": ["yes", "no"]})),
        Turn::Say("Asked.".into()),
        Turn::call("exec.run", json!({"program": "echo", "args": ["it", "runs"]})),
        deliver("call_1_0"),
        Turn::Say("Handed over.".into()),
    ])
    .await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let work = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    assert!(work.deliverable.is_none(), "handed over with a test account");
    assert_eq!(work.held_back.len(), 1, "{:?}", work.held_back);
    assert_eq!((work.held_back[0].path.as_str(), work.held_back[0].why), ("src/users.json", HeldWhy::Account));
    assert!(w.service.accept_held_file(work.id, "src/users.json", "agent:coder").await.is_err());

    w.service.accept_held_file(work.id, "src/users.json", "Luis").await.unwrap();
    let decision = work.open_decisions()[0].id;
    let hash = work.open_decisions()[0].hash.clone();
    w.service.answer(work.id, decision, &hash, "yes", "Luis", false).await.unwrap();
    let work = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    w.service.deliver_branch(work.id).await.unwrap();
}

/// #177: the program stops while a command of a contained round is running. The next one takes the round up, puts no question to
/// anybody, tells the agent the command was cut short, and the work is finished.
#[cfg(not(windows))]
#[tokio::test]
async fn a_contained_round_cut_short_in_a_command_is_taken_up_and_finished_without_asking() {
    let w = world(vec![Turn::call("exec.run", json!({"program": "sleep", "args": ["30"]}))]).await;
    let mut asked = request(&w);
    asked.envelope.permissions = ranzip_core::PermissionMode::Contained;
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let running = until(&w.service, work.id, |x| x.running_round().is_some_and(|r| r.execution.is_some())).await;
    let run = running.running_round().unwrap().execution.unwrap();
    let started = std::time::Instant::now();
    while w.engine.get(&ranzip_core::TenantId::local(), run).await.unwrap().state
        != ranzip_core::ExecutionState::WaitingForTool
    {
        assert!(started.elapsed() < std::time::Duration::from_secs(20), "the command never started");
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
    }

    // The new program reads the rest of what the model would have said.
    let mut rest = the_round_that_works();
    // The command that was cut took a call of its own, so the proof is the fourth.
    rest[3] =
        Turn::call("work.deliver", json!({"summary": "Added src/two.rs and ran the check.", "evidence": ["call_4_0"]}));
    let w = restarted(w, rest).await;
    w.engine.recover().await.unwrap();
    let done = until(&w.service, work.id, |x| x.status != WorkStatus::Running).await;
    assert_eq!(done.status, WorkStatus::Done, "{done:#?}");
    assert!(w.service.approvals_for_person(work.id).await.unwrap().is_empty());
    assert_eq!(done.rounds.len(), 1, "the round went on: it was not started over");
    let told = w.model.requests().remove(0);
    assert!(told.messages.iter().any(|m| m.content.contains("not known whether it finished")));
}
