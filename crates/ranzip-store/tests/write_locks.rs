//! A write that starts by reading waits for whoever holds the write lock instead of failing. A transaction that reads first and
//! takes the lock later is refused at once by SQLite ("database is locked"), whatever the busy timeout says.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ranzip_core::{AgentSlug, AgentSpec, AgentStore, TenantId, Timestamp, WorkflowSlug, WorkflowSpec, WorkflowStore};
use ranzip_store::{SqliteAgentStore, SqliteWorkflowStore, database_path};

const NOW: Timestamp = Timestamp(1_000);

/// Another program writing: it takes the write lock now and lets go a moment later.
fn busy(path: &Path) -> std::thread::JoinHandle<()> {
    let other = rusqlite::Connection::open(path).unwrap();
    other.execute_batch("BEGIN IMMEDIATE").unwrap();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        other.execute_batch("COMMIT").unwrap();
    })
}

#[tokio::test]
async fn workflows_are_made_and_published_while_another_program_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_path(dir.path());
    let store = SqliteWorkflowStore::open(&path).unwrap();
    let tenant = TenantId::local();

    let holder = busy(&path);
    let made = store
        .create_workflow(&tenant, WorkflowSlug::new("digest").unwrap(), WorkflowSpec::blank("Digest"), NOW)
        .await
        .unwrap();
    holder.join().unwrap();

    let holder = busy(&path);
    store.save_draft(&tenant, made.id, WorkflowSpec::blank("Digest, again"), NOW).await.unwrap();
    holder.join().unwrap();
}

#[tokio::test]
async fn agents_are_made_and_changed_while_another_program_writes() {
    let dir = tempfile::tempdir().unwrap();
    let path = database_path(dir.path());
    let store = SqliteAgentStore::open(&path).unwrap();
    let tenant = TenantId::local();
    let mut spec = AgentSpec::new(AgentSlug::new("writer").unwrap(), "Writer", "demo");

    let holder = busy(&path);
    let (agent, _) = store.create_agent(&tenant, spec.clone(), None, NOW).await.unwrap();
    holder.join().unwrap();

    spec.instructions = "Write plainly.".into();
    let holder = busy(&path);
    store.save_version(&tenant, agent.id, spec, None, NOW).await.unwrap();
    holder.join().unwrap();
}

fn sources(dir: &Path, found: &mut Vec<PathBuf>) {
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            sources(&path, found);
        } else if path.extension().is_some_and(|e| e == "rs") {
            found.push(path);
        }
    }
}

#[test]
fn no_store_opens_a_transaction_that_takes_the_write_lock_late() {
    let mut files = Vec::new();
    sources(&Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut files);
    assert!(files.len() > 5, "the sources were not found");
    let late: Vec<String> = files
        .iter()
        .flat_map(|path| {
            let text = std::fs::read_to_string(path).unwrap();
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            text.lines()
                .enumerate()
                .filter(|(_, line)| line.contains(".transaction()") || line.contains("unchecked_transaction"))
                .map(|(at, _)| format!("{name}:{}", at + 1))
                .collect::<Vec<_>>()
        })
        .collect();
    assert!(late.is_empty(), "use `transaction_with_behavior(TransactionBehavior::Immediate)`: {late:?}");
}

#[test]
fn programs_that_open_a_new_database_at_once_all_get_it() {
    for _ in 0..20 {
        let dir = tempfile::tempdir().unwrap();
        let path = database_path(dir.path());
        let opening: Vec<_> = (0..4)
            .map(|_| {
                let path = path.clone();
                std::thread::spawn(move || SqliteWorkflowStore::open(&path).map(|_| ()).map_err(|e| e.to_string()))
            })
            .collect();
        for one in opening {
            one.join().unwrap().unwrap();
        }
    }
}
