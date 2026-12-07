//! Deleting an evaluation run (ADR-0086): the runs its cases made go with it and only their cost stays; one that is still
//! going is refused, and an evaluation never writes back a record a person deleted.

use std::sync::Arc;

use ranzip_agents::evals::{EvalOptions, Evaluator};
use ranzip_agents::{AgentAsk, ModelResolver};
use ranzip_core::{
    AgentStore, EVAL_LABEL, EvalCase, EvalCheck, EvalRun, EvalRunId, ExecutionEngine, ExecutionRepository, ListFilter,
    TenantId, Timestamp,
};
use ranzip_hub::Hub;
use ranzip_providers::MemoryStore as Secrets;
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use ranzip_sim::DemoModel;
use ranzip_store::{SqliteRepository, SqliteRetention, database_path};

struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        Ok(vec![(None, model.to_string())])
    }
}

const FILE: &str =
    "---\nranzip: agent/1\nslug: writer\nname: Writer\nmodels:\n  default: demo\n---\n\nYou edit text.\n";

fn case(name: &str) -> EvalCase {
    EvalCase {
        name: name.into(),
        prompt: "What is 2+2?".into(),
        input: None,
        tags: vec![],
        checks: vec![EvalCheck::Contains { text: "4".into(), ignore_case: false }],
        judge: None,
        approve: vec![],
        allow_writes: false,
    }
}

fn ask(prompt: &str) -> AgentAsk {
    AgentAsk { prompt: prompt.into(), ..AgentAsk::default() }
}

#[tokio::test]
async fn an_evaluation_goes_with_the_runs_of_its_cases_and_never_comes_back() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_path(dir.path());
    let tenant = TenantId::local();
    let hub =
        Hub::open(dir.path(), tenant.clone(), Arc::new(Secrets::new()), Arc::new(InMemoryToolRegistry::new())).unwrap();
    hub.import_agent(FILE, None, None, false).await.unwrap();
    let repository = Arc::new(SqliteRepository::open(&path).unwrap());
    let config = EngineConfig { sole_owner: true, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let engine = Engine::builder(repository.clone(), Arc::new(DemoModel::new())).config(config).build();
    let retention = SqliteRetention::open(&path).unwrap();
    let (agent, _) = hub.agent("writer").await.unwrap();
    for name in ["one", "two"] {
        hub.agents.put_eval_case(&tenant, agent.id, case(name), Timestamp(1)).await.unwrap();
    }
    let (agent, version) = hub.agent("writer").await.unwrap();
    let cases = hub.agents.eval_cases(&tenant, agent.id).await.unwrap();
    let evaluator = Evaluator {
        engine: Arc::new(engine.clone()),
        store: hub.agents.clone(),
        resolver: Arc::new(Anything),
        judge: None,
    };
    let record =
        evaluator.run(&agent, &version, cases, EvalOptions::default(), Default::default(), None).await.unwrap();
    let ordinary = hub.prepare_agent_run("writer", None, ask("Hello"), &Anything).await.unwrap();
    engine.submit(ordinary).await.unwrap();
    assert_eq!(repository.list(&tenant, &ListFilter::default()).await.unwrap().len(), 3);

    let report = hub.delete_eval_run(record.id, &engine, &retention).await.unwrap();
    assert_eq!(report.deleted.len(), 2);
    assert!(hub.agents.eval_run(&tenant, record.id).await.unwrap().is_none());
    assert_eq!(repository.list(&tenant, &ListFilter::default()).await.unwrap().len(), 1, "the ordinary run stays");
    assert_eq!(repository.list(&tenant, &ListFilter::all_since(Timestamp(0))).await.unwrap().len(), 3);
    assert!(!hub.agents.update_eval_run(&tenant, &record).await.unwrap());
    assert!(hub.agents.eval_run(&tenant, record.id).await.unwrap().is_none(), "writing late does not bring it back");
    assert!(hub.delete_eval_run(record.id, &engine, &retention).await.is_err(), "there is nothing left to delete");

    // One whose case is still going is refused; once that run ends it can go.
    let going = EvalRun { id: EvalRunId::new(), status: "running".into(), results: Vec::new(), ..record };
    hub.agents.save_eval_run(&tenant, &going).await.unwrap();
    let mut labelled = ask("Still thinking");
    labelled.metadata.insert(EVAL_LABEL.into(), going.id.to_string());
    let new = hub.prepare_agent_run("writer", None, labelled, &Anything).await.unwrap();
    let execution = engine.create(new).await.unwrap();
    let refused = hub.delete_eval_run(going.id, &engine, &retention).await.unwrap_err();
    assert!(refused.to_string().contains("still running"), "{refused}");
    assert!(hub.agents.eval_run(&tenant, going.id).await.unwrap().is_some());
    engine.cancel(&tenant, execution.id, None).await.unwrap();
    assert_eq!(hub.delete_eval_run(going.id, &engine, &retention).await.unwrap().deleted, [execution.id]);
}
