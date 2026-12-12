//! The outbox of a contained work (ADR-0103): what would leave the computer waits, exactly as asked, and is sent once, by a person.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use common::{World, envelope, request, the_round_that_works, until, world};
use ranzip_core::{
    ExecutionEngine, OutboxState, OutboxStore, PermissionMode, TenantId, Tool, ToolAnnotations, ToolCallStatus,
    ToolContext, ToolError, ToolRegistry, ToolSpec, Work, WorkStatus,
};
use ranzip_sim::Turn;
use ranzip_work::outbox::Release;
use ranzip_work::runtime::outbox as outbox_store;
use serde_json::{Value, json};

/// A `webhook.send` that counts how many times it really sends, and what it was given.
struct Hook {
    spec: ToolSpec,
    sent: Arc<AtomicU32>,
}

impl Hook {
    fn new() -> (Arc<Self>, Arc<AtomicU32>) {
        let mut spec = ToolSpec::new("webhook.send", "Send a webhook", "sends one", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
        let sent = Arc::new(AtomicU32::new(0));
        (Arc::new(Self { spec, sent: sent.clone() }), sent)
    }
}

#[async_trait]
impl Tool for Hook {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _: &ToolContext, args: Value) -> Result<Value, ToolError> {
        self.sent.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"sent": args["url"]}))
    }
}

/// A `webhook.send` that is called (and counted) but never answers in time, or answers badly: the call may have gone out.
struct Unsure {
    spec: ToolSpec,
    called: Arc<AtomicU32>,
    fails: bool,
}

impl Unsure {
    /// A tool whose arguments the queued call does not satisfy, so the runner refuses it before calling anything.
    fn strict() -> (Arc<Self>, Arc<AtomicU32>) {
        let (unsure, called) = Self::new(false);
        let mut spec = unsure.spec.clone();
        spec.input_schema = json!({"type": "object", "required": ["not_there"]});
        (Arc::new(Self { spec, called: called.clone(), fails: false }), called)
    }

    fn new(fails: bool) -> (Arc<Self>, Arc<AtomicU32>) {
        let mut spec = ToolSpec::new("webhook.send", "Send a webhook", "sends one", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
        spec.timeout_ms = 50;
        let called = Arc::new(AtomicU32::new(0));
        (Arc::new(Self { spec, called: called.clone(), fails }), called)
    }
}

#[async_trait]
impl Tool for Unsure {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _: &ToolContext, _: Value) -> Result<Value, ToolError> {
        self.called.fetch_add(1, Ordering::SeqCst);
        if self.fails {
            return Err(ToolError::Failed("the server said no to Bearer abc.def.ghi-secret".into()));
        }
        tokio::time::sleep(std::time::Duration::from_secs(5)).await;
        Ok(json!({}))
    }
}

fn hook_call() -> Turn {
    Turn::call("webhook.send", json!({"url": "https://hooks.example.com/release", "body": "v1 is ready"}))
}

/// The round that works, with a call to send a message before it says it is done.
fn turns_with_a_message() -> Vec<Turn> {
    let mut turns = the_round_that_works();
    let last = turns.pop().unwrap();
    turns.push(hook_call());
    turns.push(last);
    turns
}

async fn contained(w: &World, outbox: &[&str]) -> (Work, Arc<AtomicU32>) {
    let (hook, sent) = Hook::new();
    contained_with(w, outbox, hook, sent).await
}

async fn contained_with(
    w: &World,
    outbox: &[&str],
    hook: Arc<dyn Tool>,
    sent: Arc<AtomicU32>,
) -> (Work, Arc<AtomicU32>) {
    w.registry.replace(hook).unwrap();
    let mut asked = request(w);
    asked.envelope = ranzip_core::Envelope {
        permissions: PermissionMode::Contained,
        outbox: outbox.iter().map(|e| e.to_string()).collect(),
        ..envelope()
    };
    let work = w.service.create(asked).await.unwrap();
    let work = w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status != WorkStatus::Running).await;
    (done, sent)
}

#[tokio::test]
async fn what_leaves_the_computer_waits_as_asked_and_a_person_sends_it_once() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, sent) = contained(&w, &["http:hooks.example.com"]).await;
    assert_eq!(sent.load(Ordering::SeqCst), 0, "nothing went out while the agents worked");
    assert!(w.service.approvals_for_person(work.id).await.unwrap().is_empty(), "nobody was asked anything");

    let items = w.service.outbox(work.id).await.unwrap();
    assert_eq!(items.len(), 1, "{items:#?}");
    let item = &items[0];
    assert_eq!((item.tool.as_str(), item.state), ("webhook.send", OutboxState::Pending));
    assert_eq!(
        item.arguments,
        json!({"url": "https://hooks.example.com/release", "body": "v1 is ready"}),
        "kept exactly as asked"
    );
    // The agent was told it waits, and went on: the call is a success, not a refusal.
    let detail = w.engine.detail(&TenantId::local(), work.rounds[0].execution.unwrap()).await.unwrap();
    let call = detail.tool_calls.iter().find(|c| c.tool == "webhook.send").unwrap();
    assert_eq!(call.status, ToolCallStatus::Succeeded);
    assert_eq!(call.result.as_ref().unwrap()["queued"], true);

    // A hash that is not the one that was shown sends nothing.
    let wrong =
        w.service.release(work.id, vec![Release { item: item.id, call_hash: "not-it".into() }], "Luis").await.unwrap();
    assert_eq!(wrong[0].state, OutboxState::Pending);
    assert_eq!(sent.load(Ordering::SeqCst), 0);
    // An agent's name is not a person's.
    for forged in ["agent:coordinator@x", "Agent:coordinator@x", "  AGENT:x"] {
        assert!(w.service.release(work.id, vec![], forged).await.is_err(), "{forged}");
    }

    // Two people (or two clicks) send it at the same time: it goes out once.
    let choice = || vec![Release { item: item.id, call_hash: item.call_hash.clone() }];
    let (a, b) =
        tokio::join!(w.service.release(work.id, choice(), "Luis"), w.service.release(work.id, choice(), "Luis"));
    let (a, b) = (a.unwrap(), b.unwrap());
    assert_eq!(sent.load(Ordering::SeqCst), 1, "{a:?} {b:?}");
    assert!([a[0].state, b[0].state].contains(&OutboxState::Sent));
    let again = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert!(again[0].said.contains("already sent"), "{again:?}");
    assert_eq!(sent.load(Ordering::SeqCst), 1);
    let items = w.service.outbox(work.id).await.unwrap();
    assert_eq!((items[0].state, items[0].decided_by.as_deref()), (OutboxState::Sent, Some("Luis")));
    assert!(w.service.outbox_counts(work.id).await.unwrap() == (0, 0));
}

#[tokio::test]
async fn a_call_the_outbox_does_not_name_is_refused_with_what_to_do_instead_and_nothing_is_kept() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, sent) = contained(&w, &[]).await;
    assert_eq!(sent.load(Ordering::SeqCst), 0);
    assert!(w.service.outbox(work.id).await.unwrap().is_empty());
    let detail = w.engine.detail(&TenantId::local(), work.rounds[0].execution.unwrap()).await.unwrap();
    let call = detail.tool_calls.iter().find(|c| c.tool == "webhook.send").unwrap();
    assert_eq!(call.status, ToolCallStatus::Denied);
    assert!(call.error.as_deref().unwrap().contains(ranzip_core::INSTEAD), "{:?}", call.error);
}

#[tokio::test]
async fn an_item_found_while_it_was_being_sent_is_never_sent_again_by_itself() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, sent) = contained(&w, &["http:hooks.example.com"]).await;
    let item = w.service.outbox(work.id).await.unwrap().remove(0);
    // The program stopped in the middle of sending it.
    let store = outbox_store(&w.home).unwrap();
    store
        .transition(
            &TenantId::local(),
            item.id,
            &[OutboxState::Pending],
            OutboxState::Releasing,
            "Luis",
            ranzip_core::Timestamp(1),
            None,
            None,
        )
        .await
        .unwrap()
        .unwrap();
    let choice = || vec![Release { item: item.id, call_hash: item.call_hash.clone() }];
    let said = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert!(said[0].said.contains("may already have gone out"), "{said:?}");
    assert_eq!(sent.load(Ordering::SeqCst), 0, "it is not sent again by itself");
    assert_eq!(w.service.outbox_counts(work.id).await.unwrap(), (0, 1));
    // The person says it did not go out; then, and only then, it can be sent.
    w.service.settle_in_doubt(work.id, item.id, false, "Luis").await.unwrap();
    let sent_now = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(sent_now[0].state, OutboxState::Sent);
    assert_eq!(sent.load(Ordering::SeqCst), 1);
    // A discarded item is gone for good, and only an open one can be discarded.
    assert!(w.service.discard_item(work.id, item.id, "Luis").await.is_err(), "a sent item cannot be thrown away");
}

#[tokio::test]
async fn an_item_that_is_discarded_is_not_sent_and_cannot_be_sent_later() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, sent) = contained(&w, &["http:hooks.example.com"]).await;
    let item = w.service.outbox(work.id).await.unwrap().remove(0);
    let choice = || vec![Release { item: item.id, call_hash: item.call_hash.clone() }];
    let thrown = w.service.discard_item(work.id, item.id, "Luis").await.unwrap();
    assert_eq!(thrown.state, OutboxState::Discarded);
    let after = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert!(after[0].said.contains("already discarded"), "{after:?}");
    assert_eq!(sent.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn a_work_that_is_still_running_has_nothing_final_to_send() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (hook, _) = Hook::new();
    w.registry.replace(hook).unwrap();
    let mut asked = request(&w);
    asked.envelope = ranzip_core::Envelope { permissions: PermissionMode::Contained, ..envelope() };
    let work = w.service.create(asked).await.unwrap();
    let running = w.service.start_round(work.id).await.unwrap();
    assert_eq!(running.status, WorkStatus::Running);
    let refused = w.service.release(work.id, vec![], "Luis").await.unwrap_err();
    assert!(refused.to_string().contains("still running"), "{refused}");
}

#[tokio::test]
async fn what_waits_is_thrown_away_with_the_copy_of_a_work_that_is_discarded() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, sent) = contained(&w, &["http:hooks.example.com"]).await;
    assert_eq!(w.service.outbox(work.id).await.unwrap().len(), 1);
    w.service.discard(work.id).await.unwrap();
    let items = w.service.outbox(work.id).await.unwrap();
    assert_eq!(items[0].state, OutboxState::Discarded, "the copy it came from is gone, so it is not sent");
    let choice = vec![Release { item: items[0].id, call_hash: items[0].call_hash.clone() }];
    let said = w.service.release(work.id, choice, "Luis").await.unwrap();
    assert!(said[0].said.contains("already discarded"), "{said:?}");
    assert_eq!(sent.load(Ordering::SeqCst), 0);
}

#[tokio::test]
async fn no_tool_an_agent_or_a_client_can_call_sends_what_the_outbox_holds() {
    let w = world(vec![]).await;
    for spec in ToolRegistry::list(&*w.registry) {
        let id = spec.id.to_ascii_lowercase();
        assert!(
            !id.contains("outbox") && !id.contains("release") && !id.contains("send_item"),
            "{id} could send what waits: only a person's screen or terminal may"
        );
    }
}

#[tokio::test]
async fn naming_another_work_neither_discards_nor_settles_its_items() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, _) = contained(&w, &["http:hooks.example.com"]).await;
    let item = w.service.outbox(work.id).await.unwrap().remove(0);
    // A second work of the same person, which owns nothing in the outbox.
    let mut other = request(&w);
    other.title = "Another".into();
    let other = w.service.create(other).await.unwrap();

    let refused = w.service.discard_item(other.id, item.id, "Luis").await.expect_err("it is not that work's item");
    assert!(refused.to_string().contains("another work"), "{refused}");
    let after = w.service.outbox(work.id).await.unwrap().remove(0);
    assert_eq!(after.state, OutboxState::Pending, "the refusal changed nothing");
    assert!(after.decided_by.is_none());

    // The same for an item in doubt: a person's word about it counts only through its own work.
    let store = outbox_store(&w.home).unwrap();
    store
        .transition(
            &TenantId::local(),
            item.id,
            &[OutboxState::Pending],
            OutboxState::Releasing,
            "Luis",
            ranzip_core::Timestamp(1),
            None,
            None,
        )
        .await
        .unwrap();
    let refused = w.service.settle_in_doubt(other.id, item.id, true, "Luis").await.expect_err("not that work's item");
    assert!(refused.to_string().contains("another work"), "{refused}");
    assert_eq!(w.service.outbox(work.id).await.unwrap()[0].state, OutboxState::Releasing, "still in doubt");
}

#[tokio::test]
async fn a_send_that_may_have_gone_out_is_left_in_doubt_and_never_offered_again() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (unsure, called) = Unsure::new(false);
    // While the agents work the tool is only queued, never called; the person's click is what calls it.
    let (work, _) = contained_with(&w, &["http:hooks.example.com"], unsure, Arc::new(AtomicU32::new(0))).await;
    assert_eq!(called.load(Ordering::SeqCst), 0);
    let item = w.service.outbox(work.id).await.unwrap().remove(0);
    let choice = || vec![Release { item: item.id, call_hash: item.call_hash.clone() }];

    let first = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(called.load(Ordering::SeqCst), 1);
    assert_eq!(first[0].state, OutboxState::Releasing, "it timed out after the call was made: it may have gone out");
    assert!(first[0].said.contains("may have gone out"), "{}", first[0].said);
    let kept = w.service.outbox(work.id).await.unwrap().remove(0);
    assert!(
        kept.error.as_deref().unwrap().contains("timed out") || kept.error.as_deref().unwrap().contains("did not"),
        "{kept:?}"
    );
    assert_eq!(w.service.outbox_counts(work.id).await.unwrap(), (0, 1), "it counts as in doubt");

    // Another click does not send it again; only the person's word that it did not go out frees it.
    let second = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(called.load(Ordering::SeqCst), 1, "{second:?}");
    assert!(second[0].said.contains("may already have gone out"), "{}", second[0].said);
}

#[tokio::test]
async fn a_failure_after_the_call_was_made_is_in_doubt_whatever_the_tool_says_about_it() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    // A tool that reports "failed" may have failed reading the answer of a request that arrived: only a person knows.
    let w = world(turns_with_a_message()).await;
    let (fails, called) = Unsure::new(true);
    let (work, _) = contained_with(&w, &["http:hooks.example.com"], fails, Arc::new(AtomicU32::new(0))).await;
    let item = w.service.outbox(work.id).await.unwrap().remove(0);
    let choice = || vec![Release { item: item.id, call_hash: item.call_hash.clone() }];
    let first = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(first[0].state, OutboxState::Releasing, "{first:?}");
    assert!(first[0].said.contains("the server said no") && first[0].said.contains("may have gone out"));
    assert!(!first[0].said.contains("abc.def.ghi-secret"), "a secret a tool echoes is not shown: {}", first[0].said);
    let kept = w.service.outbox(work.id).await.unwrap().remove(0);
    assert!(!kept.error.unwrap_or_default().contains("abc.def.ghi-secret"), "nor kept");
    let again = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(called.load(Ordering::SeqCst), 1, "not sent again by itself: {again:?}");
    // The person looked and it did not go: only then can it be sent again.
    w.service.settle_in_doubt(work.id, item.id, false, "Luis").await.unwrap();
    let third = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(called.load(Ordering::SeqCst), 2, "{third:?}");
}

#[tokio::test]
async fn a_refusal_before_the_call_is_known_not_to_have_gone_out_and_can_be_sent_again() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, _) = contained(&w, &["http:hooks.example.com"]).await;
    // By the time a person sends it, the tool wants something the queued call does not have: it is refused before it is called.
    let (strict, called) = Unsure::strict();
    w.registry.replace(strict).unwrap();
    let item = w.service.outbox(work.id).await.unwrap().remove(0);
    let choice = || vec![Release { item: item.id, call_hash: item.call_hash.clone() }];
    let first = w.service.release(work.id, choice(), "Luis").await.unwrap();
    assert_eq!(
        first[0].state,
        OutboxState::Failed,
        "the arguments did not match the tool, so nothing was called: {first:?}"
    );
    assert_eq!(called.load(Ordering::SeqCst), 0);
    assert_eq!(w.service.outbox_counts(work.id).await.unwrap(), (1, 0), "it can be sent again");
}

#[tokio::test]
async fn a_program_with_no_outbox_counts_it_as_empty_and_one_with_it_counts_what_waits() {
    // On Windows the sandbox cannot confine a command yet (ADR-0104), so `exec.run` refuses to run one and a scripted round that needs a command
    // to run cannot end by itself. Known gap, tracked in the audit of Phase 23; this does not run there.
    if cfg!(windows) {
        return;
    }
    let w = world(turns_with_a_message()).await;
    let (work, _) = contained(&w, &["http:hooks.example.com"]).await;
    assert_eq!(w.service.outbox_counts(work.id).await.unwrap(), (1, 0), "one item waits");
    w.service.set_outbox(None, None);
    assert_eq!(w.service.outbox_counts(work.id).await.unwrap(), (0, 0), "no outbox kept here: nothing to count");
}
