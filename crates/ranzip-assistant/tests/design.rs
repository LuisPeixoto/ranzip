//! A new system asked of the assistant begins with an interview and its requirements and screens (ADR-0105): `design_work` is refused
//! until the interview found everything, approving it starts the design under its own envelope, and `start_work` on a folder with
//! nothing in it is sent to `design_work` unless the person said it is a small change.

mod common;

use std::path::Path;
use std::process::Command;

use common::{AGENT, World, world};
use ranzip_assistant::executor::Executor;
use ranzip_core::plan::{Decision, Plan, PlanDraft, PlanStatus, StepStatus};
use ranzip_core::{ConversationId, ExecutionId, WorkStage};
use ranzip_sim::Turn;
use ranzip_work::WorkSettings;
use serde_json::{Value, json};

fn git(dir: &Path, args: &[&str]) {
    let out = Command::new("git").args(args).current_dir(dir).output().expect("git is installed");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
}

fn base(w: &World) -> std::path::PathBuf {
    std::fs::canonicalize(w._dir.path()).unwrap()
}

/// A repository with nothing committed: a new system.
fn empty_repository(w: &World) -> String {
    let dir = base(w).join("empty-project");
    if !dir.join(".git").exists() {
        std::fs::create_dir_all(&dir).unwrap();
        git(&dir, &["init", "--quiet", "--initial-branch=main"]);
    }
    dir.to_string_lossy().to_string()
}

fn envelope() -> Value {
    json!({"max_cost_micros": 5_000_000, "max_active_minutes": 30, "max_rounds": 4, "max_agents": 2, "agents": ["writer"],
        "access": ["read:*", "write:src/*", "exec:workspace"], "commands": [["echo"]], "hosts": [], "disk_mb": 512})
}

/// What a system is proposed with: an agent that builds and another that reviews (ADR-0110).
fn reviewed_envelope() -> Value {
    let mut e = envelope();
    e["agents"] = json!(["writer", "code-reviewer"]);
    e["access"] = json!(["read:*", "write:src/*", "exec:workspace", "review:code"]);
    e
}

fn brief() -> Value {
    json!({"summary": "A system to book meeting rooms.", "users": ["Staff"], "roles": ["Staff book; the admin manages rooms."],
        "data": ["Rooms, bookings."], "rules": ["No overlapping bookings."], "out_of_scope": ["Payments."], "interface": true})
}

fn design(repository: &str, new_repository: bool) -> Value {
    json!({"op": "design_work", "brief": brief(), "title": "Room bookings", "goal": "Build the room booking system.",
        "criteria": ["the tests pass"], "kind": "software", "repository": repository, "new_repository": new_repository,
        "envelope": reviewed_envelope()})
}

async fn world_for_design() -> World {
    let w = world(vec![Turn::Hang, Turn::Hang, Turn::Hang]).await;
    w.hub.import_agent(AGENT, None, None, false).await.unwrap();
    w.platform.work.set_settings(WorkSettings { model: Some("demo".into()), max_iterations: 20 });
    w
}

async fn propose(w: &World, steps: &[Value]) -> Result<Plan, String> {
    let steps: Vec<Value> = steps.iter().map(|op| json!({"operation": op})).collect();
    let draft: PlanDraft = serde_json::from_value(json!({"title": "A plan", "steps": steps})).unwrap();
    w.platform
        .propose(ConversationId::new("chat").unwrap(), ExecutionId::new(), "demo", draft)
        .await
        .map(|proposed| proposed.plan)
        .map_err(|e| e.to_string())
}

async fn approved(executor: &Executor, plan: &Plan) -> Plan {
    let yes = Decision { approve: true, hash: plan.hash.clone(), by: "you".into(), automatic: false };
    executor.decide(plan.id, &yes).await.unwrap();
    executor.apply(plan.id).await.unwrap()
}

#[tokio::test]
async fn approving_the_summary_starts_the_requirements_with_the_ready_made_agents_and_no_build_envelope_in_force() {
    let w = world_for_design().await;
    let plan = propose(&w, &[design(&empty_repository(&w), false)]).await.unwrap();
    assert!(
        plan.steps[0].sensitivity.is_empty(),
        "the summary is confirmed by the plan: {:?}",
        plan.steps[0].sensitivity
    );
    let done = approved(&w.executor(), &plan).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    let work = w.platform.work.get(done.steps[0].result.clone().unwrap().parse().unwrap()).await.unwrap();
    assert_eq!(work.stage, WorkStage::Requirements);
    assert!(work.envelope.commands.is_empty() && work.envelope.access.iter().all(|a| !a.starts_with("exec:")));
    assert_eq!(work.build.as_ref().unwrap().envelope.commands, vec![vec!["echo".to_string()]]);
    assert_eq!(work.brief.as_ref().unwrap().out_of_scope, vec!["Payments.".to_string()]);
    let cards = w.hub.agent_cards(false).await.unwrap();
    for agent in ["requirements-analyst", "ux-designer"] {
        assert!(cards.iter().any(|c| c.slug == agent), "{agent} was installed");
    }
    assert!(work.running_round().is_some());
    w.platform.work.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn the_interview_is_not_finished_while_a_part_of_the_brief_is_missing() {
    let w = world_for_design().await;
    for part in ["users", "roles", "data", "rules", "out_of_scope"] {
        let mut step = design(&empty_repository(&w), false);
        step["brief"][part] = json!([]);
        let said = propose(&w, &[step]).await.unwrap_err();
        assert!(said.contains("interview is not finished"), "{part}: {said}");
    }
    let mut blank = design(&empty_repository(&w), false);
    blank["brief"]["summary"] = json!("  ");
    assert!(propose(&w, &[blank]).await.is_err());
}

#[tokio::test]
async fn start_work_on_a_folder_with_nothing_committed_is_sent_to_design_unless_the_person_said_it_is_small() {
    let w = world_for_design().await;
    let folder = empty_repository(&w);
    let start = json!({"op": "start_work", "title": "Bookings", "goal": "Build it.", "kind": "software",
        "repository": folder, "envelope": envelope()});
    let said = propose(&w, std::slice::from_ref(&start)).await.unwrap_err();
    assert!(said.contains("design_work"), "{said}");
    let mut small = start;
    small["skip_design"] = json!(true);
    let plan = propose(&w, &[small]).await.unwrap();
    assert_eq!(plan.steps.len(), 1);
}

/// The real run of Phase 24: a model proposed a one-word fix as software with no command, and the work did the fix and could never hand
/// it over. The proposal is refused, with the way out, before the person is asked; the same for the build of a new system.
#[tokio::test]
async fn software_whose_envelope_runs_no_command_is_refused_when_it_is_proposed() {
    let w = world_for_design().await;
    let folder = empty_repository(&w);
    let mut reading = envelope();
    reading["access"] = json!(["read:*", "write:*"]);
    let fix = json!({"op": "start_work", "title": "Fix a typo", "goal": "Fix it.", "kind": "software", "skip_design": true,
        "repository": folder, "envelope": reading});
    let said = propose(&w, std::slice::from_ref(&fix)).await.unwrap_err();
    assert!(said.contains("exec:workspace") && said.contains("kind other"), "{said}");
    let mut notes = fix;
    notes["kind"] = json!("other");
    propose(&w, &[notes]).await.expect("a change that is not software needs no command");
    let mut new_system = design(&empty_repository(&w), false);
    let mut reading_with_a_reviewer = reviewed_envelope();
    reading_with_a_reviewer["access"] = json!(["read:*", "write:*", "review:code"]);
    new_system["envelope"] = reading_with_a_reviewer;
    let said = propose(&w, &[new_system]).await.unwrap_err();
    assert!(said.contains("exec:workspace"), "{said}");
}

#[tokio::test]
async fn a_new_project_is_made_only_where_nothing_is_and_its_folder_becomes_a_repository() {
    let w = world_for_design().await;
    let full = base(&w).join("full");
    std::fs::create_dir_all(&full).unwrap();
    std::fs::write(full.join("mine.txt"), "mine").unwrap();
    let said = propose(&w, &[design(&full.to_string_lossy(), true)]).await.unwrap_err();
    assert!(said.contains("already has files"), "{said}");
    let nowhere = base(&w).join("no/such/parent/app");
    assert!(propose(&w, &[design(&nowhere.to_string_lossy(), true)]).await.is_err());

    let fresh = base(&w).join("bookings");
    let plan = propose(&w, &[design(&fresh.to_string_lossy(), true)]).await.unwrap();
    let done = approved(&w.executor(), &plan).await;
    assert_eq!(done.status, PlanStatus::Done, "{:?}", done.steps);
    assert!(fresh.join(".git").is_dir(), "the new project is a repository");
    assert_eq!(std::fs::read_to_string(full.join("mine.txt")).unwrap(), "mine");
    let work = w.platform.work.get(done.steps[0].result.clone().unwrap().parse().unwrap()).await.unwrap();
    w.platform.work.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn a_source_the_conversation_does_not_have_is_refused_when_the_plan_is_applied() {
    let w = world_for_design().await;
    let mut step = design(&empty_repository(&w), false);
    step["sources"] = json!(["secrets.txt"]);
    let plan = propose(&w, &[step]).await.unwrap();
    let after = approved(&w.executor(), &plan).await;
    assert_eq!(after.steps[0].status, StepStatus::Failed, "{:?}", after.steps);
    assert!(after.steps[0].error.as_deref().unwrap_or_default().contains("was not attached"), "{:?}", after.steps[0]);
}

#[tokio::test]
async fn a_system_is_proposed_with_a_reviewer_that_is_not_the_builder() {
    let w = world_for_design().await;
    let folder = empty_repository(&w);
    let mut alone = design(&folder, false);
    alone["envelope"] = envelope();
    let said = propose(&w, &[alone]).await.unwrap_err();
    assert!(said.contains("review:code") && said.contains("two agents"), "{said}");
    let mut no_right = design(&folder, false);
    no_right["envelope"]["access"] = json!(["read:*", "write:src/*", "exec:workspace"]);
    assert!(propose(&w, &[no_right]).await.unwrap_err().contains("review:code"));
    propose(&w, &[design(&folder, false)]).await.expect("a builder and a reviewer is what is asked");
}
