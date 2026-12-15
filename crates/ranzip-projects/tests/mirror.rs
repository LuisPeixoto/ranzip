//! The plan of a work on a board (ADR-0112): the tasks are made in order, follow the work while it goes on, never start a run of
//! their own, and become ordinary tasks when the work ends.

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    ActivityStatus, BuildProposal, Envelope, ExecutionId, ManualClock, NewWork, TaskKey, TaskPlan, TaskState, TenantId,
    Timestamp, Who, Work, WorkKind, WorkStatus,
};
use ranzip_projects::{Move, ProjectService, TaskFields};
use ranzip_store::SqliteProjectStore;
use ranzip_workflows::launcher::{Outcome, RunStart, StepLauncher, ToolCall};
use serde_json::{Value, json};

/// A launcher that must never be asked to start anything.
struct NoRuns;

#[async_trait]
impl StepLauncher for NoRuns {
    async fn start(&self, start: RunStart) -> Result<ExecutionId, String> {
        panic!("a task that mirrors a work started a run: {}", start.key);
    }

    async fn outcome(&self, _id: ExecutionId) -> Result<Outcome, String> {
        Err("there are no runs".into())
    }

    async fn cancel(&self, _id: ExecutionId, _reason: &str) -> Result<(), String> {
        Ok(())
    }

    async fn call_tool(&self, _call: &ToolCall) -> Result<Value, String> {
        Ok(json!({}))
    }
}

fn service() -> Arc<ProjectService> {
    let store = Arc::new(SqliteProjectStore::open_in_memory().unwrap());
    let clock = Arc::new(ManualClock::new(Timestamp(1_700_000_000_000)));
    Arc::new(ProjectService::new(store, Arc::new(NoRuns), TenantId::local(), clock))
}

fn work() -> Work {
    let envelope = Envelope {
        max_cost_micros: 1_000_000,
        max_active_minutes: 10,
        max_rounds: 4,
        max_agents: 1,
        agents: vec!["coder".into()],
        access: vec!["read:*".into()],
        disk_mb: 512,
        ..Envelope::default()
    };
    BuildProposal::new(&envelope).unwrap();
    let new = NewWork {
        tenant: TenantId::local(),
        title: "Help desk for the office".into(),
        goal: "Build the help desk.".into(),
        criteria: vec![],
        kind: WorkKind::Software,
        conversation: None,
        plan: None,
        envelope,
        approved_by: "you".into(),
    };
    let mut work = Work::new(new, Timestamp(1)).unwrap();
    let plan: TaskPlan = serde_json::from_value(json!({
        "tasks": [
            {"id": "T2", "title": "Comment on a ticket", "owner": "coder", "depends_on": ["T1"], "acceptance": ["a comment is kept"]},
            {"id": "T1", "title": "Keep tickets", "owner": "coder", "acceptance": ["a ticket is kept"], "files": ["src/store.js"]},
        ],
    }))
    .unwrap();
    work.activities = plan.activities(&[]);
    work.task_plan = Some(plan);
    work.status = WorkStatus::Running;
    work
}

fn key(text: &str) -> TaskKey {
    text.parse().unwrap()
}

#[tokio::test]
async fn the_tasks_of_a_plan_are_made_in_order_follow_the_work_and_start_no_run_of_their_own() {
    let service = service();
    let mut work = work();
    let (project, board) = service.mirror_plan(&work).await.unwrap();
    assert_eq!(project.as_str(), "HDFT");
    assert_eq!(board.get("T1").map(String::as_str), Some("HDFT-1"), "what is waited for is made first");
    let second = service.stored_task(&key(&board["T2"])).await.unwrap().task.task;
    assert_eq!(second.depends_on, [key("HDFT-1")]);
    assert_eq!(second.assignee, Some(Who::Agent { slug: "coder".parse().unwrap() }));
    assert!(second.description.contains("a comment is kept"), "{}", second.description);
    assert_eq!(second.work.as_ref().map(|l| (l.task.as_str(), l.live)), Some(("T2", true)));

    // It follows the work, and by hand it does not move.
    work.project = Some(project.clone());
    work.task_plan.as_mut().unwrap().board = board.clone();
    let refused = service
        .move_task(&key("HDFT-1"), Move { to: Some(TaskState::InProgress), ..Move::default() }, None)
        .await
        .unwrap_err();
    assert!(refused.to_string().contains("follows the work"), "{refused}");
    for activity in &mut work.activities {
        activity.status = if activity.id == 1 { ActivityStatus::Done } else { ActivityStatus::Doing };
    }
    let (_, again) = service.mirror_plan(&work).await.unwrap();
    assert_eq!(again, board, "nothing is made twice");
    let states: Vec<TaskState> = {
        let tasks = service.tasks(&project).await.unwrap();
        let of = |k: &str| tasks.iter().find(|t| t.task.key == key(k)).unwrap().task.state;
        vec![of("HDFT-1"), of("HDFT-2")]
    };
    assert_eq!(states, [TaskState::Done, TaskState::InProgress]);

    // A lost mapping is found again, and a task the plan dropped becomes an ordinary one.
    work.task_plan.as_mut().unwrap().board.clear();
    work.task_plan.as_mut().unwrap().tasks.retain(|t| t.id == "T1");
    let (_, found) = service.mirror_plan(&work).await.unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(found["T1"], "HDFT-1");
    let dropped = service.stored_task(&key("HDFT-2")).await.unwrap().task.task;
    assert!(!dropped.work.unwrap().live);

    // Once the work ends, what is left is the person's to move, and nothing is written over it afterwards.
    work.status = WorkStatus::Done;
    service.mirror_plan(&work).await.unwrap();
    service.move_task(&key("HDFT-1"), Move { to: Some(TaskState::Review), ..Move::default() }, None).await.unwrap();
    service.mirror_plan(&work).await.unwrap();
    assert_eq!(service.stored_task(&key("HDFT-1")).await.unwrap().task.task.state, TaskState::Review);
}

#[tokio::test]
async fn a_task_that_follows_a_work_is_not_renamed_or_run_again_by_hand() {
    let service = service();
    let work = work();
    service.mirror_plan(&work).await.unwrap();
    let task = service.stored_task(&key("HDFT-1")).await.unwrap().task.task;
    let mut fields = TaskFields::of(&task);
    fields.title = "Another name".into();
    let renamed = service.update_task(&task.key, fields, None).await.unwrap_err();
    assert!(renamed.to_string().contains("follows the work"), "{renamed}");
    let again = service.restart_task(&task.key, None, None).await.unwrap_err();
    assert!(again.to_string().contains("follows the work") || again.to_string().contains("not in progress"), "{again}");
}
