//! The promise of ADR-0103, end to end with real services and a scripted crew: one approved envelope, then a whole task with no
//! question to a person. A coder runs commands in the copy, asks the agents above for access it lacks and is given it by rule, a
//! reviewer reads, two things that would leave the computer wait in the outbox, and the work finishes. Then one person releases what
//! waits, once.
//!
//! Not built on Windows: the confinement it relies on does not exist there (ADR-0104), and what the test would prove is that commands ask.
#![cfg(not(windows))]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicU32, Ordering};

use async_trait::async_trait;
use common::{World, git, request, until, world_crew};
use ranzip_core::{
    Envelope, ExecutionEngine, OutboxState, PermissionMode, Tool, ToolAnnotations, ToolCallStatus, ToolContext,
    ToolError, ToolRegistry, ToolSpec, WorkStatus,
};
use ranzip_sim::Turn;
use ranzip_work::outbox::Release;
use serde_json::{Value, json};

/// An outbound tool that counts what it really sends.
struct Outbound {
    spec: ToolSpec,
    sent: Arc<AtomicU32>,
}

impl Outbound {
    fn new(id: &str) -> (Arc<Self>, Arc<AtomicU32>) {
        let mut spec = ToolSpec::new(id, id, "sends one", json!({"type": "object"}));
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: false, idempotent: false, open_world: true };
        let sent = Arc::new(AtomicU32::new(0));
        (Arc::new(Self { spec, sent: sent.clone() }), sent)
    }
}

#[async_trait]
impl Tool for Outbound {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, _: &ToolContext, _: Value) -> Result<Value, ToolError> {
        self.sent.fetch_add(1, Ordering::SeqCst);
        Ok(json!({"ok": true}))
    }
}

fn crew_envelope() -> Envelope {
    Envelope {
        max_cost_micros: 5_000_000,
        max_active_minutes: 30,
        max_rounds: 3,
        max_agents: 2,
        agents: vec!["coder".into(), "reviewer".into()],
        access: vec!["read:*".into(), "write:src/*".into(), "write:docs/*".into(), "exec:workspace".into()],
        disk_mb: 512,
        permissions: PermissionMode::Contained,
        crew: [
            ("coder".to_string(), vec!["read:*".to_string(), "write:src/*".into(), "exec:workspace".into()]),
            ("reviewer".to_string(), vec!["read:*".to_string()]),
        ]
        .into(),
        outbox: vec!["http:hooks.example.com".into(), "chat:slack:#releases:write".into()],
        ..Envelope::default()
    }
}

/// The whole round, in the order the models are asked: the coordinator checks, the coder works and asks for access, the reviewer reads,
/// the coordinator hands over.
fn the_crew_at_work() -> Vec<Turn> {
    vec![
        Turn::call(
            "work.progress",
            json!({"activities": [{"id": 1, "title": "Add two", "owner": "coder", "status": "doing"}]}),
        ),
        Turn::call("exec.run", json!({"program": "sh", "args": ["-c", "echo proof && true"]})),
        Turn::call(
            "agents.delegate",
            json!({"tasks": [{"agent": "coder", "task": "Write src/two.rs and a note in docs."}]}),
        ),
        // The coder.
        Turn::call("workspace.write", json!({"path": "src/two.rs", "content": "pub fn two() -> u32 { 2 }\n"})),
        Turn::call("exec.run", json!({"program": "sh", "args": ["-c", "echo built > /dev/null"]})),
        // It was not given the docs; the agent above holds it and answers by rule.
        Turn::call(
            "access.request",
            json!({"access": ["write:docs/*"], "reason": "the note about the function goes in docs"}),
        ),
        Turn::call("workspace.write", json!({"path": "docs/note.md", "content": "two() returns two.\n"})),
        // Two things that would leave the computer.
        Turn::call("webhook.send", json!({"url": "https://hooks.example.com/release", "body": "two() is in"})),
        Turn::call("slack.send_message", json!({"channel": "#releases", "text": "two() is in"})),
        Turn::Say("src/two.rs and docs/note.md are written.".into()),
        Turn::call("agents.delegate", json!({"tasks": [{"agent": "reviewer", "task": "Read src/two.rs."}]})),
        Turn::Say("It reads well.".into()),
        Turn::call("work.deliver", json!({"summary": "Added two() with a note.", "evidence": ["call_2_0"]})),
        Turn::Say("Done: two() is in src/two.rs and the note is in docs.".into()),
    ]
}

async fn the_world() -> (World, Arc<AtomicU32>, Arc<AtomicU32>) {
    let w = world_crew(the_crew_at_work()).await;
    let (hook, hooks) = Outbound::new("webhook.send");
    let (slack, slacks) = Outbound::new("slack.send_message");
    w.registry.replace(hook).unwrap();
    w.registry.replace(slack).unwrap();
    (w, hooks, slacks)
}

#[tokio::test]
async fn a_whole_task_runs_after_one_approval_with_no_question_and_nothing_leaves_without_a_person() {
    // A system that cannot confine a command asks before running one: the promise is made only where the isolation is.
    if !ranzip_sandbox::confine::enforced().files {
        eprintln!("skipped: this system cannot confine a command, so commands ask (ADR-0104)");
        return;
    }
    let (w, hooks, slacks) = the_world().await;
    let mut asked = request(&w);
    asked.envelope = crew_envelope();
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let done = until(&w.service, work.id, |x| x.status != WorkStatus::Running).await;

    // The work finished on its own: nobody was asked anything, in any run of the tree.
    assert_eq!(done.status, WorkStatus::Done, "{:?} {:?}", done.status, done.note);
    assert!(done.open_decisions().is_empty(), "no question to a person");
    let round_run = done.rounds[0].execution.unwrap();
    let tree = w.engine.tree(&ranzip_core::TenantId::local(), round_run).await.unwrap();
    let mut calls = 0;
    for run in &tree {
        let detail = w.engine.detail(&ranzip_core::TenantId::local(), run.id).await.unwrap();
        assert!(
            detail.approvals.iter().all(|a| a.decided_by.as_deref().is_some_and(|by| by.starts_with("agent:"))),
            "every approval in the work was an agent's, never a person's and never open: {:?}",
            detail.approvals
        );
        assert!(!detail.tool_calls.iter().any(|c| c.status == ToolCallStatus::Denied), "{:#?}", detail.tool_calls);
        calls += detail.tool_calls.len();
    }
    assert!(calls >= 8, "the crew really worked: {calls} calls");

    // What the coder asked for from above was given by the agent above, recorded as that agent's decision and kept in the journal.
    let coder =
        tree.iter().find(|r| r.request.metadata.get("agent").is_some_and(|a| a == "coder")).or(tree.get(1)).unwrap();
    let detail = w.engine.detail(&ranzip_core::TenantId::local(), coder.id).await.unwrap();
    let granted = detail
        .approvals
        .iter()
        .find(|a| a.decided_by.as_deref().is_some_and(|by| by.starts_with("agent:coordinator@")));
    assert!(granted.is_some(), "{:#?}", detail.approvals);
    assert!(done.judgements.iter().any(|j| j.verdict == ranzip_core::Verdict::Superior), "{:#?}", done.judgements);

    // The copy has what the crew wrote, and the person's repository has nothing of it yet.
    let space = done.workspace.clone().unwrap();
    assert_eq!(
        std::fs::read_to_string(std::path::Path::new(&space.copy).join("docs/note.md")).unwrap(),
        "two() returns two.\n"
    );
    assert_eq!(git(&w.original, &["branch", "--format=%(refname:short)"]), "main");
    assert!(!w.original.join("src/two.rs").exists());

    // Nothing left the computer, and both things are waiting, as asked.
    assert_eq!((hooks.load(Ordering::SeqCst), slacks.load(Ordering::SeqCst)), (0, 0));
    let items = w.service.outbox(work.id).await.unwrap();
    let tools: Vec<&str> = items.iter().map(|i| i.tool.as_str()).collect();
    assert_eq!(tools, ["webhook.send", "slack.send_message"], "{items:#?}");
    assert!(items.iter().all(|i| i.state == OutboxState::Pending && i.agent.as_deref() == Some("coder")));

    // The one confirmation: the branch goes to the repository and the person releases what they chose, once.
    w.service.deliver_branch(work.id).await.unwrap();
    let choice: Vec<Release> = items.iter().map(|i| Release { item: i.id, call_hash: i.call_hash.clone() }).collect();
    let sent = w.service.release(work.id, choice, "Luis").await.unwrap();
    assert!(sent.iter().all(|r| r.state == OutboxState::Sent), "{sent:?}");
    assert_eq!((hooks.load(Ordering::SeqCst), slacks.load(Ordering::SeqCst)), (1, 1));
    let again: Vec<Release> = items.iter().map(|i| Release { item: i.id, call_hash: i.call_hash.clone() }).collect();
    w.service.release(work.id, again, "Luis").await.unwrap();
    assert_eq!((hooks.load(Ordering::SeqCst), slacks.load(Ordering::SeqCst)), (1, 1), "never twice");
    let journal: Vec<String> = w.service.events(work.id, 0, 200).await.unwrap().into_iter().map(|e| e.text).collect();
    assert!(journal.iter().any(|t| t.contains("Luis")), "who sent it is in the journal: {journal:?}");
}
