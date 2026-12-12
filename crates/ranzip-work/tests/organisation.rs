//! The organisation of a piece of work (ADR-0097) and the model of its coordinator (ADR-0098): where the arrangement of the agents comes
//! from, what the coordinator reads and the planner is told, who may change it, and how a round chooses its model.

mod common;

use std::sync::Arc;

use async_trait::async_trait;
use common::{request, world};
use ranzip_core::{
    ActivityStatus, AgentSlug, AllocationRequest, Choice, Member, ModelAllocator, ModelClass, Organisation, Rank,
    Structure, TenantId, Why,
};
use ranzip_work::WorkSettings;

fn slug(s: &str) -> AgentSlug {
    AgentSlug::new(s).unwrap()
}

fn member(agent: &str, rank: Rank, boss: Option<&str>, what: &str) -> Member {
    Member { agent: slug(agent), rank, reports_to: boss.map(slug), class: None, responsibility: what.into() }
}

/// An organisation that has the coder over the reviewer.
struct Firm;

#[async_trait]
impl Organisation for Firm {
    async fn structure(&self, _tenant: &TenantId, agents: &[String]) -> Option<Structure> {
        let has = |a: &str| agents.iter().any(|x| x == a);
        let mut members = Vec::new();
        if has("coder") {
            members.push(member("coder", Rank::Specialist, None, "writes the change"));
        }
        if has("reviewer") {
            members.push(member("reviewer", Rank::Operational, Some("coder"), "reads what the coder wrote"));
        }
        Some(Structure { members, derived: true })
    }
}

#[tokio::test]
async fn a_piece_of_work_gets_the_arrangement_the_organisation_has_and_the_coordinator_and_planner_are_told() {
    let w = world(vec![]).await;
    w.service.set_organisation(Some(Arc::new(Firm)));
    let work = w.service.create(request(&w)).await.unwrap();
    let structure = work.structure.clone().expect("derived from the organisation");
    assert!(structure.derived);
    assert_eq!(structure.members.len(), 2);

    let new = w.service.round_request(&work, 1).await.unwrap();
    assert!(new.request.prompt.contains("ORGANISATION"), "{}", new.request.prompt);
    assert!(
        new.request
            .prompt
            .contains("reviewer (operational, economy models, reports to coder): reads what the coder wrote"),
        "{}",
        new.request.prompt
    );
    // The planner reads the classes from the run's labels, never from what a model says.
    assert_eq!(
        new.request.metadata.get("alloc.structure").map(String::as_str),
        Some("coder=specialist,reviewer=operational")
    );
}

#[tokio::test]
async fn a_person_who_gives_an_arrangement_gets_it_and_one_that_names_other_agents_or_circles_is_refused() {
    let w = world(vec![]).await;
    w.service.set_organisation(Some(Arc::new(Firm)));
    let mut given = request(&w);
    given.structure = Some(Structure {
        members: vec![
            member("reviewer", Rank::Strategic, None, ""),
            member("coder", Rank::Operational, Some("reviewer"), ""),
        ],
        derived: false,
    });
    let work = w.service.create(given).await.unwrap();
    assert_eq!(work.structure.as_ref().unwrap().member(&slug("reviewer")).unwrap().rank, Rank::Strategic);
    assert!(!work.structure.as_ref().unwrap().derived, "the organisation's arrangement was not used");

    let mut outside = request(&w);
    outside.structure = Some(Structure { members: vec![member("ghost", Rank::Specialist, None, "")], derived: false });
    let why = w.service.create(outside).await.unwrap_err().to_string();
    assert!(why.contains("not one of the agents"), "{why}");
    let mut circle = request(&w);
    circle.structure = Some(Structure {
        members: vec![
            member("coder", Rank::Specialist, Some("reviewer"), ""),
            member("reviewer", Rank::Specialist, Some("coder"), ""),
        ],
        derived: false,
    });
    assert!(w.service.create(circle).await.is_err());
}

#[tokio::test]
async fn the_coordinator_rearranges_only_the_agents_of_the_envelope_and_it_is_on_the_record_and_takes_effect_next_round()
 {
    let w = world(vec![]).await;
    w.service.set_organisation(Some(Arc::new(Firm)));
    let work = w.service.create(request(&w)).await.unwrap();

    let promoted = Structure {
        members: vec![
            member("coder", Rank::Strategic, None, "decides"),
            member("reviewer", Rank::Specialist, Some("coder"), ""),
        ],
        derived: false,
    };
    assert_eq!(w.service.organise(work.id, promoted).await.unwrap(), 2);
    let after = w.service.get(work.id).await.unwrap();
    let structure = after.structure.as_ref().unwrap();
    assert!(!structure.derived, "a person or the coordinator set it");
    assert_eq!(structure.class_of("coder"), Some(ModelClass::Advanced), "a rank's class when none was set");
    let next = w.service.round_request(&after, 2).await.unwrap();
    assert_eq!(
        next.request.metadata.get("alloc.structure").map(String::as_str),
        Some("coder=strategic,reviewer=specialist")
    );

    // An agent the envelope does not name cannot be brought in, and nothing changes.
    let outside = Structure { members: vec![member("stranger", Rank::Strategic, None, "")], derived: false };
    assert!(w.service.organise(work.id, outside).await.unwrap_err().to_string().contains("not one of the agents"));
    assert_eq!(w.service.get(work.id).await.unwrap().structure, after.structure);
    // A change of the arrangement is no change of the envelope: what a person approved is what it was.
    assert_eq!(w.service.get(work.id).await.unwrap().envelope_hash, work.envelope_hash);
}

#[tokio::test]
async fn the_balance_of_the_work_is_in_what_the_coordinator_reads() {
    let w = world(vec![]).await;
    w.service.set_organisation(Some(Arc::new(Firm)));
    let work = w.service.create(request(&w)).await.unwrap();
    let busy: Vec<ranzip_core::Activity> = (1..=4)
        .map(|id| ranzip_core::Activity {
            id,
            title: format!("part {id}"),
            owner: Some("coder".into()),
            status: ActivityStatus::Doing,
            depends_on: vec![],
            note: None,
        })
        .collect();
    w.service.record_activities(work.id, busy).await.unwrap();
    let work = w.service.get(work.id).await.unwrap();
    let new = w.service.round_request(&work, 2).await.unwrap();
    assert!(new.request.prompt.contains("BALANCE"), "{}", new.request.prompt);
    assert!(new.request.prompt.contains("coder has 4 activities that are not done"));
    assert!(new.request.prompt.contains("reviewer has nothing to do"));
}

/// Chooses the advanced model and remembers what was asked.
struct Strategist {
    allocated: bool,
    asked: parking_lot::Mutex<Vec<(Option<Rank>, String)>>,
}

#[async_trait]
impl ModelAllocator for Strategist {
    async fn allocate(&self, request: &AllocationRequest<'_>) -> Option<Choice> {
        self.asked.lock().push((request.rank, format!("{:?}/{:?}", request.profile.kind, request.profile.complexity)));
        Some(Choice {
            selector: "big-model".into(),
            class: ModelClass::Advanced,
            reasons: vec![Why::Rank { rank: Rank::Strategic }],
            allocated: self.allocated,
        })
    }
}

#[tokio::test]
async fn the_coordinators_model_is_chosen_for_planning_unless_a_person_named_one() {
    let w = world(vec![]).await;
    let work = w.service.create(request(&w)).await.unwrap();
    let chooser = Arc::new(Strategist { allocated: true, asked: Default::default() });
    w.service.set_allocator(Some(chooser.clone()));

    // The world names "demo": a person's choice is never replaced.
    let named = w.service.round_request(&work, 1).await.unwrap();
    assert_eq!(named.request.model, "demo");
    assert!(chooser.asked.lock().is_empty());

    // With none named, the allocator chooses, as a strategic member planning, and the reasons go with the run.
    w.service.set_settings(WorkSettings { model: None, max_iterations: 20 });
    let first = w.service.round_request(&work, 1).await.unwrap();
    assert_eq!(first.request.model, "big-model");
    assert_eq!(first.request.metadata.get("alloc.auto").map(String::as_str), Some("1"));
    assert_eq!(first.request.metadata.get("alloc.class").map(String::as_str), Some("advanced"));
    let _ = w.service.round_request(&work, 2).await.unwrap();
    let asked = chooser.asked.lock().clone();
    assert_eq!(asked[0], (Some(Rank::Strategic), "Plan/High".to_string()), "the first round is the hardest");
    assert_eq!(asked[1], (Some(Rank::Strategic), "Plan/Medium".to_string()));

    // An answer that is not an allocation leaves the default model.
    w.service.set_allocator(Some(Arc::new(Strategist { allocated: false, asked: Default::default() })));
    let plain = w.service.round_request(&work, 3).await.unwrap();
    assert_eq!(plain.request.model, "default");
    assert!(!plain.request.metadata.contains_key("alloc.auto"));
}

#[tokio::test]
async fn the_coordinators_own_tool_arranges_the_agents_without_asking_and_refuses_what_the_envelope_does_not_name() {
    use common::until;
    use ranzip_core::{RoundState, WorkStatus};
    use ranzip_sim::Turn;
    use serde_json::json;

    let w = world(vec![
        // An agent the envelope does not name: refused, and the coordinator goes on.
        Turn::call("work.organise", json!({"members": [{"agent": "stranger", "rank": "strategic"}]})),
        Turn::call(
            "work.organise",
            json!({"members": [
                {"agent": "coder", "rank": "strategic", "responsibility": "decides and writes"},
                {"agent": "reviewer", "rank": "operational", "class": "economy", "reports_to": "coder"}
            ]}),
        ),
        Turn::call("work.deliver", json!({"summary": "Nothing to change; arranged the agents.", "evidence": []})),
        Turn::Say("Arranged.".into()),
    ])
    .await;
    // A research piece of work needs no command as proof.
    let mut ask = request(&w);
    ask.kind = ranzip_core::WorkKind::Research;
    ask.repository = None;
    let work = w.service.create(ask).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    assert_eq!(done.rounds[0].state, RoundState::Done);
    let structure = done.structure.as_ref().expect("the coordinator arranged it");
    assert!(!structure.derived);
    assert_eq!(structure.class_of("coder"), Some(ModelClass::Advanced));
    assert_eq!(structure.class_of("reviewer"), Some(ModelClass::Economy));
    assert!(structure.member(&slug("reviewer")).unwrap().reports_to.as_ref().is_some_and(|b| b.as_str() == "coder"));
    // It is on the record.
    let notes: Vec<String> = w.service.events(work.id, 0, 100).await.unwrap().into_iter().map(|e| e.text).collect();
    assert!(notes.iter().any(|n| n.contains("2 members arranged")), "{notes:?}");
}

#[tokio::test]
async fn the_coordinator_may_lower_a_class_or_leave_it_but_never_raise_it_and_the_journal_says_what_changed() {
    let w = world(vec![]).await;
    w.service.set_organisation(Some(Arc::new(Firm)));
    let work = w.service.create(request(&w)).await.unwrap();

    // The reviewer is operational, so it works with economy models: asking for advanced is refused and nothing changes.
    let mut greedy = work.structure.clone().unwrap();
    greedy.members.iter_mut().find(|m| m.agent.as_str() == "reviewer").unwrap().class = Some(ModelClass::Advanced);
    let why = w.service.organise(work.id, greedy).await.unwrap_err().to_string();
    assert!(why.contains("Only a person can give it advanced"), "{why}");
    assert_eq!(w.service.get(work.id).await.unwrap().structure, work.structure);

    // Lowering, and asking for what it has, are fine.
    let mut lowered = work.structure.clone().unwrap();
    lowered.members.iter_mut().find(|m| m.agent.as_str() == "coder").unwrap().class = Some(ModelClass::Economy);
    lowered.members.iter_mut().find(|m| m.agent.as_str() == "reviewer").unwrap().class = Some(ModelClass::Economy);
    w.service.organise(work.id, lowered).await.unwrap();
    let notes: Vec<String> = w.service.events(work.id, 0, 100).await.unwrap().into_iter().map(|e| e.text).collect();
    assert!(
        notes.iter().any(|n| n.contains("coder: specialist/economy") && n.contains("reviewer: operational/economy")),
        "{notes:?}"
    );
    // A person's own arrangement, given when the work was made, may give more.
    let mut rich = request(&w);
    rich.structure = Some(Structure {
        members: vec![Member { class: Some(ModelClass::Advanced), ..member("reviewer", Rank::Operational, None, "") }],
        derived: false,
    });
    assert!(w.service.create(rich).await.is_ok());
}

#[tokio::test]
async fn an_empty_arrangement_says_nothing_and_one_a_person_gave_is_never_labelled_as_derived() {
    let w = world(vec![]).await;
    w.service.set_organisation(Some(Arc::new(Firm)));
    let mut empty = request(&w);
    empty.structure = Some(Structure { members: vec![], derived: false });
    let work = w.service.create(empty).await.unwrap();
    assert!(work.structure.as_ref().is_some_and(|s| s.derived && s.members.len() == 2), "the organisation's was used");

    let mut false_label = request(&w);
    false_label.structure =
        Some(Structure { members: vec![member("coder", Rank::Specialist, None, "")], derived: true });
    let work = w.service.create(false_label).await.unwrap();
    assert!(!work.structure.unwrap().derived);
}

#[tokio::test]
async fn the_coordinator_records_problems_and_verifies_one_only_with_a_command_that_ran_after_the_fix() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    use common::until;
    use ranzip_core::{ProblemStatus, Severity, WorkStatus};
    use ranzip_sim::Turn;
    use serde_json::json;

    let w = world(vec![
        Turn::call(
            "work.problem",
            json!({"action": "record", "text": "Login accepts any password", "severity": "critical", "owner": "coder"}),
        ),
        // No fix yet, and a command that is not one of this round's: both refused.
        Turn::call("work.problem", json!({"action": "update", "id": 1, "status": "fixed"})),
        Turn::call("work.problem", json!({"action": "update", "id": 1, "fix": "Compare hashes", "status": "fixed"})),
        Turn::call("work.problem", json!({"action": "update", "id": 1, "status": "verified"})),
        Turn::call(
            "work.problem",
            json!({"action": "update", "id": 1, "status": "verified", "retest_call": "call_9_9"}),
        ),
        Turn::call("exec.run", json!({"program": "echo", "args": ["retest"]})),
        Turn::call(
            "work.problem",
            json!({"action": "update", "id": 1, "status": "verified", "retest_call": "call_6_0"}),
        ),
        Turn::call("work.problem", json!({"action": "update", "id": 4, "status": "fixed"})),
        Turn::call("work.deliver", json!({"summary": "Fixed the login.", "evidence": ["call_6_0"]})),
        Turn::Say("Done.".into()),
    ])
    .await;
    let work = w.service.create(request(&w)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status == WorkStatus::Done).await;
    assert_eq!(done.problems.len(), 1);
    let problem = &done.problems[0];
    assert_eq!((problem.id, problem.severity, problem.owner.as_deref()), (1, Severity::Critical, Some("coder")));
    assert_eq!(problem.status, ProblemStatus::Verified);
    let retest = problem.retest.as_ref().expect("read from the record of the run");
    assert_eq!((retest.exit_code, retest.call_id.as_str()), (0, "call_6_0"));
    assert_eq!(retest.command.first().map(String::as_str), Some("echo"));
    let notes: Vec<String> = w.service.events(work.id, 0, 100).await.unwrap().into_iter().map(|e| e.text).collect();
    assert!(notes.iter().any(|n| n.contains("Problem 1 is verified")), "{notes:?}");
}
