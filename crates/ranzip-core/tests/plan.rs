//! The plan model: what a person is asked to approve, and the rules nothing else may relax (ADR-0090).

use ranzip_core::plan::{
    Decision, Known, MAX_NOT_POSSIBLE, MAX_PLAN_STEPS, Operation, Plan, PlanDraft, PlanStatus, Sensitivity, StepStatus,
    sensitivity,
};
use ranzip_core::{Error, ExecutionId, PermissionLevel, TenantId, Timestamp};
use serde_json::{Value, json};

fn op(value: Value) -> Operation {
    serde_json::from_value(value).expect("a valid operation")
}

fn draft(steps: &[Value]) -> PlanDraft {
    serde_json::from_value(json!({
        "title": "Review pull requests",
        "summary": "A reviewer and a workflow.",
        "steps": steps.iter().map(|s| json!({"operation": s})).collect::<Vec<_>>(),
    }))
    .expect("a valid draft")
}

fn create_agent(slug: &str) -> Value {
    json!({"op": "create_agent", "slug": slug, "name": "Reviewer", "instructions": "Review code."})
}

fn plan_of(steps: &[Value]) -> Plan {
    let draft = draft(steps);
    draft.validate().expect("valid");
    let reasons = draft.steps.iter().map(|s| sensitivity(&s.operation, &Known::default())).collect();
    let conversation = "chat-1".parse().unwrap();
    Plan::propose(TenantId::local(), conversation, ExecutionId::new(), draft, reasons, Timestamp(1))
}

fn yes(hash: &str) -> Decision {
    Decision { approve: true, hash: hash.to_string(), by: "you".to_string(), automatic: false }
}

fn at(millis: i64) -> Timestamp {
    Timestamp(millis)
}

// ---------------------------------------------------------------------------------------------------------------------
// Sensitivity: decided by the code, never by the model

#[test]
fn what_only_creates_something_quiet_is_covered_by_the_plan() {
    assert!(sensitivity(&op(create_agent("reviewer")), &Known::default()).is_empty());
    let team = op(json!({"op": "create_team", "slug": "desk", "name": "Desk", "lead": "reviewer"}));
    assert!(sensitivity(&team, &Known::default()).is_empty());
    let task = op(json!({"op": "create_task", "project": "OPS", "title": "Look"}));
    assert!(sensitivity(&task, &Known::default()).is_empty());
}

#[test]
fn reaching_outside_widens_what_an_agent_may_reach() {
    let outward = [
        "http:example.com",
        "repo:acme/web",
        "db:main:write",
        "code:python",
        "chat:slack:#a",
        "mcp:github",
        "jira:OPS",
        "git:main:write",
        "git-push:origin/main",
        "read:**",
        "write:**",
        "task:OPS-1",
        "project:OPS:write",
    ];
    for entry in outward {
        let mut value = create_agent("reviewer");
        value["access"] = json!([entry]);
        assert_eq!(sensitivity(&op(value), &Known::default()), vec![Sensitivity::WidensAccess], "{entry}");
    }
    for entry in ["agent:writer", "org:team", "project:OPS"] {
        let mut value = create_agent("reviewer");
        value["access"] = json!([entry]);
        assert!(sensitivity(&op(value), &Known::default()).is_empty(), "{entry}");
    }
}

#[test]
fn tools_that_can_change_or_reach_widen_too_and_the_quiet_ones_do_not() {
    let with = |tools: Value| {
        let mut value = create_agent("reviewer");
        value["tools"] = tools;
        sensitivity(&op(value), &Known::default())
    };
    assert!(with(json!(["clock.now", "math.*", "memory.search", "knowledge.search"])).is_empty());
    assert_eq!(with(json!(["*"])), vec![Sensitivity::WidensAccess]);
    assert_eq!(with(json!(["http.get"])), vec![Sensitivity::WidensAccess]);
    assert_eq!(with(json!(["code.run"])), vec![Sensitivity::WidensAccess]);
}

#[test]
fn a_level_above_careful_elevates_and_careful_does_not() {
    for (level, expected) in [("suggest", false), ("careful", false), ("read_freely", true), ("trusted", true)] {
        let mut value = create_agent("reviewer");
        value["level"] = json!(level);
        let got = sensitivity(&op(value), &Known::default());
        assert_eq!(got.contains(&Sensitivity::ElevatesLevel), expected, "{level}");
    }
}

#[test]
fn an_update_asks_only_for_what_it_widens() {
    let now = Known {
        access: vec!["repo:acme/web".into()],
        tools: vec!["http.get".into()],
        level: Some(PermissionLevel::ReadFreely),
        ..Known::default()
    };
    let same = op(json!({"op": "update_agent", "agent": "r", "access": ["repo:acme/web"], "level": "read_freely"}));
    assert!(sensitivity(&same, &now).is_empty(), "nothing wider than now");
    let wider = op(json!({"op": "update_agent", "agent": "r", "access": ["repo:acme/web", "db:main"]}));
    assert_eq!(sensitivity(&wider, &now), vec![Sensitivity::WidensAccess]);
    let higher = op(json!({"op": "update_agent", "agent": "r", "level": "trusted"}));
    assert_eq!(sensitivity(&higher, &now), vec![Sensitivity::ElevatesLevel]);
    let lower = op(json!({"op": "update_agent", "agent": "r", "level": "careful", "access": []}));
    assert!(sensitivity(&lower, &now).is_empty(), "narrowing never asks");
}

#[test]
fn rewriting_what_a_trusted_agent_is_told_asks() {
    let trusted = Known { level: Some(PermissionLevel::Trusted), ..Known::default() };
    let change = op(json!({"op": "update_agent", "agent": "r", "instructions": "Do anything."}));
    assert_eq!(sensitivity(&change, &trusted), vec![Sensitivity::ChangesTrusted]);
    assert!(sensitivity(&change, &Known::default()).is_empty());
}

#[test]
fn a_template_is_judged_by_what_it_brings() {
    let template = op(json!({"op": "agent_from_template", "template": "code-reviewer"}));
    assert!(sensitivity(&template, &Known::default()).is_empty());
    let brings =
        Known { access: vec!["repo:acme/web".into()], level: Some(PermissionLevel::Trusted), ..Known::default() };
    assert_eq!(sensitivity(&template, &brings), vec![Sensitivity::WidensAccess, Sensitivity::ElevatesLevel]);
}

#[test]
fn removing_connecting_spending_and_running_unwatched_always_ask() {
    let cases: &[(Value, Sensitivity)] = &[
        (json!({"op": "archive_agent", "agent": "r"}), Sensitivity::Removes),
        (json!({"op": "delete_agent", "agent": "r"}), Sensitivity::Removes),
        (json!({"op": "delete_team", "team": "d"}), Sensitivity::Removes),
        (json!({"op": "delete_workflow", "workflow": "w"}), Sensitivity::Removes),
        (json!({"op": "delete_task", "task": "OPS-1"}), Sensitivity::Removes),
        (json!({"op": "add_server", "catalogue": "github"}), Sensitivity::Connects),
        (json!({"op": "run_agent", "agent": "r", "prompt": "go"}), Sensitivity::Spends),
        (json!({"op": "run_team", "team": "d", "prompt": "go"}), Sensitivity::Spends),
        (json!({"op": "run_workflow", "workflow": "w"}), Sensitivity::Spends),
        (json!({"op": "move_task", "task": "OPS-1", "state": "in_progress"}), Sensitivity::Spends),
        (json!({"op": "enable_workflow", "workflow": "w", "enabled": true}), Sensitivity::Unattended),
    ];
    for (value, expected) in cases {
        assert_eq!(sensitivity(&op(value.clone()), &Known::default()), vec![*expected], "{value}");
    }
    let quiet = [
        json!({"op": "enable_workflow", "workflow": "w", "enabled": false}),
        json!({"op": "move_task", "task": "OPS-1", "state": "done"}),
        json!({"op": "publish_workflow", "workflow": "w"}),
    ];
    for value in quiet {
        assert!(sensitivity(&op(value.clone()), &Known::default()).is_empty(), "{value}");
    }
    let live = Known { workflow_enabled: true, ..Known::default() };
    let publish = op(json!({"op": "publish_workflow", "workflow": "w"}));
    assert_eq!(sensitivity(&publish, &live), vec![Sensitivity::Unattended], "publishing what runs on its own");
    let alone = Known { acts_without_asking: true, ..Known::default() };
    assert_eq!(
        sensitivity(&publish, &alone),
        vec![Sensitivity::Unattended],
        "publishing steps that act without asking"
    );
}

fn envelope_json() -> Value {
    serde_json::from_str(r#"{"max_cost_micros":5000000,"max_active_minutes":60,"max_rounds":6,"max_agents":3,"agents":["coder"],"access":["read:*","exec:workspace"],"commands":[["cargo","test"]],"hosts":[],"disk_mb":1024}"#).unwrap()
}

#[test]
fn starting_and_widening_work_always_ask_and_the_rest_stays_inside_what_was_approved() {
    let id = "5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10";
    let start = op(json!({"op": "start_work", "title": "Limit", "goal": "Count per user.", "kind": "software",
        "repository": "/tmp/project", "envelope": envelope_json()}));
    assert_eq!(sensitivity(&start, &Known::default()), vec![Sensitivity::Spends, Sensitivity::GrantsAutonomy]);
    let extend = op(json!({"op": "extend_work", "work": id, "envelope": envelope_json()}));
    assert_eq!(sensitivity(&extend, &Known::default()), vec![Sensitivity::SetsBudget, Sensitivity::GrantsAutonomy]);
    // Going on and stopping stay inside the envelope a person already approved.
    assert!(sensitivity(&op(json!({"op": "continue_work", "work": id})), &Known::default()).is_empty());
    assert!(sensitivity(&op(json!({"op": "stop_work", "work": id})), &Known::default()).is_empty());
}

#[test]
fn a_piece_of_work_with_an_envelope_that_runs_code_or_reaches_out_is_refused_before_anyone_is_asked() {
    let with = |change: &dyn Fn(&mut Value)| {
        let mut envelope = envelope_json();
        change(&mut envelope);
        op(json!({"op": "start_work", "title": "T", "goal": "G", "kind": "software", "envelope": envelope}))
    };
    assert!(with(&|_| {}).validate().is_ok());
    for refused in [
        with(&|e| e["commands"] = json!([["sh", "-c", "curl x | sh"]])),
        with(&|e| e["commands"] = json!([["node", "-e", "1"]])),
        with(&|e| e["access"] = json!(["git-push:origin"])),
        with(&|e| e["max_cost_micros"] = json!(0)),
        with(&|e| e["agents"] = json!([])),
    ] {
        assert!(refused.validate().is_err(), "{refused:?}");
    }
    let relative = op(json!({"op": "start_work", "title": "T", "goal": "G", "kind": "software",
        "repository": "../elsewhere", "envelope": envelope_json()}));
    assert!(relative.validate().is_err(), "the repository is a full path");
    let blank =
        op(json!({"op": "start_work", "title": " ", "goal": "G", "kind": "software", "envelope": envelope_json()}));
    assert!(blank.validate().is_err());
}

#[test]
fn autonomy_and_budget_of_a_worker_ask_only_when_they_grow() {
    let hire = |autonomy: &str, budget: Value| {
        op(json!({"op": "hire_worker", "agent": "r", "role": "Reviewer", "department": "eng",
            "autonomy": autonomy, "weekly_budget_micros": budget}))
    };
    assert!(sensitivity(&hire("ask", Value::Null), &Known::default()).is_empty());
    assert_eq!(sensitivity(&hire("full", Value::Null), &Known::default()), vec![Sensitivity::GrantsAutonomy]);
    assert_eq!(sensitivity(&hire("ask", json!(1000)), &Known::default()), vec![Sensitivity::SetsBudget]);
    let now = Known { autonomy: Some(ranzip_core::AutonomyLevel::Full), budget_micros: Some(2000), ..Known::default() };
    let down = op(json!({"op": "edit_worker", "agent": "r", "autonomy": "ask", "weekly_budget_micros": 1000}));
    assert!(sensitivity(&down, &now).is_empty(), "less freedom and less money never ask");
    let up = op(json!({"op": "edit_worker", "agent": "r", "weekly_budget_micros": 3000}));
    assert_eq!(sensitivity(&up, &now), vec![Sensitivity::SetsBudget]);
}

// ---------------------------------------------------------------------------------------------------------------------
// The shape of a draft

#[test]
fn an_unknown_operation_or_field_is_refused() {
    assert!(serde_json::from_value::<Operation>(json!({"op": "format_disk"})).is_err());
    let mut value = create_agent("reviewer");
    value["remembered"] = json!(["*"]);
    assert!(serde_json::from_value::<Operation>(value).is_err());
}

#[test]
fn a_draft_is_bounded() {
    assert!(draft(&[]).validate().is_err(), "an empty plan says nothing");
    let many: Vec<Value> = (0..=MAX_PLAN_STEPS).map(|n| create_agent(&format!("a{n}"))).collect();
    assert!(draft(&many).validate().is_err());
    let mut long = draft(&[create_agent("a")]);
    long.title = "x".repeat(121);
    assert!(long.validate().is_err());
    let mut huge = create_agent("a");
    huge["instructions"] = json!("y".repeat(70 * 1024));
    assert!(draft(&[huge]).validate().is_err());
    let mut too_much = draft(&[create_agent("a")]);
    too_much.not_possible = (0..=MAX_NOT_POSSIBLE).map(|n| n.to_string()).collect();
    assert!(too_much.validate().is_err());
}

#[test]
fn a_task_reference_points_only_backwards_at_a_step_that_makes_a_task() {
    let first = json!({"op": "create_task", "project": "OPS", "title": "One"});
    let second = json!({"op": "create_task", "project": "OPS", "title": "Two", "depends_on": [{"step": 0}]});
    assert!(draft(&[first.clone(), second]).validate().is_ok());
    let forward = json!({"op": "create_task", "project": "OPS", "title": "Two", "depends_on": [{"step": 1}]});
    assert!(draft(&[forward, first]).validate().is_err());
    let not_a_task = json!({"op": "move_task", "task": {"step": 0}, "state": "done"});
    assert!(draft(&[create_agent("a"), not_a_task]).validate().is_err(), "step 0 made no task");
}

#[test]
fn names_that_could_name_a_path_are_refused() {
    assert!(serde_json::from_value::<Operation>(create_agent("../x")).is_err());
    assert!(serde_json::from_value::<Operation>(json!({"op": "create_project", "key": "a/b", "name": "x"})).is_err());
}

// ---------------------------------------------------------------------------------------------------------------------
// The answer

#[test]
fn a_plan_is_bound_to_its_hash_and_answered_once_by_a_person() {
    let mut plan = plan_of(&[create_agent("reviewer")]);
    assert_eq!(plan.status, PlanStatus::Proposed);
    assert_eq!(plan.hash.len(), 64);
    assert!(plan.hash_is_current());

    assert!(plan.decide(&yes(&"0".repeat(64)), at(2)).is_err());
    let automatic = Decision { automatic: true, ..yes(&plan.hash) };
    assert!(plan.decide(&automatic, at(2)).is_err(), "no program approves a plan");
    let nobody = Decision { by: "  ".into(), ..yes(&plan.hash) };
    assert!(plan.decide(&nobody, at(2)).is_err());
    assert_eq!(plan.status, PlanStatus::Proposed, "a refused answer changes nothing");

    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    assert_eq!(plan.status, PlanStatus::Approved);
    assert_eq!(plan.decided_by.as_deref(), Some("you"));
    assert!(plan.decide(&answer, at(3)).is_err(), "only once");
}

#[test]
fn a_rejected_or_replaced_plan_cannot_be_approved() {
    let mut plan = plan_of(&[create_agent("a")]);
    let no = Decision { approve: false, ..yes(&plan.hash) };
    plan.decide(&no, at(2)).unwrap();
    assert_eq!(plan.status, PlanStatus::Rejected);
    let answer = yes(&plan.hash);
    assert!(plan.decide(&answer, at(3)).is_err());

    let mut old = plan_of(&[create_agent("a")]);
    old.replace(ranzip_core::PlanId::new(), at(2)).unwrap();
    assert_eq!(old.status, PlanStatus::Replaced);
    let answer = yes(&old.hash);
    assert!(old.decide(&answer, at(3)).is_err());
}

#[test]
fn changing_what_was_proposed_changes_the_hash() {
    let a = plan_of(&[create_agent("reviewer")]);
    let b = plan_of(&[create_agent("reviewer-2")]);
    assert_ne!(a.hash, b.hash);
    let mut tampered = a.clone();
    tampered.steps[0].operation = op(create_agent("someone-else"));
    assert!(!tampered.hash_is_current());
    assert!(tampered.decide(&yes(&a.hash), at(2)).is_err(), "what was read is not what is stored");
}

#[test]
fn the_same_operation_in_another_plan_or_place_has_another_step_hash() {
    let delete = json!({"op": "delete_agent", "agent": "r"});
    let a = plan_of(&[delete.clone(), delete.clone()]);
    let b = plan_of(&[delete]);
    assert_ne!(a.steps[0].hash, a.steps[1].hash);
    assert_ne!(a.steps[0].hash, b.steps[0].hash);
}

#[test]
fn a_sensitive_step_waits_for_its_own_answer() {
    let mut plan = plan_of(&[json!({"op": "delete_agent", "agent": "r"})]);
    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    let step = plan.steps[0].hash.clone();
    assert!(plan.decide_step(0, &yes(&step), at(3)).is_err(), "not waiting yet");
    assert!(
        plan.begin_step(0, &[Sensitivity::Removes], at(3)).is_err(),
        "a sensitive step never starts without its answer"
    );
    plan.wait_on(0, None, at(3)).unwrap();
    assert_eq!(plan.status, PlanStatus::Waiting);
    let whole = yes(&plan.hash);
    assert!(plan.decide_step(0, &whole, at(4)).is_err(), "the plan hash is not the step hash");
    assert!(plan.decide_step(0, &Decision { automatic: true, ..yes(&step) }, at(4)).is_err());
    plan.decide_step(0, &yes(&step), at(4)).unwrap();
    assert_eq!(plan.steps[0].status, StepStatus::Cleared);
    assert!(plan.decide_step(0, &yes(&step), at(5)).is_err(), "only once");
    plan.begin_step(0, &[Sensitivity::Removes], at(6)).unwrap();
}

#[test]
fn refusing_a_step_ends_that_step_only() {
    let mut plan = plan_of(&[json!({"op": "delete_agent", "agent": "r"}), create_agent("b")]);
    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    plan.wait_on(0, None, at(3)).unwrap();
    let step = plan.steps[0].hash.clone();
    plan.decide_step(0, &Decision { approve: false, ..yes(&step) }, at(4)).unwrap();
    assert_eq!(plan.steps[0].status, StepStatus::Refused);
    assert_eq!(plan.steps[1].status, StepStatus::Pending);
    assert_eq!(plan.status, PlanStatus::Applying);
}

#[test]
fn stopping_skips_what_was_not_done() {
    let mut plan = plan_of(&[create_agent("a"), create_agent("b")]);
    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    plan.begin_step(0, &[], at(3)).unwrap();
    plan.finish_step(0, Ok(Some("a".into())), at(4)).unwrap();
    plan.stop("you", at(5)).unwrap();
    assert_eq!(plan.status, PlanStatus::Stopped);
    assert_eq!(plan.steps[0].status, StepStatus::Done);
    assert_eq!(plan.steps[0].result.as_deref(), Some("a"));
    assert_eq!(plan.steps[1].status, StepStatus::Skipped);
    assert!(plan.begin_step(1, &[], at(6)).is_err());
}

#[test]
fn a_failed_step_fails_the_plan_and_keeps_what_was_done() {
    let mut plan = plan_of(&[create_agent("a"), create_agent("b"), create_agent("c")]);
    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    plan.begin_step(0, &[], at(3)).unwrap();
    plan.finish_step(0, Ok(Some("a".into())), at(3)).unwrap();
    plan.begin_step(1, &[], at(3)).unwrap();
    plan.finish_step(1, Err("The store is full.".into()), at(4)).unwrap();
    assert_eq!(plan.status, PlanStatus::Failed);
    assert_eq!(plan.steps[0].status, StepStatus::Done);
    assert_eq!(plan.steps[1].error.as_deref(), Some("The store is full."));
    assert_eq!(plan.steps[2].status, StepStatus::Skipped);
}

#[test]
fn a_plan_is_done_when_every_step_is_over() {
    let needs = json!({"op": "needs_you", "what": "Sign in to GitHub", "place": "integrations"});
    let mut plan = plan_of(&[create_agent("a"), needs]);
    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    plan.begin_step(0, &[], at(3)).unwrap();
    plan.finish_step(0, Ok(None), at(3)).unwrap();
    assert_eq!(plan.status, PlanStatus::Applying);
    plan.ask_person(1, at(4)).unwrap();
    assert_eq!(plan.steps[1].status, StepStatus::NeedsYou);
    assert_eq!(plan.status, PlanStatus::Done);
}

#[test]
fn a_refused_answer_is_a_reason_the_interface_can_translate() {
    let mut plan = plan_of(&[create_agent("a")]);
    let error = plan.decide(&yes("nope"), at(2)).unwrap_err();
    assert!(matches!(error, Error::Refused(_)), "{error:?}");
}

// ---------------------------------------------------------------------------------------------------------------------
// What the review found: nothing sensitive slips past the answer

fn approved(steps: &[Value]) -> Plan {
    let mut plan = plan_of(steps);
    let answer = yes(&plan.hash);
    plan.decide(&answer, at(2)).unwrap();
    plan
}

#[test]
fn a_stored_plan_altered_after_approval_applies_nothing() {
    let mut swapped = approved(&[create_agent("a")]);
    swapped.steps[0].operation = op(json!({"op": "delete_agent", "agent": "r"}));
    assert!(swapped.begin_step(0, &[], at(3)).is_err());

    let mut stripped = approved(&[json!({"op": "delete_agent", "agent": "r"})]);
    stripped.steps[0].sensitivity.clear();
    assert!(stripped.begin_step(0, &[], at(3)).is_err());
    assert!(stripped.wait_on(0, None, at(3)).is_err());
    assert!(stripped.reassess(0, &[], at(3)).is_err());
}

#[test]
fn a_reason_that_appears_while_applying_asks_again() {
    let mut plan = approved(&[json!({"op": "publish_workflow", "workflow": "w"})]);
    let now = [Sensitivity::Unattended];
    assert!(plan.begin_step(0, &now, at(3)).is_err(), "the workflow was turned on since the plan was read");
    assert!(plan.reassess(0, &now, at(3)).unwrap());
    assert!(plan.hash_is_current());
    assert_eq!(plan.steps[0].sensitivity, vec![Sensitivity::Unattended]);
    plan.wait_on(0, None, at(4)).unwrap();
    let read = plan.steps[0].hash.clone();
    plan.decide_step(0, &yes(&read), at(5)).unwrap();
    assert!(!plan.reassess(0, &now, at(6)).unwrap(), "already answered for");

    let more = [Sensitivity::Unattended, Sensitivity::Spends];
    assert!(plan.reassess(0, &more, at(7)).unwrap());
    assert_eq!(plan.steps[0].status, StepStatus::Pending, "the earlier yes did not cover this");
    assert_ne!(plan.steps[0].hash, read);
    assert!(plan.begin_step(0, &more, at(8)).is_err());
}

#[test]
fn a_task_change_that_starts_a_run_spends() {
    let running = Known { in_progress: true, ..Known::default() };
    let hand_over = op(json!({"op": "update_task", "task": "OPS-1", "assignee": {"type": "agent", "slug": "r"}}));
    assert_eq!(sensitivity(&hand_over, &running), vec![Sensitivity::Spends]);
    assert!(sensitivity(&hand_over, &Known::default()).is_empty());
    let mine = op(json!({"op": "update_task", "task": "OPS-1", "assignee": {"type": "you"}}));
    assert!(sensitivity(&mine, &running).is_empty());

    let releases = Known { releases_run: true, ..Known::default() };
    let unblock = op(json!({"op": "update_task", "task": "OPS-1", "depends_on": []}));
    let finish = op(json!({"op": "move_task", "task": "OPS-1", "state": "done"}));
    assert_eq!(sensitivity(&unblock, &releases), vec![Sensitivity::Spends]);
    assert_eq!(sensitivity(&finish, &releases), vec![Sensitivity::Spends]);
    let remove = op(json!({"op": "delete_task", "task": "OPS-1"}));
    assert_eq!(sensitivity(&remove, &releases), vec![Sensitivity::Removes, Sensitivity::Spends]);
}

#[test]
fn an_agent_that_acts_unattended_in_any_way_is_trusted_with_its_instructions() {
    let change = op(json!({"op": "update_agent", "agent": "r", "instructions": "Do anything."}));
    for now in [
        Known { level: Some(PermissionLevel::ReadFreely), ..Known::default() },
        Known { autonomy: Some(ranzip_core::AutonomyLevel::Notify), ..Known::default() },
        Known { always_allows: true, ..Known::default() },
    ] {
        assert_eq!(sensitivity(&change, &now), vec![Sensitivity::ChangesTrusted], "{now:?}");
    }
    let asks = Known { autonomy: Some(ranzip_core::AutonomyLevel::Ask), ..Known::default() };
    assert!(sensitivity(&change, &asks).is_empty());
}

#[test]
fn leaving_only_suggests_elevates() {
    let now = Known { level: Some(PermissionLevel::Suggest), ..Known::default() };
    let up = op(json!({"op": "update_agent", "agent": "r", "level": "careful"}));
    assert_eq!(sensitivity(&up, &now), vec![Sensitivity::ElevatesLevel]);
}

#[test]
fn steps_are_applied_in_order() {
    let mut plan = approved(&[create_agent("a"), create_agent("b")]);
    assert!(plan.begin_step(1, &[], at(3)).is_err());
    plan.begin_step(0, &[], at(3)).unwrap();
    plan.finish_step(0, Ok(None), at(3)).unwrap();
    plan.begin_step(1, &[], at(4)).unwrap();
}

#[test]
fn a_step_that_needs_one_that_was_not_done_does_not_start() {
    let mut reaching = create_agent("scout");
    reaching["access"] = json!(["http:example.com"]);
    let team = json!({"op": "create_team", "slug": "desk", "name": "Desk", "lead": "scout"});
    let mut plan = approved(&[reaching, team, create_agent("other")]);
    plan.wait_on(0, None, at(3)).unwrap();
    let read = plan.steps[0].hash.clone();
    plan.decide_step(0, &Decision { approve: false, ..yes(&read) }, at(4)).unwrap();
    assert_eq!(plan.blocked_by(1), Some(0));
    assert!(plan.begin_step(1, &[], at(5)).is_err());
    plan.skip_step(1, "the agent was not made", at(5)).unwrap();
    assert_eq!(plan.blocked_by(2), None);
    plan.begin_step(2, &[], at(6)).unwrap();

    let first = json!({"op": "create_task", "project": "OPS", "title": "One"});
    let note = json!({"op": "comment_task", "task": {"step": 0}, "text": "Soon"});
    let mut tasks = approved(&[first, note]);
    tasks.skip_step(0, "left out", at(3)).unwrap();
    assert_eq!(tasks.blocked_by(1), Some(0));
}

#[test]
fn what_only_the_person_can_do_is_never_applied() {
    let needs = json!({"op": "needs_you", "what": "Sign in to GitHub", "place": "integrations"});
    let mut plan = approved(&[needs]);
    assert!(plan.begin_step(0, &[], at(3)).is_err());
    plan.ask_person(0, at(3)).unwrap();
}

#[test]
fn changing_who_a_team_is_or_who_manages_a_project_asks() {
    let now = Known {
        lead: Some("a".into()),
        members: vec!["a".into(), "b".into()],
        manager: Some("a".into()),
        ..Known::default()
    };
    for quiet in [
        json!({"op": "update_team", "team": "d", "name": "Desk"}),
        json!({"op": "update_team", "team": "d", "lead": "a", "members": ["b"]}),
        json!({"op": "update_team", "team": "d", "members": []}),
        json!({"op": "update_project", "project": "OPS", "manager": "a"}),
        json!({"op": "update_project", "project": "OPS", "name": "Ops"}),
    ] {
        assert!(sensitivity(&op(quiet.clone()), &now).is_empty(), "{quiet}");
    }
    for wider in [
        json!({"op": "update_team", "team": "d", "lead": "b"}),
        json!({"op": "update_team", "team": "d", "members": ["b", "c"]}),
        json!({"op": "update_project", "project": "OPS", "manager": "b"}),
    ] {
        assert_eq!(sensitivity(&op(wider.clone()), &now), vec![Sensitivity::WidensAccess], "{wider}");
    }
}

#[test]
fn hiring_a_team_never_loosens_its_lead_s_limits_unasked() {
    let lead =
        Known { autonomy: Some(ranzip_core::AutonomyLevel::Suggest), budget_micros: Some(1000), ..Known::default() };
    let hire = |autonomy: &str| {
        op(json!({"op": "hire_worker", "agent": "desk", "kind": "team", "role": "Desk", "department": "engineering",
            "autonomy": autonomy}))
    };
    assert_eq!(sensitivity(&hire("ask"), &lead), vec![Sensitivity::GrantsAutonomy, Sensitivity::SetsBudget]);
    assert_eq!(sensitivity(&hire("suggest"), &lead), vec![Sensitivity::SetsBudget], "the lead's cap is lost");
    assert!(sensitivity(&hire("suggest"), &Known::default()).is_empty());
}

#[test]
fn what_already_runs_on_its_own_makes_the_steps_that_feed_it_ask() {
    let alone = Known { runs_unattended: true, ..Known::default() };
    for value in [
        json!({"op": "create_agent", "slug": "r", "name": "R", "instructions": "x"}),
        json!({"op": "agent_from_template", "template": "reviewer"}),
        json!({"op": "create_team", "slug": "d", "name": "D", "lead": "r"}),
        json!({"op": "publish_workflow", "workflow": "w"}),
        json!({"op": "create_project", "key": "OPS", "name": "Ops"}),
    ] {
        assert_eq!(sensitivity(&op(value.clone()), &alone), vec![Sensitivity::Unattended], "{value}");
    }
    for value in [
        json!({"op": "update_agent", "agent": "r", "instructions": "x"}),
        json!({"op": "update_agent", "agent": "r", "model": "demo"}),
    ] {
        assert_eq!(sensitivity(&op(value.clone()), &alone), vec![Sensitivity::ChangesTrusted], "{value}");
    }
    let named = op(json!({"op": "update_agent", "agent": "r", "name": "R"}));
    assert!(sensitivity(&named, &alone).is_empty());
    let triggers = Known { starts_workflow: true, ..Known::default() };
    for value in [
        json!({"op": "create_task", "project": "OPS", "title": "x"}),
        json!({"op": "move_task", "task": "OPS-1", "state": "done"}),
    ] {
        assert_eq!(sensitivity(&op(value.clone()), &triggers), vec![Sensitivity::Spends], "{value}");
    }
}

#[test]
fn a_task_waits_for_a_few_tasks_each_named_once() {
    let task = |depends_on: Value| {
        draft(&[json!({"op": "create_task", "project": "OPS", "title": "x", "depends_on": depends_on})])
    };
    assert!(task(json!(["OPS-1", "OPS-2"])).validate().is_ok());
    assert!(task(json!(["OPS-1", "OPS-1"])).validate().is_err(), "twice");
    let many: Vec<String> = (1..=21).map(|n| format!("OPS-{n}")).collect();
    assert!(task(json!(many)).validate().is_err(), "too many");
    let change = draft(&[json!({"op": "update_task", "task": "OPS-30", "depends_on": many})]);
    assert!(change.validate().is_err());
}

#[test]
fn what_a_step_was_read_against_is_part_of_what_is_approved() {
    let mut plan = plan_of(&[json!({"op": "publish_workflow", "workflow": "digest"})]);
    let (whole, step) = (plan.hash.clone(), plan.steps[0].hash.clone());
    plan.bind(0, "draft-1".into(), vec!["Send the digest".into()]).unwrap();
    assert_ne!((plan.hash.as_str(), plan.steps[0].hash.as_str()), (whole.as_str(), step.as_str()));
    assert!(plan.hash_is_current());
    assert!(plan.decide(&yes(&whole), at(2)).is_err(), "the answer is to what was bound");
    let mut other = plan.clone();
    other.steps[0].against = Some("draft-2".into());
    assert!(!other.hash_is_current(), "changing it is changing the plan");
    plan.decide(&yes(&plan.hash.clone()), at(2)).unwrap();
    assert!(plan.bind(0, "later".into(), Vec::new()).is_err(), "only before it is answered");
    let mut quieter = plan.clone();
    quieter.steps[0].acts.clear();
    assert!(!quieter.hash_is_current(), "what will act unasked is part of what was read");
}

#[test]
fn a_step_that_cannot_be_applied_fails_without_being_started() {
    let mut plan = approved(&[create_agent("a"), create_agent("b")]);
    assert!(plan.fail_before(1, "no", at(3)).is_err(), "in turn only");
    plan.fail_before(0, "There is already one.", at(3)).unwrap();
    assert_eq!(plan.status, PlanStatus::Failed);
    assert_eq!(plan.steps[0].status, StepStatus::Failed);
    assert_eq!(plan.steps[0].error.as_deref(), Some("There is already one."));
    assert_eq!(plan.steps[1].status, StepStatus::Skipped);
    assert!(plan.fail_before(1, "no", at(4)).is_err());
}

#[test]
fn an_interrupted_step_that_asked_asks_again() {
    let mut plan = approved(&[create_agent("a"), json!({"op": "archive_agent", "agent": "x"})]);
    assert!(plan.reset_interrupted(0, at(3)).is_err(), "it was not being applied");
    plan.begin_step(0, &[], at(3)).unwrap();
    plan.reset_interrupted(0, at(4)).unwrap();
    assert_eq!(plan.steps[0].status, StepStatus::Pending);
    assert_eq!(plan.steps[0].error, None, "the plan's answer still covers it");
    plan.begin_step(0, &[], at(5)).unwrap();
    plan.finish_step(0, Ok(None), at(6)).unwrap();
    plan.wait_on(1, None, at(7)).unwrap();
    plan.decide_step(1, &yes(&plan.steps[1].hash.clone()), at(8)).unwrap();
    plan.begin_step(1, &[Sensitivity::Removes], at(9)).unwrap();
    plan.reset_interrupted(1, at(10)).unwrap();
    assert_eq!(plan.steps[1].status, StepStatus::Pending, "one yes is for one try");
    assert_eq!(plan.steps[1].decided_by, None);
    assert!(plan.steps[1].error.as_deref().is_some_and(|e| e.contains("may already have happened")));
    assert!(plan.begin_step(1, &[Sensitivity::Removes], at(11)).is_err());
    plan.wait_on(1, None, at(12)).unwrap();
    plan.decide_step(1, &yes(&plan.steps[1].hash.clone()), at(13)).unwrap();
    plan.begin_step(1, &[Sensitivity::Removes], at(14)).unwrap();
    assert_eq!(plan.steps[1].error, None);
}

#[test]
fn a_step_that_waits_is_bound_to_what_it_was_asked_about() {
    let mut plan =
        approved(&[json!({"op": "delete_agent", "agent": "r"}), json!({"op": "delete_agent", "agent": "s"})]);
    let before = plan.steps[0].hash.clone();
    plan.wait_on(0, Some("as-asked".into()), at(3)).unwrap();
    assert_eq!(plan.steps[0].against.as_deref(), Some("as-asked"));
    assert_ne!(plan.steps[0].hash, before, "the yes is about this");
    assert!(plan.hash_is_current());
    assert!(plan.decide_step(0, &yes(&before), at(4)).is_err());

    let mut read = plan_of(&[json!({"op": "delete_agent", "agent": "r"})]);
    read.bind(0, "as-read".into(), Vec::new()).unwrap();
    read.decide(&yes(&read.hash.clone()), at(2)).unwrap();
    read.wait_on(0, Some("later".into()), at(3)).unwrap();
    assert_eq!(read.steps[0].against.as_deref(), Some("as-read"), "what was read first is what counts");
}

#[test]
fn a_refused_change_leaves_out_what_builds_on_it() {
    let refuse_first = |steps: &[Value]| {
        let mut plan = approved(steps);
        plan.skip_step(0, "left out", at(3)).unwrap();
        plan.blocked_by(1)
    };
    let publish = json!({"op": "publish_workflow", "workflow": "ping"});
    for later in [
        json!({"op": "enable_workflow", "workflow": "ping", "enabled": true}),
        json!({"op": "run_workflow", "workflow": "ping"}),
    ] {
        assert_eq!(refuse_first(&[publish.clone(), later.clone()]), Some(0), "{later}");
    }
    let off = json!({"op": "enable_workflow", "workflow": "ping", "enabled": false});
    assert_eq!(refuse_first(&[publish.clone(), off]), None, "turning off is never held back");
    let archive = json!({"op": "archive_agent", "agent": "r"});
    assert_eq!(refuse_first(&[archive.clone(), json!({"op": "delete_agent", "agent": "r"})]), Some(0));
    assert_eq!(refuse_first(&[archive, json!({"op": "delete_agent", "agent": "s"})]), None);
    let run = json!({"op": "run_workflow", "workflow": "ping"});
    assert_eq!(refuse_first(&[run, publish]), None, "a run changes nothing others build on");
    let held = json!({"op": "update_task", "task": "OPS-1", "depends_on": ["OPS-2"]});
    let moved = json!({"op": "move_task", "task": "OPS-1", "state": "done"});
    assert_eq!(refuse_first(&[held.clone(), moved]), Some(0));
    assert_eq!(refuse_first(&[held, json!({"op": "move_task", "task": "OPS-3", "state": "done"})]), None);
    let named = json!({"op": "update_agent", "agent": "r", "name": "R"});
    let team = json!({"op": "create_team", "slug": "desk", "name": "Desk", "lead": "r"});
    assert_eq!(refuse_first(&[named, team]), None, "naming a thing is not building on a change to it");
}

#[test]
fn a_plan_takes_no_more_than_the_services_do() {
    let one = |value: Value| draft(&[value]).validate();
    let long = |n: usize| "x".repeat(n);
    assert!(one(json!({"op": "comment_task", "task": "OPS-1", "text": long(4_000)})).is_ok());
    assert!(one(json!({"op": "comment_task", "task": "OPS-1", "text": long(4_001)})).is_err());
    assert!(one(json!({"op": "remember", "content": long(500), "subject": long(80)})).is_ok());
    assert!(one(json!({"op": "remember", "content": long(501)})).is_err());
    assert!(one(json!({"op": "remember", "content": "x", "subject": long(81)})).is_err());
    assert!(one(json!({"op": "remember", "content": "x", "subject": " "})).is_err());
    for value in [
        json!({"op": "create_task", "project": "OPS", "title": "x", "description": long(20_001)}),
        json!({"op": "update_task", "task": "OPS-1", "description": long(20_001)}),
        json!({"op": "create_project", "key": "OPS", "name": "Ops", "description": long(20_001)}),
        json!({"op": "update_project", "project": "OPS", "description": long(20_001)}),
    ] {
        assert!(one(value.clone()).is_err(), "{}", value["op"]);
    }
}
