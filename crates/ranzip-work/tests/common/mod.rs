//! Real services on a temporary data folder, a git repository to work on and a scripted coordinator.

#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::Arc;
use std::time::{Duration, Instant};

use ranzip_agents::ModelResolver;
use ranzip_core::{Envelope, TenantId, Work, WorkId, WorkKind};
use ranzip_hub::Hub;
use ranzip_providers::{MemoryStore as Secrets, SecretStore};
use ranzip_runtime::{Engine, EngineConfig, InMemoryToolRegistry};
use ranzip_sim::{ScriptedModel, Turn};
use ranzip_store::{SqliteRepository, SqliteWorkStore, database_path};
use ranzip_tools::{BuiltinConfig, register_builtin};
use ranzip_work::{CreateWork, WorkService, WorkSettings};
use serde_json::json;

pub struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        if model == "refused-model" {
            return Err("There is no model called refused-model.".into());
        }
        Ok(vec![(None, model.to_string())])
    }
}

pub struct World {
    pub hub: Arc<Hub>,
    pub registry: Arc<InMemoryToolRegistry>,
    pub service: Arc<WorkService>,
    pub original: PathBuf,
    pub engine: Engine,
    pub store: Arc<SqliteWorkStore>,
    pub home: PathBuf,
    pub model: Arc<ScriptedModel>,
    pub _dir: tempfile::TempDir,
}

pub fn git(dir: &Path, args: &[&str]) -> String {
    let out = Command::new("git").args(args).current_dir(dir).output().expect("git is installed");
    assert!(out.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

pub fn registry_of(w: &World) -> Arc<InMemoryToolRegistry> {
    w.registry.clone()
}

pub fn envelope() -> Envelope {
    Envelope {
        max_cost_micros: 5_000_000,
        max_active_minutes: 30,
        max_rounds: 4,
        max_agents: 2,
        agents: vec!["coder".into(), "reviewer".into()],
        access: vec!["read:*".into(), "write:src/*".into(), "exec:workspace".into()],
        commands: vec![vec!["echo".into()]],
        hosts: vec![],
        disk_mb: 512,
        permissions: Default::default(),
        crew: Default::default(),
        outbox: Default::default(),
    }
}

pub async fn world(turns: Vec<Turn>) -> World {
    let dir = tempfile::tempdir().unwrap();
    world_in(dir, turns).await
}

/// The same, in a folder the caller made (and keeps, when it means to).
pub async fn world_in(dir: tempfile::TempDir, turns: Vec<Turn>) -> World {
    world_in_with(dir, turns, false).await
}

/// A world whose coordinator can delegate to two agents, `coder` and `reviewer`, that exist in the hub.
pub async fn world_crew(turns: Vec<Turn>) -> World {
    world_in_with(tempfile::tempdir().unwrap(), turns, true).await
}

pub const DECISIONS: &str = "# Decisions\n\n## D1 — One file\nOwner: chief-architect\nBased on: docs/requirements.md, docs/plan.md\n\
Decision: Keep rooms and bookings in one file.\nWhy: One office.\n\n## Conflicts\nNone.\n\n## Assumptions\n- One process writes.\n";
pub const API: &str = "| Id | Method | Path | Input | Output | Errors | Requirements |\n|---|---|---|---|---|---|---|\n| A1 | POST | /bookings | {room, time} | 201 | 409 | R1.1 |\n";
pub const DATA: &str =
    "## E1 — Booking\n| Field | Type | Required | Rules |\n|---|---|---|---|\n| room | string | yes | exists |\n";
pub const TASKS: &str = r#"{"tasks":[{"id":"T1","title":"Keep bookings","owner":"coder","requirements":["R1.2","R2.1"],"provides":["E1"],"acceptance":["overlaps are refused"],"files":["src/store.js"],"estimate":{"steps":6,"tool_calls":10}},{"id":"T2","title":"Book a room","owner":"coder","depends_on":["T1"],"requirements":["R1.1"],"provides":["A1"],"uses":["E1"],"acceptance":["a booking is made"],"files":["src/server.js"],"estimate":{"steps":6,"tool_calls":10}}]}"#;

/// The architecture stage: the coordinator delegates to the chief architect, who reads, decides, closes the contracts and writes the
/// tasks; then the stage ends.
/// The build of the plan of `TASKS`: each task asked of its owner, which writes its file, and then marked done. The next call of
/// the run at the top is its fifth.
#[allow(dead_code)]
pub fn build_the_plan(first: (&str, &str), second: (&str, &str)) -> Vec<Turn> {
    let mut turns = Vec::new();
    for (number, (path, content)) in [first, second].into_iter().enumerate() {
        let id = number + 1;
        turns.extend([
            Turn::call(
                "agents.delegate",
                json!({"tasks": [{"agent": "coder", "task": "Write it.", "plan_task": format!("T{id}")}]}),
            ),
            Turn::call("workspace.write", json!({"path": path, "content": content})),
            Turn::Say("Written.".into()),
            Turn::call("work.progress", json!({"activities": [{"id": id, "title": "Build", "status": "done"}]})),
        ]);
    }
    turns
}

pub fn architecture_round() -> Vec<Turn> {
    architecture_round_with(TASKS)
}

/// The same, with the tasks the requirements of a test call for.
pub fn architecture_round_with(tasks: &str) -> Vec<Turn> {
    vec![
        // The coordinator hands over less than the job takes and names only some of the files, as models do: an architect still gets
        // its own limits and reads what it has to.
        Turn::call(
            "agents.delegate",
            json!({"tasks": [{"agent": "chief-architect", "task": "Close the design.",
                              "limits": {"steps": 3, "tool_calls": 3}, "files": ["docs/requirements.md"],
                              "expected_output": {"type": "object", "required": ["summary"]}}]}),
        ),
        Turn::call("workspace.read", json!({"path": "docs/requirements.md"})),
        Turn::call("workspace.read", json!({"path": "docs/plan.md"})),
        Turn::call("workspace.write", json!({"path": "docs/architecture/decisions.md", "content": DECISIONS})),
        Turn::call("workspace.write", json!({"path": "docs/architecture/api.md", "content": API})),
        Turn::call("workspace.write", json!({"path": "docs/architecture/data-model.md", "content": DATA})),
        Turn::call("workspace.write", json!({"path": "docs/architecture/tasks.json", "content": tasks})),
        Turn::Say("The design is closed.".into()),
        Turn::call("work.stage_done", json!({})),
    ]
}

/// The crew of a build, the chief architect who designs it, and the delegation between them.
pub async fn world_design(turns: Vec<Turn>) -> World {
    let w = world_crew(turns).await;
    w.hub.add_template_new("chief-architect", None, "for the test").await.unwrap();
    w
}

const CREW: [(&str, &str); 2] = [("coder", "Writes the code."), ("reviewer", "Reads what was written.")];

async fn world_in_with(dir: tempfile::TempDir, turns: Vec<Turn>, crew: bool) -> World {
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let original = base.join("project");
    std::fs::create_dir_all(original.join("src")).unwrap();
    git(&original, &["init", "--quiet", "--initial-branch=main"]);
    for (k, v) in [("user.name", "Ada"), ("user.email", "ada@example.com"), ("commit.gpgsign", "false")] {
        git(&original, &["config", k, v]);
    }
    std::fs::write(original.join("src/lib.rs"), "pub fn one() -> u32 { 1 }\n").unwrap();
    git(&original, &["add", "."]);
    git(&original, &["commit", "--quiet", "-m", "Start"]);
    wired(dir, turns, crew).await
}

/// The program started again on the same folder, after the one before stopped without tidying up.
#[allow(dead_code)]
pub async fn restarted(before: World, turns: Vec<Turn>) -> World {
    let World { _dir, engine, .. } = before;
    engine.abort();
    drop(engine);
    wired(_dir, turns, false).await
}

/// The services over the folder `dir`, which already holds the project.
async fn wired(dir: tempfile::TempDir, turns: Vec<Turn>, crew: bool) -> World {
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let home = base.join("home");
    let original = base.join("project");
    let tenant = TenantId::local();
    let secrets: Arc<dyn SecretStore> = Arc::new(Secrets::new());
    let registry = Arc::new(InMemoryToolRegistry::new());
    let hub = Arc::new(Hub::open(&home, tenant.clone(), secrets, registry.clone()).unwrap());
    hub.register_native_tools().unwrap();
    register_builtin(&*registry, &BuiltinConfig { notes_file: home.join("notes.json") }).unwrap();
    let repository = Arc::new(SqliteRepository::open(&database_path(&home)).unwrap());
    let config = EngineConfig { sole_owner: true, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let outbox = ranzip_work::runtime::outbox(&home).unwrap();
    let model = Arc::new(ScriptedModel::new(turns));
    let mut builder =
        Engine::builder(repository, model.clone()).tools(registry.clone()).outbox(outbox.clone()).config(config);
    if crew {
        for (slug, about) in CREW {
            let file = format!(
                "---\nranzip: agent/1\nslug: {slug}\nname: {slug}\ndescription: \"{about}\"\nmodels:\n  default: demo\n---\n\nYou work in a team.\n"
            );
            hub.import_agent(&file, None, None, false).await.unwrap();
        }
        builder = builder.delegation(hub.planner(Arc::new(Anything)));
    }
    let engine = builder.build();
    let service =
        ranzip_work::runtime::open(&home, tenant.clone(), hub.clone(), engine.clone(), Arc::new(Anything)).unwrap();
    ranzip_work::runtime::attach_outbox(&service, outbox, &hub, tenant);
    service.set_settings(WorkSettings { model: Some("demo".into()), max_iterations: 20 });
    let store = Arc::new(SqliteWorkStore::open(&database_path(&home)).unwrap());
    World { hub, registry, service, original, engine, store, home, model, _dir: dir }
}

pub fn request(world: &World) -> CreateWork {
    CreateWork {
        title: "Add two".into(),
        goal: "Add a function that returns two, and prove it runs.".into(),
        criteria: vec!["the command passes".into()],
        kind: WorkKind::Software,
        conversation: None,
        plan: None,
        envelope: envelope(),
        approved_by: "Luis".into(),
        repository: Some(world.original.clone()),
        structure: None,
        design: None,
    }
}

/// Follow the work until `done` says so, or fail after a while.
pub async fn until(service: &WorkService, id: WorkId, done: impl Fn(&Work) -> bool) -> Work {
    let started = Instant::now();
    loop {
        service.tick().await;
        let work = service.get(id).await.unwrap();
        if done(&work) {
            return work;
        }
        assert!(started.elapsed() < Duration::from_secs(60), "the work did not get there: {work:#?}");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
}

/// Follow the work until the script has only `left` turns. A round stopped before it took the turn that hangs it leaves that turn to
/// the next round, which then never ends.
#[allow(dead_code)]
pub async fn taken(w: &World, left: usize) {
    let started = Instant::now();
    while w.model.remaining() > left {
        w.service.tick().await;
        assert!(started.elapsed() < Duration::from_secs(60), "{} turns are left, not {left}", w.model.remaining());
        tokio::time::sleep(Duration::from_millis(20)).await;
    }
}

pub fn the_round_that_works() -> Vec<Turn> {
    vec![
        Turn::call(
            "work.progress",
            json!({"activities": [{"id": 1, "title": "Write the function", "owner": "coder", "status": "doing"}]}),
        ),
        Turn::call("workspace.write", json!({"path": "src/two.rs", "content": "pub fn two() -> u32 { 2 }\n"})),
        Turn::call("exec.run", json!({"program": "echo", "args": ["it", "runs"]})),
        Turn::call("work.deliver", json!({"summary": "Added src/two.rs and ran the check.", "evidence": ["call_3_0"]})),
        Turn::Say("The function is in src/two.rs and the check passed.".into()),
    ]
}
