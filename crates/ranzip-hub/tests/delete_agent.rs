//! Deleting an agent (ADR-0086): the question says where it is used and what it holds; its conversations and memory go only
//! when asked, and nothing of anybody else's goes with them.

use std::sync::Arc;
use std::time::Duration;

use ranzip_agents::{AgentAsk, ModelResolver};
use ranzip_core::{
    AgentSlug, ConversationId, Edge, ExecutionEngine, ExecutionRepository, ListFilter, MemoryKind, MemoryOrigin,
    MemoryStore, NewMemory, OrgStore, Scope, Step, StepKind, Team, TenantId, Timestamp, Worker, WorkflowSlug,
    WorkflowSpec, WorkflowStore,
};
use ranzip_hub::Hub;
use ranzip_hub::agents::{AgentPlaces, DeleteAgent};
use ranzip_providers::MemoryStore as Secrets;
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use ranzip_sim::DemoModel;
use ranzip_store::{
    SqliteMemoryStore, SqliteOrgStore, SqliteRepository, SqliteRetention, SqliteWorkflowStore, database_path,
};

struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        Ok(vec![(None, model.to_string())])
    }
}

const FILE: &str =
    "---\nranzip: agent/1\nslug: writer\nname: Writer\nmodels:\n  default: demo\n---\n\nYou edit text.\n";
const NOW: Timestamp = Timestamp(1_000);

struct World {
    hub: Hub,
    engine: Engine,
    repository: Arc<SqliteRepository>,
    retention: SqliteRetention,
    memory: SqliteMemoryStore,
    workflows: SqliteWorkflowStore,
    org: SqliteOrgStore,
    _dir: tempfile::TempDir,
}

async fn world() -> World {
    let dir = tempfile::tempdir().unwrap();
    let path = database_path(dir.path());
    let hub = Hub::open(dir.path(), TenantId::local(), Arc::new(Secrets::new()), Arc::new(InMemoryToolRegistry::new()))
        .unwrap();
    hub.import_agent(FILE, None, None, false).await.unwrap();
    let other = FILE.replace("slug: writer", "slug: editor").replace("models:", "access:\n  - agent:writer\nmodels:");
    hub.import_agent(&other, None, None, false).await.unwrap();
    let repository = Arc::new(SqliteRepository::open(&path).unwrap());
    let config = EngineConfig { sole_owner: true, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let engine = Engine::builder(repository.clone(), Arc::new(DemoModel::new())).config(config).build();
    World {
        hub,
        engine,
        repository,
        retention: SqliteRetention::open(&path).unwrap(),
        memory: SqliteMemoryStore::open(&path).unwrap(),
        workflows: SqliteWorkflowStore::open(&path).unwrap(),
        org: SqliteOrgStore::open(&path).unwrap(),
        _dir: dir,
    }
}

async fn talk(w: &World, agent: &str, conversation: &str) {
    let ask = AgentAsk {
        prompt: "What is 2+2?".into(),
        conversation: Some(ConversationId::new(conversation).unwrap()),
        ..AgentAsk::default()
    };
    let new = w.hub.prepare_agent_run(agent, None, ask, &Anything).await.unwrap();
    let run = w.engine.submit(new).await.unwrap();
    tokio::time::timeout(Duration::from_secs(10), w.engine.settle(&TenantId::local(), run.id)).await.unwrap().unwrap();
}

async fn remember(w: &World, scope: Scope, text: &str) {
    let new = NewMemory {
        scope,
        kind: MemoryKind::Fact,
        subject: None,
        content: text.into(),
        valid_until: None,
        origin: MemoryOrigin::User { name: "t".into() },
        replaces: Vec::new(),
    };
    w.memory.remember(&TenantId::local(), new, NOW).await.unwrap();
}

#[tokio::test]
async fn the_question_says_where_an_agent_is_used_and_what_it_holds() {
    let w = world().await;
    let tenant = TenantId::local();
    let slug = |s: &str| AgentSlug::new(s).unwrap();
    let (writer, _) = w.hub.agent("writer").await.unwrap();
    talk(&w, "writer", "talk-1").await;
    talk(&w, "writer", "talk-1").await;
    talk(&w, "writer", "talk-2").await;
    talk(&w, "editor", "talk-3").await;
    remember(&w, Scope::Agent(writer.id), "Likes short sentences").await;
    remember(&w, Scope::Global, "The office is in Porto").await;
    let team = Team {
        tenant: tenant.clone(),
        slug: slug("desk"),
        name: "Desk".into(),
        description: String::new(),
        avatar: Default::default(),
        lead: slug("editor"),
        members: vec![slug("writer")],
        updated_at: NOW,
        version: 1,
    };
    w.hub.save_team(team).await.unwrap();
    let mut spec = WorkflowSpec::blank("Digest");
    let step = StepKind::Agent {
        agent: slug("writer"),
        prompt: "go".into(),
        version: None,
        model: None,
        max_cost_micros: None,
    };
    spec.steps.push(Step { id: "a".into(), title: "a".into(), x: 0, y: 0, kind: step });
    spec.edges.push(Edge { from: "start".into(), to: "a".into(), label: None });
    w.workflows.create_workflow(&tenant, WorkflowSlug::new("digest").unwrap(), spec, NOW).await.unwrap();
    let boss = Worker::new(tenant.clone(), slug("writer"), "Lead", "operations", NOW);
    let mut junior = Worker::new(tenant.clone(), slug("editor"), "Editor", "operations", NOW);
    junior.reports_to = Some(slug("writer"));
    for worker in [boss, junior] {
        assert!(w.org.put_worker(&tenant, &worker, None, &[]).await.unwrap());
    }

    let places = AgentPlaces { workflows: &w.workflows, org: &w.org, memory: &w.memory, retention: &w.retention };
    let uses = w.hub.agent_uses("writer", places).await.unwrap();
    assert_eq!(uses.teams, ["Desk"]);
    assert_eq!(uses.workflows, ["digest"]);
    assert_eq!(uses.delegators, ["editor"]);
    assert!(uses.worker);
    assert_eq!(uses.reports, ["editor"]);
    assert_eq!((uses.conversations, uses.running, uses.memories), (2, 0, 1));
}

#[tokio::test]
async fn conversations_and_memory_go_only_when_asked_and_only_the_agents_own() {
    let w = world().await;
    let tenant = TenantId::local();
    let (writer, _) = w.hub.agent("writer").await.unwrap();
    let (editor, _) = w.hub.agent("editor").await.unwrap();
    talk(&w, "writer", "talk-1").await;
    talk(&w, "editor", "talk-3").await;
    remember(&w, Scope::Agent(writer.id), "Likes short sentences").await;
    remember(&w, Scope::Agent(editor.id), "Prefers long ones").await;
    remember(&w, Scope::Global, "The office is in Porto").await;

    let kept = w.hub.delete_agent("editor", DeleteAgent::default(), &w.engine, &w.retention, &w.memory).await.unwrap();
    assert_eq!((kept.runs.deleted.len(), kept.forgotten), (0, 0));
    assert!(w.hub.agent("editor").await.is_err());
    assert_eq!(w.memory.scope_memories(&tenant, &Scope::Agent(editor.id)).await.unwrap().len(), 1);
    assert_eq!(w.repository.list(&tenant, &ListFilter::default()).await.unwrap().len(), 2);

    let options = DeleteAgent { conversations: true, memory: true };
    let gone = w.hub.delete_agent("writer", options, &w.engine, &w.retention, &w.memory).await.unwrap();
    assert_eq!((gone.runs.deleted.len(), gone.forgotten), (1, 1));
    assert!(w.memory.scope_memories(&tenant, &Scope::Agent(writer.id)).await.unwrap().is_empty());
    assert_eq!(w.memory.scope_memories(&tenant, &Scope::Global).await.unwrap().len(), 1);
    assert_eq!(w.memory.scope_memories(&tenant, &Scope::Agent(editor.id)).await.unwrap().len(), 1);
    let left = w.repository.list(&tenant, &ListFilter::default()).await.unwrap();
    assert_eq!(left.len(), 1, "the other agent's conversation stays");
    assert_eq!(w.repository.list(&tenant, &ListFilter::all_since(Timestamp(0))).await.unwrap().len(), 2);
}
