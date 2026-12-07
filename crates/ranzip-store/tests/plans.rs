//! Contract tests for the plan store (ADR-0090): a plan is kept as it was proposed, listed newest first, written only for the
//! revision that was read, kept apart by tenant, bounded, and never holds a secret.

use ranzip_core::plan::{Decision, Known, MAX_PLANS, Plan, PlanDraft, PlanFilter, PlanStatus, PlanStore, sensitivity};
use ranzip_core::{ConversationId, Error, ExecutionId, TenantId, Timestamp};
use ranzip_store::SqlitePlanStore;
use serde_json::json;

fn conversation(name: &str) -> ConversationId {
    ConversationId::new(name).unwrap()
}

fn plan_for(tenant: &TenantId, chat: &str, instructions: &str, at: i64) -> Plan {
    let draft: PlanDraft = serde_json::from_value(json!({
        "title": "A reviewer",
        "steps": [{"operation": {"op": "create_agent", "slug": "reviewer", "name": "Reviewer", "instructions": instructions}}],
    }))
    .unwrap();
    draft.validate().unwrap();
    let reasons = draft.steps.iter().map(|s| sensitivity(&s.operation, &Known::default())).collect();
    Plan::propose(tenant.clone(), conversation(chat), ExecutionId::new(), draft, reasons, Timestamp(at))
}

fn plan(chat: &str, at: i64) -> Plan {
    plan_for(&TenantId::local(), chat, "Review code.", at)
}

fn answer(plan: &Plan, approve: bool) -> Decision {
    Decision { approve, hash: plan.hash.clone(), by: "you".into(), automatic: false }
}

fn code(error: Error) -> &'static str {
    match error {
        Error::Refused(reason) => reason.code,
        other => panic!("not a refusal: {other:?}"),
    }
}

#[tokio::test]
async fn a_plan_is_kept_as_it_was_proposed() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let mine = plan("chat", 1);
    store.insert_plan(&mine).await.unwrap();
    let kept = store.plan(&mine.tenant, mine.id).await.unwrap().unwrap();
    assert_eq!(kept, mine);
    assert!(kept.hash_is_current());
    assert!(store.insert_plan(&mine).await.is_err(), "one plan for one id");
}

#[tokio::test]
async fn plans_are_listed_newest_first_by_conversation_and_by_what_is_open() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let me = TenantId::local();
    let (old, newer, other) = (plan("chat", 1), plan("chat", 2), plan("elsewhere", 3));
    for each in [&old, &newer, &other] {
        store.insert_plan(each).await.unwrap();
    }
    let mut refused = store.plan(&me, old.id).await.unwrap().unwrap();
    let no = answer(&refused, false);
    refused.decide(&no, Timestamp(4)).unwrap();
    store.save_plan(&mut refused).await.unwrap();

    let ids = |plans: Vec<Plan>| plans.into_iter().map(|p| p.id).collect::<Vec<_>>();
    let all = store.plans(&me, &PlanFilter::default()).await.unwrap();
    assert_eq!(ids(all), [other.id, newer.id, old.id]);
    let here = PlanFilter { conversation: Some(conversation("chat")), ..PlanFilter::default() };
    assert_eq!(ids(store.plans(&me, &here).await.unwrap()), [newer.id, old.id]);
    let open = PlanFilter { open: true, ..PlanFilter::default() };
    assert_eq!(ids(store.plans(&me, &open).await.unwrap()), [other.id, newer.id]);
    let one = PlanFilter { limit: 1, ..PlanFilter::default() };
    assert_eq!(ids(store.plans(&me, &one).await.unwrap()), [other.id]);
}

#[tokio::test]
async fn a_write_goes_through_only_for_the_revision_it_read() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let proposed = plan("chat", 1);
    store.insert_plan(&proposed).await.unwrap();
    let me = &proposed.tenant;
    let mut mine = store.plan(me, proposed.id).await.unwrap().unwrap();
    let mut theirs = mine.clone();

    let yes = answer(&mine, true);
    mine.decide(&yes, Timestamp(2)).unwrap();
    store.save_plan(&mut mine).await.unwrap();
    assert_eq!(mine.revision, 1);
    let no = answer(&theirs, false);
    theirs.decide(&no, Timestamp(3)).unwrap();
    assert_eq!(code(store.save_plan(&mut theirs).await.unwrap_err()), "plan.changed");
    let kept = store.plan(me, proposed.id).await.unwrap().unwrap();
    assert_eq!((kept.status, kept.revision), (PlanStatus::Approved, 1));

    mine.stop("you", Timestamp(4)).unwrap();
    store.save_plan(&mut mine).await.unwrap();
    assert_eq!(mine.revision, 2);
    assert!(matches!(store.save_plan(&mut plan("chat", 5)).await, Err(Error::Missing(_))), "never inserted");
}

#[tokio::test]
async fn tenants_never_mix() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let mine = plan("chat", 1);
    store.insert_plan(&mine).await.unwrap();
    let other = TenantId::new("other").unwrap();
    assert!(store.plan(&other, mine.id).await.unwrap().is_none());
    assert!(store.plans(&other, &PlanFilter::default()).await.unwrap().is_empty());
    assert_eq!(store.delete_plans(&other, &conversation("chat")).await.unwrap(), 0);
    let mut stolen = mine.clone();
    stolen.tenant = other;
    assert!(store.save_plan(&mut stolen).await.is_err());
}

#[tokio::test]
async fn a_plan_holding_something_like_a_secret_is_not_kept() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let me = TenantId::local();
    let leaky = plan_for(&me, "chat", "Sign in with sk-abcdefghijklmnopqrstuvwxyz012345 first.", 1);
    let refused = store.insert_plan(&leaky).await.unwrap_err();
    assert!(matches!(&refused, Error::InvalidInput(text) if text.contains("secret")), "{refused:?}");
    assert!(!refused.to_string().contains("sk-abc"), "the refusal does not repeat it");
    assert!(store.plans(&me, &PlanFilter::default()).await.unwrap().is_empty());
}

#[tokio::test]
async fn a_conversation_s_plans_are_deleted_together() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let me = TenantId::local();
    for each in [plan("chat", 1), plan("chat", 2), plan("elsewhere", 3)] {
        store.insert_plan(&each).await.unwrap();
    }
    assert_eq!(store.delete_plans(&me, &conversation("chat")).await.unwrap(), 2);
    assert_eq!(store.plans(&me, &PlanFilter::default()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn the_oldest_answered_plan_makes_room_and_open_ones_are_never_dropped() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let me = TenantId::local();
    let mut first = plan("chat", 1);
    store.insert_plan(&first).await.unwrap();
    let no = answer(&first, false);
    first.decide(&no, Timestamp(2)).unwrap();
    store.save_plan(&mut first).await.unwrap();
    for n in 1..MAX_PLANS {
        store.insert_plan(&plan("chat", 10 + n as i64)).await.unwrap();
    }
    let extra = plan("chat", 100_000);
    store.insert_plan(&extra).await.unwrap();
    assert!(store.plan(&me, first.id).await.unwrap().is_none(), "the answered one made room");
    let full = store.insert_plan(&plan("chat", 100_001)).await.unwrap_err();
    assert!(matches!(full, Error::InvalidInput(_)), "{full:?}");
}

#[tokio::test]
async fn every_unfinished_plan_is_found_however_many_there_are() {
    let store = SqlitePlanStore::open_in_memory().unwrap();
    let me = TenantId::local();
    let mut left = plan("chat", 1);
    let yes = answer(&left, true);
    left.decide(&yes, Timestamp(2)).unwrap();
    // Stopped while a step was being applied: nothing more starts, and the step still has to be settled.
    let mut halted = plan("chat", 2);
    let yes = answer(&halted, true);
    halted.decide(&yes, Timestamp(2)).unwrap();
    halted.begin_step(0, &[], Timestamp(3)).unwrap();
    halted.stop("you", Timestamp(4)).unwrap();
    let mut over = plan("chat", 3);
    let no = answer(&over, false);
    over.decide(&no, Timestamp(4)).unwrap();
    store.insert_plan(&left).await.unwrap();
    store.insert_plan(&halted).await.unwrap();
    store.insert_plan(&over).await.unwrap();
    for at in 0..520 {
        store.insert_plan(&plan("other", 100 + at)).await.unwrap();
    }
    let mut found: Vec<_> = store.unfinished(&me).await.unwrap().into_iter().map(|p| p.id).collect();
    found.sort_by_key(ToString::to_string);
    let mut expected = vec![left.id, halted.id];
    expected.sort_by_key(ToString::to_string);
    assert_eq!(found, expected);
    assert!(store.unfinished(&TenantId::new("someone-else").unwrap()).await.unwrap().is_empty());
}
