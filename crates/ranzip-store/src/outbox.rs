//! The SQLite implementation of [`OutboxStore`] (ADR-0103). It opens its own connection like the other stores. What waits in the outbox
//! is stored exactly as the agent asked, and the state moves only by one conditional update, so of two callers that try to send the same
//! item only one is told it may.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;
use ranzip_core::{
    Error, OUTBOX_RESULT_CHARS, OutboxId, OutboxItem, OutboxSink, OutboxState, OutboxStore, QueuedItem, Result,
    TenantId, Timestamp, WorkId,
};
use rusqlite::{Connection as Db, OptionalExtension, params};

use crate::errors::storage;

/// The most items one work may hold: past it a call is refused, so one run cannot fill the disk with things to send.
pub const MOST_ITEMS: u32 = 200;
/// The largest arguments one item keeps, in bytes.
pub const MOST_BYTES: usize = 64 * 1024;

/// Stores the outbox in the same SQLite file as everything else.
#[derive(Clone)]
pub struct SqliteOutboxStore {
    conn: Arc<Mutex<Db>>,
}

fn read(text: &str) -> Result<OutboxItem> {
    serde_json::from_str(text).map_err(|e| Error::Storage(format!("a stored outbox item could not be read: {e}")))
}

fn cut(text: String) -> String {
    text.chars().take(OUTBOX_RESULT_CHARS).collect()
}

impl SqliteOutboxStore {
    /// Open the database at `path` (creating and migrating it when needed) with its own connection.
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)
                .map_err(|e| Error::Storage(format!("could not create {}: {e}", parent.display())))?;
        }
        Self::prepare(Db::open(path).map_err(storage)?, true)
    }

    /// A database in memory, for tests.
    pub fn open_in_memory() -> Result<Self> {
        Self::prepare(Db::open_in_memory().map_err(storage)?, false)
    }

    fn prepare(mut conn: Db, file: bool) -> Result<Self> {
        conn.busy_timeout(std::time::Duration::from_secs(5)).map_err(storage)?;
        if file {
            crate::schema::use_wal(&conn).map_err(storage)?;
            conn.pragma_update(None, "synchronous", "NORMAL").map_err(storage)?;
        }
        conn.pragma_update(None, "secure_delete", "ON").map_err(storage)?;
        crate::schema::migrate(&mut conn).map_err(Error::Storage)?;
        Ok(Self { conn: Arc::new(Mutex::new(conn)) })
    }

    async fn run<T, F>(&self, work: F) -> Result<T>
    where
        T: Send + 'static,
        F: FnOnce(&mut Db) -> Result<T> + Send + 'static,
    {
        let conn = self.conn.clone();
        tokio::task::spawn_blocking(move || work(&mut conn.lock()))
            .await
            .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }
}

#[async_trait]
impl OutboxSink for SqliteOutboxStore {
    async fn queue(&self, queued: QueuedItem) -> Result<OutboxItem> {
        let bytes = queued.arguments.to_string().len();
        if bytes > MOST_BYTES {
            return Err(Error::InvalidInput(format!(
                "The call is {bytes} bytes long, and the outbox keeps at most {MOST_BYTES} for one call."
            )));
        }
        let item = OutboxItem {
            id: OutboxId::new(),
            work: queued.work,
            execution: queued.execution,
            call_id: queued.call_id.clone(),
            agent: queued.agent,
            tool: queued.tool,
            arguments: queued.arguments,
            call_hash: queued.call_hash,
            preview: queued.preview,
            state: OutboxState::Pending,
            queued_at: queued.at,
            decided_at: None,
            decided_by: None,
            result: None,
            error: None,
        };
        let doc = serde_json::to_string(&item).map_err(storage)?;
        let tenant = queued.tenant.as_str().to_string();
        let (work, execution, call_id) = (item.work.to_string(), item.execution.to_string(), queued.call_id);
        self.run(move |db| {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
            // The same call of the same run is the same item: a run that is replayed after a crash does not queue it twice.
            let existing: Option<String> = tx
                .query_row(
                    "SELECT doc FROM outbox WHERE execution = ?1 AND call_id = ?2",
                    params![execution, call_id],
                    |r| r.get(0),
                )
                .optional()
                .map_err(storage)?;
            if let Some(doc) = existing {
                return read(&doc);
            }
            let held: u32 = tx
                .query_row("SELECT COUNT(*) FROM outbox WHERE tenant = ?1 AND work = ?2", params![tenant, work], |r| {
                    r.get(0)
                })
                .map_err(storage)?;
            if held >= MOST_ITEMS {
                return Err(Error::InvalidInput(format!(
                    "The outbox of this work already holds {held} items, which is the most it keeps."
                )));
            }
            tx.execute(
                "INSERT INTO outbox (id, tenant, work, execution, call_id, state, queued_at, doc)
                 VALUES (?1, ?2, ?3, ?4, ?5, 'pending', ?6, ?7)",
                params![item.id.to_string(), tenant, work, execution, call_id, item.queued_at.millis(), doc],
            )
            .map_err(storage)?;
            tx.commit().map_err(storage)?;
            Ok(item)
        })
        .await
    }
}

#[async_trait]
impl OutboxStore for SqliteOutboxStore {
    async fn items(&self, tenant: &TenantId, work: WorkId) -> Result<Vec<OutboxItem>> {
        let (tenant, work) = (tenant.as_str().to_string(), work.to_string());
        self.run(move |db| {
            let mut statement = db
                .prepare("SELECT doc FROM outbox WHERE tenant = ?1 AND work = ?2 ORDER BY queued_at, id")
                .map_err(storage)?;
            let rows = statement.query_map(params![tenant, work], |r| r.get::<_, String>(0)).map_err(storage)?;
            rows.map(|row| read(&row.map_err(storage)?)).collect()
        })
        .await
    }

    async fn item(&self, tenant: &TenantId, id: OutboxId) -> Result<Option<OutboxItem>> {
        let (tenant, id) = (tenant.as_str().to_string(), id.to_string());
        self.run(move |db| {
            db.query_row("SELECT doc FROM outbox WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .map_err(storage)?
            .map(|doc| read(&doc))
            .transpose()
        })
        .await
    }

    async fn transition(
        &self,
        tenant: &TenantId,
        id: OutboxId,
        from: &[OutboxState],
        to: OutboxState,
        by: &str,
        at: Timestamp,
        result: Option<String>,
        error: Option<String>,
    ) -> Result<Option<OutboxItem>> {
        let (tenant, id, by) = (tenant.as_str().to_string(), id.to_string(), by.to_string());
        let from: Vec<&'static str> = from.iter().map(|s| s.as_str()).collect();
        self.run(move |db| {
            let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
            let found: Option<(String, String)> = tx
                .query_row("SELECT state, doc FROM outbox WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| {
                    Ok((r.get(0)?, r.get(1)?))
                })
                .optional()
                .map_err(storage)?;
            let Some((state, doc)) = found else { return Ok(None) };
            if !from.contains(&state.as_str()) {
                return Ok(None);
            }
            let mut item = read(&doc)?;
            item.state = to;
            item.decided_at = Some(at);
            item.decided_by = Some(by);
            item.result = result.map(cut);
            item.error = error.map(cut);
            let doc = serde_json::to_string(&item).map_err(storage)?;
            let changed = tx
                .execute(
                    "UPDATE outbox SET state = ?1, doc = ?2 WHERE tenant = ?3 AND id = ?4 AND state = ?5",
                    params![to.as_str(), doc, tenant, id, state],
                )
                .map_err(storage)?;
            tx.commit().map_err(storage)?;
            Ok((changed == 1).then_some(item))
        })
        .await
    }

    async fn counts(&self, tenant: &TenantId, work: WorkId) -> Result<(u32, u32)> {
        let (tenant, work) = (tenant.as_str().to_string(), work.to_string());
        self.run(move |db| {
            db.query_row(
                "SELECT COALESCE(SUM(state IN ('pending', 'failed')), 0), COALESCE(SUM(state = 'releasing'), 0)
                 FROM outbox WHERE tenant = ?1 AND work = ?2",
                params![tenant, work],
                |r| Ok((r.get(0)?, r.get(1)?)),
            )
            .map_err(storage)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use ranzip_core::ExecutionId;

    fn queued(work: WorkId, execution: ExecutionId, call: &str) -> QueuedItem {
        QueuedItem {
            tenant: TenantId::local(),
            work,
            execution,
            call_id: call.into(),
            agent: Some("coder".into()),
            tool: "git.push".into(),
            arguments: json!({"remote": "origin", "branch": "feat/a", "commit": "0".repeat(40)}),
            call_hash: "hash".into(),
            preview: "Push feat/a to origin".into(),
            at: Timestamp(10),
        }
    }

    #[tokio::test]
    async fn a_call_is_kept_as_asked_once_and_listed_with_the_work() {
        let store = SqliteOutboxStore::open_in_memory().unwrap();
        let (work, run) = (WorkId::new(), ExecutionId::new());
        let first = store.queue(queued(work, run, "c1")).await.unwrap();
        let again = store.queue(queued(work, run, "c1")).await.unwrap();
        assert_eq!(first.id, again.id, "the same call of the same run is the same item");
        store.queue(queued(work, run, "c2")).await.unwrap();
        store.queue(queued(WorkId::new(), run, "c3")).await.unwrap();
        let items = store.items(&TenantId::local(), work).await.unwrap();
        assert_eq!(items.len(), 2, "another work's items are not listed");
        assert_eq!(items[0].arguments["branch"], "feat/a");
        assert_eq!(items[0].state, OutboxState::Pending);
        assert_eq!(store.counts(&TenantId::local(), work).await.unwrap(), (2, 0));
        assert!(store.items(&TenantId::new("other").unwrap(), work).await.unwrap().is_empty(), "tenants stay apart");
    }

    #[tokio::test]
    async fn of_two_callers_that_send_the_same_item_only_one_is_let() {
        let store = SqliteOutboxStore::open_in_memory().unwrap();
        let item = store.queue(queued(WorkId::new(), ExecutionId::new(), "c1")).await.unwrap();
        let tenant = TenantId::local();
        let one = store
            .transition(
                &tenant,
                item.id,
                &[OutboxState::Pending, OutboxState::Failed],
                OutboxState::Releasing,
                "luis",
                Timestamp(20),
                None,
                None,
            )
            .await
            .unwrap();
        let two = store
            .transition(
                &tenant,
                item.id,
                &[OutboxState::Pending, OutboxState::Failed],
                OutboxState::Releasing,
                "luis",
                Timestamp(21),
                None,
                None,
            )
            .await
            .unwrap();
        assert!(one.is_some() && two.is_none(), "the second finds it already being sent");
        let sent = store
            .transition(
                &tenant,
                item.id,
                &[OutboxState::Releasing],
                OutboxState::Sent,
                "luis",
                Timestamp(22),
                Some("ok".into()),
                None,
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(
            (sent.state, sent.result.as_deref(), sent.decided_by.as_deref()),
            (OutboxState::Sent, Some("ok"), Some("luis"))
        );
        // A sent item is never sent again, and an item that does not exist is not found.
        assert!(
            store
                .transition(
                    &tenant,
                    item.id,
                    &[OutboxState::Pending, OutboxState::Failed],
                    OutboxState::Releasing,
                    "luis",
                    Timestamp(23),
                    None,
                    None
                )
                .await
                .unwrap()
                .is_none()
        );
        assert!(
            store
                .transition(
                    &tenant,
                    OutboxId::new(),
                    &[OutboxState::Pending],
                    OutboxState::Discarded,
                    "luis",
                    Timestamp(23),
                    None,
                    None
                )
                .await
                .unwrap()
                .is_none()
        );
    }

    #[tokio::test]
    async fn an_item_that_is_too_big_or_one_too_many_is_refused_and_the_result_is_cut() {
        let store = SqliteOutboxStore::open_in_memory().unwrap();
        let work = WorkId::new();
        let mut big = queued(work, ExecutionId::new(), "c1");
        big.arguments = json!({"text": "x".repeat(MOST_BYTES + 1)});
        assert!(store.queue(big).await.is_err());
        for n in 0..MOST_ITEMS {
            store.queue(queued(work, ExecutionId::new(), &format!("c{n}"))).await.unwrap();
        }
        let refused = store.queue(queued(work, ExecutionId::new(), "one-more")).await.unwrap_err();
        assert!(refused.to_string().contains("already holds"), "{refused}");
        let first = store.items(&TenantId::local(), work).await.unwrap().remove(0);
        let done = store
            .transition(
                &TenantId::local(),
                first.id,
                &[OutboxState::Pending],
                OutboxState::Failed,
                "luis",
                Timestamp(1),
                None,
                Some("e".repeat(OUTBOX_RESULT_CHARS * 2)),
            )
            .await
            .unwrap()
            .unwrap();
        assert_eq!(done.error.unwrap().chars().count(), OUTBOX_RESULT_CHARS);
    }
}
