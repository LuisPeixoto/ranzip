//! Naming and deleting the conversations of the assistant: the list is grouped by the store over every run, only the assistant's own
//! conversations are touched, and a conversation is not deleted from under a plan that is being applied.

mod common;

use common::{World, world};
use ranzip_assistant::assistant::LABEL;
use ranzip_assistant::conversations::{deletable, list, rename};
use ranzip_core::plan::{PlanDraft, PlanFilter, PlanStatus, PlanStore};
use ranzip_core::{
    ConversationId, Execution, ExecutionId, ExecutionRepository, ExecutionState, NewExecution, TaskRequest, TenantId,
    Timestamp,
};
use ranzip_store::{EraseOptions, SqliteRepository, SqliteRetention, database_path};
use serde_json::json;

async fn add(w: &World, conversation: &str, prompt: &str, at: i64, own: bool, state: ExecutionState) {
    let repository = SqliteRepository::open(&database_path(w._dir.path())).unwrap();
    let new = NewExecution {
        conversation: Some(ConversationId::new(conversation).unwrap()),
        request: TaskRequest { prompt: prompt.into(), model: "demo".into(), ..TaskRequest::default() },
        ..NewExecution::default()
    };
    let mut run = Execution::new(ExecutionId::new(), new, Timestamp(at));
    run.state = state;
    if own {
        run.request.metadata.insert(LABEL.into(), "true".into());
    }
    repository.create(run, Vec::new()).await.unwrap();
}

fn retention(w: &World) -> SqliteRetention {
    SqliteRetention::open(&database_path(w._dir.path())).unwrap()
}

#[tokio::test]
async fn a_long_conversation_keeps_its_first_question_and_an_old_one_stays_on_the_list() {
    let w = world(Vec::new()).await;
    add(&w, "assistant-old", "The very first thing", 1, true, ExecutionState::Completed).await;
    add(&w, "assistant-long", "How do I start?", 2, true, ExecutionState::Completed).await;
    for at in 3..=620 {
        add(&w, "assistant-long", &format!("And then {at}?"), at, true, ExecutionState::Completed).await;
    }
    add(&w, "assistant-new", "Latest", 700, true, ExecutionState::Running).await;
    add(&w, "chat-agent", "Not the assistant's", 800, false, ExecutionState::Completed).await;
    add(&w, "assistant-lookalike", "A run of an agent named like one", 900, false, ExecutionState::Completed).await;

    let listed = list(&w.platform, &retention(&w)).await.unwrap();
    let names: Vec<&str> = listed.iter().map(|c| c.conversation.as_str()).collect();
    assert_eq!(
        names,
        ["assistant-new", "assistant-long", "assistant-old"],
        "newest first, nothing that is not its own"
    );
    assert!(listed[0].going && !listed[1].going);
    assert_eq!(listed[1].runs, 619, "every run counts, not the newest five hundred");
    assert_eq!(listed[1].title, "How do I start?", "the first question, not a late one");
    assert_eq!(listed[2].title, "The very first thing", "an old conversation does not drop off");
}

#[tokio::test]
async fn a_conversation_is_named_by_a_person_and_only_if_it_is_the_assistants() {
    let w = world(Vec::new()).await;
    add(&w, "assistant-a", "What is waiting?", 10, true, ExecutionState::Completed).await;
    add(&w, "assistant-lookalike", "An agent's", 20, false, ExecutionState::Completed).await;
    add(&w, "chat-agent", "An agent's", 30, false, ExecutionState::Completed).await;

    rename(&w.platform, "assistant-a", "  Weekly review ").await.unwrap();
    assert_eq!(list(&w.platform, &retention(&w)).await.unwrap()[0].title, "Weekly review");
    rename(&w.platform, "assistant-a", "").await.unwrap();
    assert_eq!(
        list(&w.platform, &retention(&w)).await.unwrap()[0].title,
        "What is waiting?",
        "back to the first question"
    );

    for refused in [
        rename(&w.platform, "assistant-lookalike", "Mine").await,
        rename(&w.platform, "chat-agent", "Mine").await,
        rename(&w.platform, "assistant-nowhere", "Mine").await,
        rename(&w.platform, "assistant-a", &"x".repeat(81)).await,
        rename(&w.platform, "assistant-a", "two\nlines").await,
    ] {
        assert!(refused.is_err());
    }
    assert!(
        deletable(&w.platform, "assistant-lookalike").await.is_err(),
        "an agent's conversation is not deleted here"
    );
    assert!(deletable(&w.platform, "chat-agent").await.is_err());
}

#[tokio::test]
async fn deleting_a_conversation_takes_its_runs_and_plans_but_not_while_a_plan_is_being_applied() {
    let w = world(Vec::new()).await;
    add(&w, "assistant-c", "Plan something", 10, true, ExecutionState::Completed).await;
    add(&w, "assistant-c", "And again", 20, true, ExecutionState::Completed).await;
    add(&w, "assistant-keep", "Another", 30, true, ExecutionState::Completed).await;
    let conversation = ConversationId::new("assistant-c").unwrap();
    let draft: PlanDraft = serde_json::from_value(json!({"title": "A plan", "steps": [
        {"operation": {"op": "needs_you", "what": "Sign in", "place": "integrations"}}]}))
    .unwrap();
    let proposed = w.platform.propose(conversation.clone(), ExecutionId::new(), "demo", draft).await.unwrap();
    let mut plan = proposed.plan;

    plan.status = PlanStatus::Applying;
    w.plans.save_plan(&mut plan).await.unwrap();
    let refused = deletable(&w.platform, "assistant-c").await.unwrap_err().to_string();
    assert!(refused.contains("being applied"), "{refused}");

    plan.status = PlanStatus::Done;
    w.plans.save_plan(&mut plan).await.unwrap();
    let ids = deletable(&w.platform, "assistant-c").await.unwrap();
    assert_eq!(ids.len(), 2);
    let report = retention(&w).erase_with(&TenantId::local(), &ids, EraseOptions::default()).await.unwrap();
    assert_eq!(report.deleted.len(), 2, "{report:?}");

    let left = list(&w.platform, &retention(&w)).await.unwrap();
    assert_eq!(left.iter().map(|c| c.conversation.as_str()).collect::<Vec<_>>(), ["assistant-keep"]);
    let filter = PlanFilter { conversation: Some(conversation), open: false, limit: usize::MAX };
    assert!(w.plans.plans(&TenantId::local(), &filter).await.unwrap().is_empty(), "its plans went with it");
}
