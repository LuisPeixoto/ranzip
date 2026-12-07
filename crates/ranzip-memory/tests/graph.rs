//! The memory graph read from a real database: where things were learned is named from the run, without credentials, and
//! one agent's graph holds only what is its own.

use std::{collections::HashMap, sync::Arc};

use ranzip_core::{
    AgentSlug, AgentSpec, AgentStore, ConversationId, ExecutionEngine, MemoryKind, MemoryOrigin, MemoryStore,
    NewExecution, NewMemory, Scope, TaskRequest, TenantId, Timestamp,
};
use ranzip_memory::graph::{EdgeKind, NodeKind, gather};
use ranzip_runtime::{Engine, EngineConfig};
use ranzip_sim::{ScriptedModel, Turn};
use ranzip_store::{SqliteAgentStore, SqliteMemoryStore, SqliteRepository};

const NOW: Timestamp = Timestamp(2_000_000_000_000);

#[tokio::test]
async fn a_graph_names_where_things_were_learned_and_can_be_of_one_agent() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ranzip.sqlite");
    let repository = Arc::new(SqliteRepository::open(&path).unwrap());
    let store = SqliteMemoryStore::open(&path).unwrap();
    let agents = SqliteAgentStore::open(&path).unwrap();
    let tenant = TenantId::local();
    let (mine, _) = agents
        .create_agent(&tenant, AgentSpec::new(AgentSlug::new("scout").unwrap(), "Scout", "sim"), None, NOW)
        .await
        .unwrap();
    let model = Arc::new(ScriptedModel::new(vec![Turn::Say("Done.".into())]));
    let engine = Engine::builder(repository.clone(), model).config(EngineConfig::default()).build();
    let run = engine
        .submit(NewExecution {
            conversation: Some(ConversationId::new("talk").unwrap()),
            request: TaskRequest {
                prompt: "Deploy with sk-abcdefghijklmnopqrstuvwxyz\nand more".into(),
                model: "sim".into(),
                ..TaskRequest::default()
            },
            ..NewExecution::default()
        })
        .await
        .unwrap();
    engine.settle(&tenant, run.id).await.unwrap();

    let remember = |scope: Scope, content: &str, origin: MemoryOrigin| NewMemory {
        scope,
        kind: MemoryKind::Fact,
        subject: None,
        content: content.into(),
        valid_until: None,
        origin,
        replaces: vec![],
    };
    let learned = MemoryOrigin::Learned {
        execution_id: run.id,
        model: "sim".into(),
        quote: None,
        replaces: vec![],
        approved_by: None,
    };
    let by_hand = MemoryOrigin::User { name: "cli".into() };
    store.remember(&tenant, remember(Scope::Agent(mine.id), "Deploys use the script.", learned), NOW).await.unwrap();
    store.remember(&tenant, remember(Scope::Global, "The company is Acme.", by_hand), NOW).await.unwrap();

    let all = gather(&store, &*repository, &agents, &tenant, None, HashMap::new(), NOW).await.unwrap();
    assert_eq!(all.memories, 2);
    let place = all.nodes.iter().find(|n| n.kind == NodeKind::Conversation).unwrap();
    assert_eq!((place.id.as_str(), place.run), ("t:talk", Some(run.id)));
    assert!(place.label.starts_with("Deploy with") && !place.label.contains("sk-abc"), "{}", place.label);
    assert!(!place.label.contains("and more"), "only the first line names it");
    let owner = all.nodes.iter().find(|n| n.kind == NodeKind::Agent).unwrap();
    assert_eq!(owner.label, "scout", "an agent nobody named goes by its short name");

    let names = HashMap::from([(mine.id, "Scout".to_string())]);
    let one = gather(&store, &*repository, &agents, &tenant, Some(mine.id), names, NOW).await.unwrap();
    assert_eq!(one.memories, 1);
    assert!(one.nodes.iter().all(|n| !n.label.contains("Acme") && n.id != "g"));
    assert_eq!(one.nodes[0].label, "Scout");
    assert_eq!(one.edges.iter().filter(|e| e.kind == EdgeKind::LearnedIn).count(), 1);

    let other = TenantId::new("other").unwrap();
    let none = gather(&store, &*repository, &agents, &other, None, HashMap::new(), NOW).await.unwrap();
    assert_eq!((none.memories, none.nodes.len(), none.weeks.len()), (0, 0, 0));
}
