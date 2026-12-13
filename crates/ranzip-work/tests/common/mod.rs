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
    pub registry: Arc<InMemoryToolRegistry>,
    pub service: Arc<WorkService>,
    pub original: PathBuf,
    pub engine: Engine,
    pub store: Arc<SqliteWorkStore>,
    pub home: PathBuf,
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

const CREW: [(&str, &str); 2] = [("coder", "Writes the code."), ("reviewer", "Reads what was written.")];

async fn world_in_with(dir: tempfile::TempDir, turns: Vec<Turn>, crew: bool) -> World {
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let home = base.join("home");
    let original = base.join("project");
    std::fs::create_dir_all(original.join("src")).unwrap();
    git(&original, &["init", "--quiet", "--initial-branch=main"]);
    for (k, v) in [("user.name", "Ada"), ("user.email", "ada@example.com"), ("commit.gpgsign", "false")] {
        git(&original, &["config", k, v]);
    }
    std::fs::write(original.join("src/lib.rs"), "pub fn one() -> u32 { 1 }\n").unwrap();
    git(&original, &["add", "."]);
    git(&original, &["commit", "--quiet", "-m", "Start"]);

    let tenant = TenantId::local();
    let secrets: Arc<dyn SecretStore> = Arc::new(Secrets::new());
    let registry = Arc::new(InMemoryToolRegistry::new());
    let hub = Arc::new(Hub::open(&home, tenant.clone(), secrets, registry.clone()).unwrap());
    hub.register_native_tools().unwrap();
    register_builtin(&*registry, &BuiltinConfig { notes_file: home.join("notes.json") }).unwrap();
    let repository = Arc::new(SqliteRepository::open(&database_path(&home)).unwrap());
    let config = EngineConfig { sole_owner: true, lease_ttl_ms: 1_000, ..EngineConfig::default() };
    let outbox = ranzip_work::runtime::outbox(&home).unwrap();
    let mut builder = Engine::builder(repository, Arc::new(ScriptedModel::new(turns)))
        .tools(registry.clone())
        .outbox(outbox.clone())
        .config(config);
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
    World { registry, service, original, engine, store, home, _dir: dir }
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
