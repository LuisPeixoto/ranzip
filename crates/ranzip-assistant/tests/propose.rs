//! Proposing a plan (ADR-0090): it is checked against what exists and what earlier steps make, nothing that exists is made
//! again, what each step still asks is worked out from the state now, and a newer plan takes the place of an open one.

mod common;

use common::{AGENT, World, context, world};
use ranzip_assistant::propose::{ProposeError, Proposed, plan_grants, plan_tool};
use ranzip_assistant::tools::platform_grants;
use ranzip_core::plan::{Operation, PlanDraft, PlanStatus, PlanStore, Sensitivity};
use ranzip_core::{ConversationId, ExecutionId, Grants, ProjectKey, TaskState, TenantId, WorkflowSlug, WorkflowSpec};
use ranzip_projects::{Move, NewProject, NewTask, ProjectFields};
use ranzip_workforce::NewWorker;
use serde_json::{Value, json};

fn chat(name: &str) -> ConversationId {
    ConversationId::new(name).unwrap()
}

fn draft(steps: &[Value]) -> PlanDraft {
    let steps: Vec<Value> = steps.iter().map(|op| json!({"operation": op})).collect();
    serde_json::from_value(json!({"title": "A plan", "steps": steps})).unwrap()
}

async fn propose(w: &World, steps: &[Value]) -> Result<Proposed, ProposeError> {
    w.platform.propose(chat("chat"), ExecutionId::new(), "demo", draft(steps)).await
}

async fn accepted(w: &World, steps: &[Value]) -> Proposed {
    propose(w, steps).await.unwrap_or_else(|e| panic!("{e:?}"))
}

async fn problems(w: &World, steps: &[Value]) -> String {
    match propose(w, steps).await {
        Err(ProposeError::Invalid(problems)) => problems.join("\n"),
        other => panic!("not refused: {other:?}"),
    }
}

/// A workflow run by hand, with one agent step and, when given, one more after it called `tell`.
fn flow(name: &str, extra: Value) -> Value {
    let mut spec = json!({
        "name": name,
        "steps": [
            {"id": "start", "title": "By hand", "kind": {"type": "manual"}},
            {"id": "look", "title": "Look", "kind": {"type": "agent", "agent": "writer", "prompt": "Say what changed."}},
        ],
        "edges": [{"from": "start", "to": "look"}],
    });
    if !extra.is_null() {
        spec["steps"].as_array_mut().unwrap().push(extra);
        spec["edges"].as_array_mut().unwrap().push(json!({"from": "look", "to": "tell"}));
    }
    spec
}

async fn with_writer() -> World {
    let w = world(Vec::new()).await;
    w.hub.import_agent(AGENT, None, None, false).await.unwrap();
    w
}

#[tokio::test]
async fn a_good_plan_is_kept_and_says_what_still_asks() {
    let w = with_writer().await;
    let out = accepted(
        &w,
        &[
            json!({"op": "create_agent", "slug": "security-reviewer", "name": "Security reviewer",
                "instructions": "Review for security.", "access": ["repo:acme/web"]}),
            json!({"op": "create_team", "slug": "web-team", "name": "Web team", "lead": "writer",
                "members": ["security-reviewer"]}),
            json!({"op": "create_project", "key": "SAAS", "name": "SaaS", "manager": "writer"}),
            json!({"op": "create_task", "project": "SAAS", "title": "Design",
                "assignee": {"type": "team", "slug": "web-team"}}),
            json!({"op": "create_task", "project": "SAAS", "title": "Build", "depends_on": [{"step": 3}]}),
            json!({"op": "needs_you", "what": "Sign in to GitHub", "place": "integrations"}),
        ],
    )
    .await;
    let kept = w.plans.plan(&TenantId::local(), out.plan.id).await.unwrap().unwrap();
    assert_eq!(kept, out.plan);
    assert_eq!(kept.status, PlanStatus::Proposed);
    assert_eq!(kept.steps[0].sensitivity, [Sensitivity::WidensAccess]);
    assert!(kept.steps[1..].iter().all(|s| s.sensitivity.is_empty()));
    let model = match &kept.steps[0].operation {
        Operation::CreateAgent { model, .. } => model.as_deref(),
        other => panic!("{other:?}"),
    };
    assert_eq!(model, Some("demo"), "the model it will use is shown");
    assert!(w.hub.agent("security-reviewer").await.is_err(), "proposing changes nothing");
    assert!(w.projects.stored_projects(false).await.unwrap().is_empty());
}

#[tokio::test]
async fn what_exists_is_not_made_again() {
    let w = with_writer().await;
    w.board_of("SITE", 0, "").await;
    let said = problems(
        &w,
        &[
            json!({"op": "create_agent", "slug": "writer", "name": "Writer", "instructions": "x"}),
            json!({"op": "create_project", "key": "SITE", "name": "Site"}),
            json!({"op": "create_team", "slug": "desk", "name": "Desk", "lead": "writer"}),
            json!({"op": "create_team", "slug": "desk", "name": "Desk again", "lead": "writer"}),
        ],
    )
    .await;
    assert!(said.contains("Step 0") && said.contains("update_agent"), "{said}");
    assert!(said.contains("Step 1") && said.contains("SITE"), "{said}");
    assert!(said.contains("Step 3") && !said.contains("Step 2"), "{said}");

    w.board_of("OLD", 0, "").await;
    let key = ProjectKey::new("OLD").unwrap();
    let mut fields = ProjectFields::of(&w.projects.project(&key).await.unwrap());
    fields.archived = true;
    w.projects.update_project(&key, fields, None).await.unwrap();
    let said = problems(&w, &[json!({"op": "create_project", "key": "OLD", "name": "Old"})]).await;
    assert!(said.contains("archived"), "{said}");

    let near =
        accepted(&w, &[json!({"op": "create_agent", "slug": "writers", "name": "Writers", "instructions": "x"})]).await;
    assert!(near.warnings.iter().any(|w| w.contains("writer")), "{:?}", near.warnings);
}

#[tokio::test]
async fn what_is_named_must_exist_or_be_made_by_an_earlier_step() {
    let w = with_writer().await;
    let said = problems(
        &w,
        &[
            json!({"op": "create_team", "slug": "desk", "name": "Desk", "lead": "ghost"}),
            json!({"op": "create_task", "project": "NOPE", "title": "x"}),
            json!({"op": "run_agent", "agent": "later", "prompt": "go"}),
            json!({"op": "create_agent", "slug": "later", "name": "Later", "instructions": "x"}),
            json!({"op": "run_workflow", "workflow": "missing"}),
            json!({"op": "update_task", "task": "NOPE-1", "title": "y"}),
            json!({"op": "edit_worker", "agent": "writer", "role": "Boss"}),
            json!({"op": "remember", "content": "x", "agent": "ghost"}),
        ],
    )
    .await;
    for step in ["Step 0", "Step 1", "Step 2", "Step 4", "Step 5", "Step 6", "Step 7"] {
        assert!(said.contains(step), "{step}: {said}");
    }
    assert!(!said.contains("Step 3"), "{said}");
}

#[tokio::test]
async fn parts_that_would_not_apply_are_refused_with_their_step() {
    let w = with_writer().await;
    let mut broken = flow("Broken", Value::Null);
    broken["edges"] = json!([{"from": "look", "to": "nowhere"}]);
    let said = problems(
        &w,
        &[
            json!({"op": "create_agent", "slug": "a", "name": "A", "instructions": "x", "access": ["ftp:host"]}),
            json!({"op": "create_agent", "slug": "b", "name": "B", "instructions": "x", "tools": ["made.up"]}),
            json!({"op": "create_agent", "slug": "c", "name": "C", "instructions": "x", "model": "refused-model"}),
            json!({"op": "create_agent", "slug": "d", "name": "D", "instructions": "x", "tools": ["runs.get"]}),
            json!({"op": "create_workflow", "slug": "broken", "spec": broken}),
            json!({"op": "agent_from_template", "template": "no-such-template"}),
            json!({"op": "add_server", "catalogue": "no-such-server"}),
            json!({"op": "add_server", "catalogue": "filesystem"}),
            json!({"op": "hire_worker", "agent": "writer", "role": "R", "department": "nowhere", "autonomy": "ask"}),
            json!({"op": "enable_workflow", "workflow": "broken", "enabled": true}),
            json!({"op": "delete_agent", "agent": "writer"}),
        ],
    )
    .await;
    for step in 0..=10 {
        assert!(said.contains(&format!("Step {step}:")), "{step}: {said}");
    }
    assert!(said.contains("only the assistant"), "{said}");
    assert!(said.contains("needs_you"), "{said}");
    assert!(said.contains("archive_agent"), "{said}");
}

#[tokio::test]
async fn a_plan_holding_something_like_a_secret_is_refused() {
    let w = with_writer().await;
    let said = problems(
        &w,
        &[json!({"op": "update_agent", "agent": "writer", "instructions": "Use sk-abcdefghijklmnopqrstuvwxyz012345."})],
    )
    .await;
    assert!(said.contains("secret") && !said.contains("sk-abc"), "{said}");
    assert!(w.plans.plans(&TenantId::local(), &Default::default()).await.unwrap().is_empty());
}

#[tokio::test]
async fn what_a_step_still_asks_follows_what_is_true_now() {
    let w = with_writer().await;
    let trusted =
        AGENT.replace("slug: writer", "slug: trusted").replace("models:", "permissions:\n  level: trusted\nmodels:");
    w.hub.import_agent(&trusted, None, None, false).await.unwrap();
    let alone = json!({"id": "tell", "title": "Tell",
        "kind": {"type": "http", "method": "GET", "url": "https://example.com", "ask": "never"}});
    let spec: WorkflowSpec = serde_json::from_value(flow("Alone", alone)).unwrap();
    w.workflows.service.create(WorkflowSlug::new("alone").unwrap(), spec).await.unwrap();
    w.board_of("SITE", 0, "").await;
    let key = ProjectKey::new("SITE").unwrap();
    let new: NewTask =
        serde_json::from_value(json!({"title": "Edit", "assignee": {"type": "agent", "slug": "writer"}})).unwrap();
    let first = w.projects.add_task(&key, new, None).await.unwrap();
    let waits: NewTask = serde_json::from_value(json!({"title": "Publish",
        "assignee": {"type": "agent", "slug": "writer"}, "depends_on": [first.key.to_string()]}))
    .unwrap();
    let second = w.projects.add_task(&key, waits, None).await.unwrap();
    let held = Move { to: Some(TaskState::InProgress), ..Move::default() };
    w.projects.move_task(&second.key, held, None).await.unwrap();

    let out = accepted(
        &w,
        &[
            json!({"op": "update_agent", "agent": "trusted", "instructions": "Do something else."}),
            json!({"op": "update_agent", "agent": "writer", "instructions": "Edit gently."}),
            json!({"op": "publish_workflow", "workflow": "alone"}),
            json!({"op": "move_task", "task": first.key.to_string(), "state": "done"}),
            json!({"op": "create_workflow", "slug": "quiet", "spec": flow("Quiet", Value::Null)}),
            json!({"op": "publish_workflow", "workflow": "quiet"}),
            json!({"op": "enable_workflow", "workflow": "quiet", "enabled": true}),
            json!({"op": "publish_workflow", "workflow": "quiet"}),
            json!({"op": "archive_agent", "agent": "trusted"}),
            json!({"op": "delete_agent", "agent": "trusted"}),
        ],
    )
    .await;
    let asks: Vec<&[Sensitivity]> = out.plan.steps.iter().map(|s| s.sensitivity.as_slice()).collect();
    assert_eq!(asks[0], [Sensitivity::ChangesTrusted]);
    assert!(asks[1].is_empty(), "{:?}", asks[1]);
    assert_eq!(asks[2], [Sensitivity::Unattended], "steps that act without asking");
    assert_eq!(asks[3], [Sensitivity::Spends], "finishing it starts the task that waited");
    assert!(asks[4].is_empty() && asks[5].is_empty());
    assert_eq!(asks[6], [Sensitivity::Unattended]);
    assert_eq!(asks[7], [Sensitivity::Unattended], "publishing what an earlier step turned on");
    assert_eq!(asks[8], [Sensitivity::Removes]);
    assert_eq!(asks[9], [Sensitivity::Removes]);
}

#[tokio::test]
async fn a_newer_plan_takes_the_place_of_the_open_one_of_its_conversation() {
    let w = with_writer().await;
    let step = json!({"op": "create_project", "key": "SAAS", "name": "SaaS"});
    let first = accepted(&w, std::slice::from_ref(&step)).await;
    let other = draft(std::slice::from_ref(&step));
    let elsewhere = w.platform.propose(chat("other"), ExecutionId::new(), "demo", other).await.unwrap();
    let second = accepted(&w, std::slice::from_ref(&step)).await;
    assert_eq!(second.replaced, [first.plan.id]);
    let me = TenantId::local();
    let old = w.plans.plan(&me, first.plan.id).await.unwrap().unwrap();
    assert_eq!((old.status, old.replaced_by), (PlanStatus::Replaced, Some(second.plan.id)));
    let kept = w.plans.plan(&me, elsewhere.plan.id).await.unwrap().unwrap();
    assert_eq!(kept.status, PlanStatus::Proposed);
}

#[tokio::test]
async fn the_tool_proposes_for_the_run_s_conversation_and_model() {
    let w = with_writer().await;
    let run = w.run_writer("Plan something.").await;
    let tool = plan_tool(std::sync::Arc::downgrade(&w.platform));
    let spec = tool.spec();
    assert_eq!(spec.id, "plan.propose");
    assert!(!spec.requires_approval, "the plan itself is what a person approves");
    assert!(!spec.annotations.read_only);
    let args = json!({"title": "A helper", "steps": [{"operation":
        {"op": "create_agent", "slug": "helper", "name": "Helper", "instructions": "Help."}, "why": "Asked for."}]});

    let mut ctx = context(plan_grants(), Some("chat"));
    ctx.execution_id = run;
    let out = tool.call(&ctx, args.clone()).await.unwrap();
    assert_eq!((out["status"].as_str(), out["steps"].as_u64()), (Some("proposed"), Some(1)));
    let id = out["plan"].as_str().unwrap().parse().unwrap();
    let kept = w.plans.plan(&TenantId::local(), id).await.unwrap().unwrap();
    assert_eq!((kept.conversation.clone(), kept.proposed_by), (chat("chat"), run));

    for grants in [Grants::none(), platform_grants()] {
        let mut without = context(grants, Some("chat"));
        without.execution_id = run;
        let refused = tool.call(&without, args.clone()).await.unwrap_err();
        assert!(refused.to_string().contains("Only the assistant"), "{refused}");
    }
    let mut nowhere = context(plan_grants(), None);
    nowhere.execution_id = run;
    assert!(tool.call(&nowhere, args.clone()).await.is_err());
    let mut wrong = args.clone();
    wrong["steps"][0]["operation"]["slug"] = json!("writer");
    let refused = tool.call(&ctx, wrong).await.unwrap_err();
    assert!(refused.to_string().contains("Step 0"), "{refused}");
    let many: Vec<Value> = (0..30)
        .map(|n| json!({"operation": {"op": "run_agent", "agent": format!("ghost-{n}"), "prompt": "go"}}))
        .collect();
    let refused = tool.call(&ctx, json!({"title": "x", "steps": many})).await.unwrap_err().to_string();
    assert!(refused.contains("Step 0") && refused.contains("Step 29"), "every problem reaches the model: {refused}");
    let unknown = json!({"title": "x", "steps": [{"operation": {"op": "grant_everything"}}]});
    assert!(tool.call(&ctx, unknown).await.is_err());
}

#[tokio::test]
async fn what_already_runs_on_its_own_makes_the_steps_that_feed_it_ask() {
    let w = with_writer().await;
    w.board_of("SITE", 0, "").await;
    let watch = json!({
        "name": "Watch",
        "steps": [
            {"id": "start", "title": "New task", "kind": {"type": "task_changed", "project": "SITE", "on": "created"}},
            {"id": "look", "title": "Look", "kind": {"type": "agent", "agent": "writer", "prompt": "Read it."}},
        ],
        "edges": [{"from": "start", "to": "look"}],
    });
    let caller = json!({
        "name": "Caller",
        "steps": [
            {"id": "start", "title": "By hand", "kind": {"type": "manual"}},
            {"id": "child", "title": "Child", "kind": {"type": "workflow", "workflow": "child"}},
            {"id": "later", "title": "Later", "kind": {"type": "agent", "agent": "later", "prompt": "Go."}},
        ],
        "edges": [{"from": "start", "to": "child"}, {"from": "child", "to": "later"}],
    });
    for (slug, spec) in [("watch", watch), ("caller", caller)] {
        let spec: WorkflowSpec = serde_json::from_value(spec).unwrap();
        let made = w.workflows.service.create(WorkflowSlug::new(slug).unwrap(), spec).await.unwrap();
        w.workflows.service.publish(made.id, None, None).await.unwrap();
        w.workflows.service.set_enabled(made.id, true).await.unwrap();
    }
    let out = accepted(
        &w,
        &[
            json!({"op": "create_task", "project": "SITE", "title": "Anything"}),
            json!({"op": "move_task", "task": {"step": 0}, "state": "done"}),
            json!({"op": "create_agent", "slug": "later", "name": "Later", "instructions": "x"}),
            json!({"op": "update_agent", "agent": "writer", "instructions": "Something else."}),
            json!({"op": "create_workflow", "slug": "child", "spec": flow("Child", Value::Null)}),
            json!({"op": "publish_workflow", "workflow": "child"}),
        ],
    )
    .await;
    let asks: Vec<&[Sensitivity]> = out.plan.steps.iter().map(|s| s.sensitivity.as_slice()).collect();
    assert_eq!(asks[0], [Sensitivity::Spends], "a new task starts the workflow that watches");
    assert!(asks[1].is_empty(), "nothing watches moves: {:?}", asks[1]);
    assert_eq!(asks[2], [Sensitivity::Unattended], "a workflow that is on names it already");
    assert_eq!(asks[3], [Sensitivity::ChangesTrusted]);
    assert!(asks[4].is_empty());
    assert_eq!(asks[5], [Sensitivity::Unattended], "a workflow that is on runs it");
}

#[tokio::test]
async fn teams_and_managers_do_not_change_who_may_do_what_unasked() {
    let w = with_writer().await;
    w.hub.import_agent(&AGENT.replace("slug: writer", "slug: second"), None, None, false).await.unwrap();
    let step = |op: Value| op;
    let made =
        accepted(&w, &[step(json!({"op": "create_team", "slug": "desk", "name": "Desk", "lead": "writer"}))]).await;
    assert!(made.plan.steps[0].sensitivity.is_empty());
    let desk = serde_json::from_value(json!({"slug": "desk", "name": "Desk", "lead": "writer", "tenant": "local",
        "updated_at": 0, "version": 1}))
    .unwrap();
    w.hub.save_team(desk).await.unwrap();
    let hired: NewWorker = serde_json::from_value(json!({"agent": "writer", "role": "Writer",
        "department": "engineering", "autonomy": "suggest", "weekly_budget_micros": 1000}))
    .unwrap();
    w.platform.workforce.hire(hired, "you").await.unwrap();
    let out = accepted(
        &w,
        &[
            json!({"op": "hire_worker", "agent": "desk", "kind": "team", "role": "Desk", "department": "engineering",
                "autonomy": "notify"}),
            json!({"op": "update_agent", "agent": "writer", "instructions": "Something else."}),
            json!({"op": "update_team", "team": "desk", "lead": "second"}),
            json!({"op": "create_project", "key": "OPS", "name": "Ops", "manager": "writer"}),
            json!({"op": "update_project", "project": "OPS", "manager": "second"}),
        ],
    )
    .await;
    let asks: Vec<&[Sensitivity]> = out.plan.steps.iter().map(|s| s.sensitivity.as_slice()).collect();
    assert_eq!(asks[0], [Sensitivity::GrantsAutonomy, Sensitivity::SetsBudget]);
    assert_eq!(asks[1], [Sensitivity::ChangesTrusted], "it leads a team that acts without asking");
    assert_eq!(asks[2], [Sensitivity::WidensAccess]);
    assert!(asks[3].is_empty());
    assert_eq!(asks[4], [Sensitivity::WidensAccess]);
}

#[tokio::test]
async fn a_task_put_to_work_by_an_earlier_step_is_working_for_the_later_ones() {
    let w = with_writer().await;
    w.board_of("SITE", 0, "").await;
    let writer = json!({"type": "agent", "slug": "writer"});
    let said = problems(
        &w,
        &[
            json!({"op": "create_task", "project": "SITE", "title": "A", "assignee": writer}),
            json!({"op": "move_task", "task": {"step": 0}, "state": "in_progress"}),
            json!({"op": "move_task", "task": {"step": 0}, "state": "backlog"}),
            json!({"op": "create_task", "project": "SITE", "title": "B"}),
            json!({"op": "create_task", "project": "SITE", "title": "C", "assignee": writer,
                "depends_on": [{"step": 3}]}),
            json!({"op": "move_task", "task": {"step": 4}, "state": "in_progress"}),
            json!({"op": "move_task", "task": {"step": 3}, "state": "done"}),
            json!({"op": "move_task", "task": {"step": 4}, "state": "backlog"}),
        ],
    )
    .await;
    assert!(said.contains("Step 2:") && said.contains("Step 7:"), "{said}");
    assert!(!said.contains("Step 5:") && !said.contains("Step 6:"), "{said}");

    let held = accepted(
        &w,
        &[
            json!({"op": "create_task", "project": "SITE", "title": "B"}),
            json!({"op": "create_task", "project": "SITE", "title": "C", "depends_on": [{"step": 0}]}),
            json!({"op": "move_task", "task": {"step": 1}, "state": "in_progress"}),
            json!({"op": "update_task", "task": {"step": 1}, "assignee": writer}),
            json!({"op": "move_task", "task": {"step": 0}, "state": "done"}),
        ],
    )
    .await;
    assert_eq!(held.plan.steps[3].sensitivity, [Sensitivity::Spends]);
    assert_eq!(held.plan.steps[4].sensitivity, [Sensitivity::Spends], "it was waiting for this");
}

#[tokio::test]
async fn what_the_projects_would_refuse_is_refused_when_proposed() {
    let w = with_writer().await;
    let new: NewProject = serde_json::from_value(json!({"key": "OPS", "name": "Ops", "start": "2027-03-01"})).unwrap();
    w.projects.create_project(new, None).await.unwrap();
    let key = ProjectKey::new("OPS").unwrap();
    let new: NewTask = serde_json::from_value(json!({"title": "Look", "start": "2027-03-10"})).unwrap();
    w.projects.add_task(&key, new, None).await.unwrap();
    for step in [
        json!({"op": "update_task", "task": "OPS-1", "due": "2027-03-09"}),
        json!({"op": "update_project", "project": "OPS", "due": "2027-02-01"}),
    ] {
        let said = problems(&w, std::slice::from_ref(&step)).await;
        assert!(said.contains("before it starts"), "{step}: {said}");
    }
    let said = problems(
        &w,
        &[
            json!({"op": "create_task", "project": "OPS", "title": "Run",
                "assignee": {"type": "agent", "slug": "writer"}}),
            json!({"op": "move_task", "task": {"step": 0}, "state": "in_progress"}),
            json!({"op": "update_task", "task": {"step": 0}, "assignee": {"type": "you"}}),
        ],
    )
    .await;
    assert!(said.contains("Step 2") && said.contains("run going"), "{said}");
}
