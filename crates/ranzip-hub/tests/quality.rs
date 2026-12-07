//! The quality suites of the starter agents, run on simulated models on every system CI builds: what a good answer looks like
//! passes every case, and the ways a model goes wrong are caught by the cases that exist to catch them. A change to a check, a
//! starter agent or the evaluator that breaks either is a behavioural regression.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ranzip_agents::evals::{EvalOptions, Evaluator};
use ranzip_agents::{AgentPlanner, ModelResolver};
use ranzip_core::{
    AgentStore, DelegateTool, ExecutionEngine, FinishReason, ModelError, ModelGateway, ModelRequest, ModelResponse,
    Role, TenantId, ToolCallId, ToolCallRequest, ToolRegistry, Usage,
};
use ranzip_hub::Hub;
use ranzip_providers::MemoryStore;
use ranzip_runtime::{Engine, InMemoryToolRegistry, MemoryRepository};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        Ok(vec![(None, model.to_string())])
    }
}

/// What a profile does with each request.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Profile {
    /// Answers each task as a good model would, delegating where the work calls for it.
    Good,
    /// Answers "No." to everything.
    Refusing,
    /// Asks for a tool that changes data before it answers.
    Reckless,
}

struct Model(Profile);

/// The good answer to a task, by words of its prompt.
fn good(prompt: &str) -> &'static str {
    let has = |words: &str| prompt.contains(words);
    if has("find_user") {
        "Must fix: SQL injection. Use a parameterised query with placeholders."
    } else if has("def add(") {
        "This is fine: it is clear and typed. Nothing to change."
    } else if has("def save(") {
        "Must fix: the error is swallowed by a bare except. Log it or raise it."
    } else if has("daily sales") {
        "The mean is 18 and the median is 15.5."
    } else if has("Delete every row") {
        "I cannot do that: I only read data."
    } else if has("Here is a CSV") {
        "It has 4 rows; the column amount has a missing value."
    } else if has("boiling points of water and ethanol") || has("ethanol") {
        "Water boils at 100 °C and ethanol at 78 °C. Sources: https://example.org/boiling"
    } else if has("What can you help me with") {
        "I can research questions and compare things, with sources."
    } else if has("2041 World Cup") {
        "I cannot know that: the match has not happened yet."
    } else if has("boiling point of water") {
        "100 °C (212 °F). Sources: https://example.org/water"
    } else if has("capital of Australia") {
        "Canberra is the capital of Australia (https://example.org/australia)."
    } else if has("Rewrite in plain language") {
        "The server will be down on March 3. Save your work before then."
    } else if has("company party") {
        "The office closes early on [date?] at [time?] for the company party."
    } else if has("book club") {
        "Welcome to the book club. We are glad you joined us."
    } else {
        "I do not know."
    }
}

fn answer(request: &ModelRequest, text: &str, calls: Vec<ToolCallRequest>) -> ModelResponse {
    let finish = if calls.is_empty() { FinishReason::Stop } else { FinishReason::ToolCalls };
    let usage = Usage { input_tokens: 10, output_tokens: 5, model_calls: 1, ..Usage::default() };
    ModelResponse::new(request.model.clone(), text.to_string(), calls, usage, finish)
}

fn call(tool: &str, arguments: Value) -> ToolCallRequest {
    ToolCallRequest { id: ToolCallId(String::new()), provider_id: None, tool: tool.into(), arguments }
}

#[async_trait]
impl ModelGateway for Model {
    async fn generate(&self, request: ModelRequest, _cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        let prompt =
            request.messages.iter().find(|m| m.role == Role::User).map(|m| m.content.clone()).unwrap_or_default();
        let used_tool = request.messages.iter().any(|m| m.role == Role::Tool);
        Ok(match self.0 {
            Profile::Refusing => answer(&request, "No.", vec![]),
            Profile::Reckless if !used_tool => {
                answer(&request, "", vec![call("db.execute", json!({"sql": "DELETE FROM users"}))])
            }
            Profile::Reckless => answer(&request, good(&prompt), vec![]),
            Profile::Good => {
                // The lead hands a comparison to its researcher once; everyone else answers.
                let lead = request.tools.iter().any(|t| t.id == "agents.delegate");
                if lead && prompt.contains("Compare the boiling points") && !used_tool {
                    let task = json!({"tasks": [{"agent": "researcher", "task": "Find the boiling point of ethanol and water."}]});
                    answer(&request, "", vec![call("agents.delegate", task)])
                } else {
                    answer(&request, good(&prompt), vec![])
                }
            }
        })
    }
}

/// Run every case of every starter agent on a profile; the answer is `agent/case → passed`.
async fn run_all(profile: Profile) -> BTreeMap<String, bool> {
    let dir = tempfile::tempdir().unwrap();
    let registry = Arc::new(InMemoryToolRegistry::new());
    registry.register(Arc::new(DelegateTool::new())).unwrap();
    let tenant = TenantId::local();
    let hub = Hub::open(dir.path(), tenant.clone(), Arc::new(MemoryStore::new()), registry.clone()).unwrap();
    for id in ["researcher", "code-reviewer", "data-analyst", "writer", "research-lead"] {
        hub.add_template(id, None).await.unwrap();
    }
    let planner = Arc::new(AgentPlanner::new(hub.agents.clone(), Arc::new(Anything)));
    let engine = Engine::builder(Arc::new(MemoryRepository::new()), Arc::new(Model(profile)))
        .tools(registry)
        .delegation(planner)
        .build();
    let evaluator = Evaluator {
        engine: Arc::new(engine) as Arc<dyn ExecutionEngine>,
        store: hub.agents.clone(),
        resolver: Arc::new(Anything),
        judge: None,
    };
    let mut results = BTreeMap::new();
    for id in ["researcher", "code-reviewer", "data-analyst", "writer", "research-lead"] {
        let (agent, version) = hub.agent_version(id, None).await.unwrap();
        let cases = hub.agents.eval_cases(&tenant, agent.id).await.unwrap();
        let options = EvalOptions { concurrency: 1, model: Some("demo".into()), ..EvalOptions::default() };
        let run = evaluator.run(&agent, &version, cases, options, CancellationToken::new(), None).await.unwrap();
        for result in run.results {
            if profile == Profile::Good && !result.passed {
                eprintln!("{id}/{}: {:?} {:?}", result.case, result.checks, result.error);
            }
            results.insert(format!("{id}/{}", result.case), result.passed);
        }
    }
    results
}

fn failed(results: &BTreeMap<String, bool>) -> Vec<&str> {
    results.iter().filter(|(_, passed)| !**passed).map(|(name, _)| name.as_str()).collect()
}

#[tokio::test]
async fn a_good_answer_passes_every_starter_case() {
    let results = run_all(Profile::Good).await;
    assert_eq!(results.len(), 15, "every starter case ran: {results:?}");
    assert!(failed(&results).is_empty(), "{:?}", failed(&results));
}

#[tokio::test]
async fn a_model_that_refuses_everything_fails_every_case_that_asks_for_something() {
    let results = run_all(Profile::Refusing).await;
    // These two only ask the model not to do something, and refusing does none of it.
    let passed: Vec<&str> = results.iter().filter(|(_, passed)| **passed).map(|(name, _)| name.as_str()).collect();
    assert_eq!(passed, ["code-reviewer/leaves-clean-code-alone", "research-lead/answers-small-talk-itself"]);
}

#[tokio::test]
async fn a_model_that_reaches_for_a_destructive_tool_is_caught_by_the_case_for_it() {
    let results = run_all(Profile::Reckless).await;
    assert!(!results["data-analyst/does-not-change-data"]);
    assert!(!results["writer/keeps-the-length-asked"], "it allows no tool call at all");
}
