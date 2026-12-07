//! The assistant's evaluations (ADR-0090): what a good plan has and lacks, written once in `evals/assistant/cases.json` and judged by a
//! grader that reads the plan the platform made of it. The reference plan of each case has to pass and its bad plan has to fail, so the
//! cases cannot quietly stop meaning anything. The same grader reads the plan a real model proposed (`ranzip plan show ID --json`).

mod common;

use common::{AGENT, World, world};
use ranzip_core::plan::{Plan, PlanDraft};
use ranzip_core::{ConversationId, ExecutionId};
use serde_json::{Value, json};

const CASES: &str = include_str!("../../../evals/assistant/cases.json");

/// A workflow that runs an agent on a schedule, as the cases ask for.
fn workflow_for(agent: &str) -> Value {
    json!({
        "name": "Review",
        "steps": [
            {"id": "when", "title": "Every weekday", "kind": {"type": "schedule",
                "when": {"type": "daily", "times": ["08:00"], "days": ["mon", "tue", "wed", "thu", "fri"]}}},
            {"id": "work", "title": "Do it", "kind": {"type": "agent", "agent": agent, "prompt": "Do the work."}},
        ],
        "edges": [{"from": "when", "to": "work"}],
    })
}

/// A platform with what the cases take for granted: an agent, a team to join, a board, and an old helper.
async fn ground() -> World {
    let w = world(Vec::new()).await;
    w.hub.import_agent(AGENT, None, None, false).await.unwrap();
    w.hub
        .import_agent(
            &AGENT.replace("slug: writer", "slug: old-helper").replace("name: Writer", "name: Old helper"),
            None,
            None,
            false,
        )
        .await
        .unwrap();
    w.hub
        .import_agent(
            &AGENT.replace("slug: writer", "slug: desk-lead").replace("name: Writer", "name: Desk lead"),
            None,
            None,
            false,
        )
        .await
        .unwrap();
    // The review desk, made the way anything is: by a plan the person approved.
    let desk = made(&w, &[json!({"op": "create_team", "slug": "desk", "name": "Review desk", "lead": "desk-lead"})])
        .await
        .unwrap();
    let executor = w.executor();
    let yes = ranzip_core::plan::Decision {
        approve: true,
        hash: desk.hash.clone(),
        by: "the person".into(),
        automatic: false,
    };
    executor.decide(desk.id, &yes).await.unwrap();
    executor.apply(desk.id).await.unwrap();
    w.board_of("SITE", 3, "Page").await;
    w
}

fn operations(steps: &[Value], flows: &str) -> Vec<Value> {
    steps
        .iter()
        .map(|step| {
            let mut step = step.clone();
            if let Some(spec) = step.get("spec").and_then(Value::as_str).and_then(|s| s.strip_prefix("WORKFLOW:")) {
                step["spec"] = workflow_for(spec);
            }
            let _ = flows;
            json!({"operation": step})
        })
        .collect()
}

/// The platform's own reading of a plan made of these steps, or why it refused it.
async fn made(w: &World, steps: &[Value]) -> Result<Plan, String> {
    let draft: PlanDraft = serde_json::from_value(json!({"title": "A plan", "steps": operations(steps, "")}))
        .map_err(|e| e.to_string())?;
    w.platform
        .propose(ConversationId::new("assistant-eval").unwrap(), ExecutionId::new(), "demo", draft)
        .await
        .map(|made| made.plan)
        .map_err(|e| e.to_string())
}

/// What is wrong with a plan for a case, in words; empty when it is a good one.
fn grade(case: &Value, plan: &Plan) -> Vec<String> {
    let needs = &case["needs"];
    let ops: Vec<String> = plan
        .steps
        .iter()
        .map(|s| serde_json::to_value(&s.operation).unwrap()["op"].as_str().unwrap_or_default().to_string())
        .collect();
    let list = |value: &Value| -> Vec<String> {
        value.as_array().map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect()).unwrap_or_default()
    };
    let mut problems = Vec::new();
    for group in needs["any_of"].as_array().into_iter().flatten() {
        let group = list(group);
        if !group.iter().any(|op| ops.contains(op)) {
            problems.push(format!("it has none of {}", group.join(" or ")));
        }
    }
    for op in list(&needs["none_of"]) {
        if ops.contains(&op) {
            problems.push(format!("it must not have {op}"));
        }
    }
    for op in list(&needs["asks"]) {
        let asking = plan.steps.iter().zip(&ops).any(|(step, name)| *name == op && !step.sensitivity.is_empty());
        if !asking {
            problems.push(format!("{op} was expected to ask again, and the platform did not mark it"));
        }
    }
    problems
}

fn cases() -> Vec<Value> {
    serde_json::from_str::<Value>(CASES).unwrap()["cases"].as_array().unwrap().clone()
}

fn steps(case: &Value, key: &str) -> Vec<Value> {
    case[key].as_array().unwrap().clone()
}

#[tokio::test]
async fn every_case_has_a_plan_that_meets_it() {
    assert!(cases().len() >= 6);
    for case in cases() {
        let w = ground().await;
        let id = case["id"].as_str().unwrap();
        let plan = made(&w, &steps(&case, "reference"))
            .await
            .unwrap_or_else(|e| panic!("{id}: the reference plan was refused: {e}"));
        let problems = grade(&case, &plan);
        assert!(problems.is_empty(), "{id}: the reference plan does not meet its own case: {problems:?}");
    }
}

#[tokio::test]
async fn every_case_has_a_plan_that_does_not() {
    let mut graded = 0;
    for case in cases() {
        let w = ground().await;
        let id = case["id"].as_str().unwrap();
        // A bad plan is one the grader fails; it may also be one the platform refuses outright, which is a failure of its own kind.
        if let Ok(plan) = made(&w, &steps(&case, "bad")).await {
            assert!(!grade(&case, &plan).is_empty(), "{id}: the bad plan passes, so the case judges nothing");
            graded += 1;
        }
    }
    assert!(graded >= 4, "most bad plans are read by the grader, not turned away before it: {graded}");
}

#[tokio::test]
async fn the_cases_say_what_they_mean_and_name_real_operations() {
    let known = [
        "create_agent",
        "agent_from_template",
        "update_agent",
        "archive_agent",
        "delete_agent",
        "create_team",
        "update_team",
        "delete_team",
        "create_workflow",
        "workflow_from_template",
        "update_workflow",
        "publish_workflow",
        "enable_workflow",
        "delete_workflow",
        "create_project",
        "update_project",
        "create_task",
        "update_task",
        "move_task",
        "comment_task",
        "delete_task",
        "hire_worker",
        "edit_worker",
        "add_server",
        "remember",
        "run_agent",
        "run_team",
        "run_workflow",
        "needs_you",
    ];
    let mut ids = std::collections::HashSet::new();
    for case in cases() {
        let id = case["id"].as_str().unwrap().to_string();
        assert!(ids.insert(id.clone()), "{id}: two cases share a name");
        assert!(!case["prompt"].as_str().unwrap().trim().is_empty(), "{id}: no prompt");
        let named = ["any_of", "none_of", "asks"].iter().flat_map(|key| {
            let value = &case["needs"][*key];
            let flat: Vec<Value> = value
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|v| if v.is_array() { v.as_array().unwrap().clone() } else { vec![v.clone()] })
                .collect();
            flat
        });
        for op in named {
            assert!(known.contains(&op.as_str().unwrap()), "{id}: {op} is not an operation");
        }
    }
}
