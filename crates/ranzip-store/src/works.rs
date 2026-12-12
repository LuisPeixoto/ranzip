//! The SQLite implementation of [`WorkStore`] (ADR-0092). It opens its own connection like the other stores and every query carries the
//! tenant. A piece of work is one record that is written whole, so its parts always agree, and its revision guards against two writers
//! (the service of the app and `ranzip serve`, or a round settling while a person answers a question). The journal is a table of its
//! own, only ever added to, with a number for each line.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;
use ranzip_core::reason::Reason;
use ranzip_core::work::{MAX_EVENTS, Work, WorkEvent, WorkEventKind, WorkFilter, WorkStore};
use ranzip_core::{Error, Result, TenantId, Timestamp, WorkId};
use rusqlite::{Connection as Db, OptionalExtension, TransactionBehavior, params, params_from_iter};

use crate::errors::storage;

/// The pieces of work listed when the caller names no limit.
const LISTED: u32 = 200;
/// The most one listing returns.
const MOST_LISTED: u32 = 500;
/// The most lines of the journal one call returns.
const MOST_EVENTS: u32 = 1000;

/// Stores the work the agents do in the same SQLite file as everything else.
#[derive(Clone)]
pub struct SqliteWorkStore {
    conn: Arc<Mutex<Db>>,
}

fn invalid(what: impl Into<String>) -> Error {
    Error::InvalidInput(what.into())
}

fn build(raw: (i64, String)) -> Result<Work> {
    let mut work: Work =
        serde_json::from_str(&raw.1).map_err(|e| Error::Storage(format!("a stored record could not be read: {e}")))?;
    work.revision = u64::try_from(raw.0).unwrap_or(0);
    Ok(work)
}

/// The record as text, refused if redacting it would change it: the record redacts what goes into it, so this only catches a mistake.
fn encode(work: &Work) -> Result<String> {
    let value = serde_json::to_value(work).map_err(storage)?;
    if ranzip_core::redact(value.clone()) != value {
        return Err(invalid("The record of this work holds something that looks like a secret, so it was not kept."));
    }
    serde_json::to_string(&value).map_err(storage)
}

impl SqliteWorkStore {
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

    /// Run blocking database work off the async threads.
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
impl WorkStore for SqliteWorkStore {
    async fn insert_work(&self, work: &Work) -> Result<()> {
        let doc = encode(work)?;
        let (id, tenant) = (work.id.to_string(), work.tenant.as_str().to_string());
        let conversation = work.conversation.as_ref().map(ToString::to_string);
        let (status, created) = (work.status.as_str(), work.created_at.millis());
        self.run(move |db| {
            db.execute(
                "INSERT INTO works (id, tenant, conversation, status, created_at, revision, doc)
                 VALUES (?1, ?2, ?3, ?4, ?5, 0, ?6)",
                params![id, tenant, conversation, status, created, doc],
            )
            .map_err(storage)?;
            Ok(())
        })
        .await
    }

    async fn work(&self, tenant: &TenantId, id: WorkId) -> Result<Option<Work>> {
        let (tenant, id) = (tenant.as_str().to_string(), id.to_string());
        self.run(move |db| {
            db.query_row("SELECT revision, doc FROM works WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(storage)?
            .map(build)
            .transpose()
        })
        .await
    }

    async fn works(&self, tenant: &TenantId, filter: &WorkFilter) -> Result<Vec<Work>> {
        let tenant = tenant.as_str().to_string();
        let conversation = filter.conversation.as_ref().map(ToString::to_string);
        let statuses: Vec<&'static str> =
            filter.status.as_ref().map(|list| list.iter().map(|s| s.as_str()).collect()).unwrap_or_default();
        let restrict = filter.status.is_some();
        let limit = filter.limit.map_or(LISTED, |n| n.clamp(1, MOST_LISTED));
        self.run(move |db| {
            // A list of states is a list of placeholders, never text put in the query.
            let marks = statuses.iter().enumerate().map(|(i, _)| format!("?{}", i + 4)).collect::<Vec<_>>().join(", ");
            let only = if restrict { format!("AND status IN ({marks})") } else { String::new() };
            let mut statement = db
                .prepare(&format!(
                    "SELECT revision, doc FROM works WHERE tenant = ?1 AND (?2 IS NULL OR conversation = ?2) {only}
                     ORDER BY created_at DESC, id DESC LIMIT ?3"
                ))
                .map_err(storage)?;
            let mut values: Vec<rusqlite::types::Value> =
                vec![tenant.into(), conversation.into(), i64::from(limit).into()];
            values.extend(statuses.iter().map(|s| rusqlite::types::Value::from((*s).to_string())));
            let rows =
                statement.query_map(params_from_iter(values), |r| Ok((r.get(0)?, r.get(1)?))).map_err(storage)?;
            rows.map(|row| build(row.map_err(storage)?)).collect()
        })
        .await
    }

    async fn running(&self, tenant: &TenantId) -> Result<Vec<Work>> {
        let tenant = tenant.as_str().to_string();
        self.run(move |db| {
            let mut statement = db
                .prepare(
                    "SELECT revision, doc FROM works WHERE tenant = ?1 AND status = 'running'
                     ORDER BY created_at, id",
                )
                .map_err(storage)?;
            let rows = statement.query_map(params![tenant], |r| Ok((r.get(0)?, r.get(1)?))).map_err(storage)?;
            rows.map(|row| build(row.map_err(storage)?)).collect()
        })
        .await
    }

    async fn save_work(&self, work: &mut Work) -> Result<()> {
        let read = work.revision;
        let mut next = work.clone();
        next.revision = read + 1;
        let doc = encode(&next)?;
        let (id, tenant) = (work.id.to_string(), work.tenant.as_str().to_string());
        let status = work.status.as_str();
        self.run(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
            let written = tx
                .execute(
                    "UPDATE works SET status = ?1, revision = revision + 1, doc = ?2
                     WHERE tenant = ?3 AND id = ?4 AND revision = ?5",
                    params![status, doc, tenant, id, i64::try_from(read).map_err(storage)?],
                )
                .map_err(storage)?;
            if written == 0 {
                let there: Option<i64> = tx
                    .query_row("SELECT 1 FROM works WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| r.get(0))
                    .optional()
                    .map_err(storage)?;
                return Err(match there {
                    Some(_) => Error::Refused(Box::new(Reason::new("work.changed", []))),
                    None => Error::Missing(format!("There is no piece of work {id}.")),
                });
            }
            tx.commit().map_err(storage)
        })
        .await?;
        work.revision = read + 1;
        Ok(())
    }

    async fn append_event(&self, mut event: WorkEvent) -> Result<WorkEvent> {
        let id = event.work.to_string();
        let at = event.at.millis();
        let kind = serde_json::to_value(event.kind).map_err(storage)?.as_str().unwrap_or("note").to_string();
        let text = ranzip_core::redact_text(&event.text);
        let stored = text.clone();
        let seq = self
            .run(move |db| {
                let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
                let there: Option<i64> = tx
                    .query_row("SELECT 1 FROM works WHERE id = ?1", [&id], |r| r.get(0))
                    .optional()
                    .map_err(storage)?;
                if there.is_none() {
                    return Err(Error::Missing(format!("There is no piece of work {id}.")));
                }
                let seq: i64 = tx
                    .query_row("SELECT COALESCE(MAX(seq), 0) + 1 FROM work_events WHERE work = ?1", [&id], |r| r.get(0))
                    .map_err(storage)?;
                tx.execute(
                    "INSERT INTO work_events (work, seq, at, kind, text) VALUES (?1, ?2, ?3, ?4, ?5)",
                    params![id, seq, at, kind, stored],
                )
                .map_err(storage)?;
                let keep = i64::try_from(MAX_EVENTS).unwrap_or(i64::MAX);
                tx.execute("DELETE FROM work_events WHERE work = ?1 AND seq <= ?2", params![id, seq - keep])
                    .map_err(storage)?;
                tx.commit().map_err(storage)?;
                Ok(u64::try_from(seq).unwrap_or(0))
            })
            .await?;
        event.seq = seq;
        event.text = text;
        Ok(event)
    }

    async fn events(&self, tenant: &TenantId, id: WorkId, after: u64, limit: u32) -> Result<Vec<WorkEvent>> {
        let (tenant, id) = (tenant.as_str().to_string(), id.to_string());
        let after = i64::try_from(after).unwrap_or(i64::MAX);
        let limit = limit.clamp(1, MOST_EVENTS);
        self.run(move |db| {
            let mut statement = db
                .prepare(
                    "SELECT e.work, e.seq, e.at, e.kind, e.text FROM work_events e JOIN works w ON w.id = e.work
                     WHERE w.tenant = ?1 AND e.work = ?2 AND e.seq > ?3 ORDER BY e.seq LIMIT ?4",
                )
                .map_err(storage)?;
            let rows = statement
                .query_map(params![tenant, id, after, i64::from(limit)], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, i64>(1)?,
                        r.get::<_, i64>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                    ))
                })
                .map_err(storage)?;
            rows.map(|row| {
                let (work, seq, at, kind, text) = row.map_err(storage)?;
                let kind: WorkEventKind = serde_json::from_value(serde_json::Value::String(kind))
                    .map_err(|e| Error::Storage(format!("a journal line could not be read: {e}")))?;
                Ok(WorkEvent {
                    work: work.parse().map_err(|_| Error::Storage("a journal line has no piece of work".into()))?,
                    seq: u64::try_from(seq).unwrap_or(0),
                    at: Timestamp(at),
                    kind,
                    text,
                })
            })
            .collect()
        })
        .await
    }

    async fn delete_work(&self, tenant: &TenantId, id: WorkId) -> Result<bool> {
        let (tenant, id) = (tenant.as_str().to_string(), id.to_string());
        self.run(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
            let owned: Option<i64> = tx
                .query_row("SELECT 1 FROM works WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| r.get(0))
                .optional()
                .map_err(storage)?;
            if owned.is_none() {
                return Ok(false);
            }
            tx.execute("DELETE FROM work_events WHERE work = ?1", [&id]).map_err(storage)?;
            // What was waiting to be sent goes with the work: nothing is left that could be sent for a work that is gone.
            tx.execute("DELETE FROM outbox WHERE tenant = ?1 AND work = ?2", params![tenant, id]).map_err(storage)?;
            tx.execute("DELETE FROM works WHERE tenant = ?1 AND id = ?2", params![tenant, id]).map_err(storage)?;
            tx.commit().map_err(storage)?;
            let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
            Ok(true)
        })
        .await
    }
}

#[cfg(test)]
mod tests {
    use ranzip_core::{Envelope, NewWork, WorkKind, WorkStatus};

    use super::*;

    fn envelope() -> Envelope {
        Envelope {
            max_cost_micros: 1_000_000,
            max_active_minutes: 30,
            max_rounds: 3,
            max_agents: 2,
            agents: vec!["coder".into()],
            access: vec!["read:*".into()],
            commands: vec![],
            hosts: vec![],
            disk_mb: 128,
            permissions: Default::default(),
            crew: Default::default(),
            outbox: Default::default(),
        }
    }

    fn tenant(name: &str) -> TenantId {
        name.parse().unwrap()
    }

    fn work(owner: &str, title: &str, at: i64) -> Work {
        Work::new(
            NewWork {
                tenant: tenant(owner),
                title: title.into(),
                goal: "Do the thing".into(),
                criteria: vec![],
                kind: WorkKind::Other,
                conversation: None,
                plan: None,
                envelope: envelope(),
                approved_by: "Luis".into(),
            },
            Timestamp(at),
        )
        .unwrap()
    }

    #[tokio::test]
    async fn a_piece_of_work_is_kept_and_read_back_whole_with_its_revision() {
        let store = SqliteWorkStore::open_in_memory().unwrap();
        let mut w = work("local", "First", 10);
        store.insert_work(&w).await.unwrap();
        let read = store.work(&w.tenant, w.id).await.unwrap().unwrap();
        assert_eq!(read, w);
        w.begin_round(Timestamp(20)).unwrap();
        store.save_work(&mut w).await.unwrap();
        assert_eq!(w.revision, 1);
        let again = store.work(&w.tenant, w.id).await.unwrap().unwrap();
        assert_eq!((again.revision, again.rounds.len(), again.status), (1, 1, WorkStatus::Running));
        assert!(store.work(&w.tenant, WorkId::new()).await.unwrap().is_none());
    }

    #[tokio::test]
    async fn two_writers_do_not_overwrite_each_other_and_the_loser_is_told() {
        let store = SqliteWorkStore::open_in_memory().unwrap();
        let w = work("local", "Shared", 10);
        store.insert_work(&w).await.unwrap();
        let (mut one, mut two) = (w.clone(), w.clone());
        one.begin_round(Timestamp(20)).unwrap();
        store.save_work(&mut one).await.unwrap();
        two.report_problem(1, "something", Timestamp(21)).unwrap();
        let lost = store.save_work(&mut two).await.unwrap_err();
        assert!(matches!(lost, Error::Refused(_)), "{lost:?}");
        let kept = store.work(&w.tenant, w.id).await.unwrap().unwrap();
        assert!(kept.problems.is_empty() && kept.rounds.len() == 1, "the first write stands");
        let mut gone = work("local", "Gone", 11);
        assert!(matches!(store.save_work(&mut gone).await.unwrap_err(), Error::Missing(_)));
    }

    #[tokio::test]
    async fn pieces_of_work_are_listed_newest_first_by_state_and_conversation_and_never_across_tenants() {
        let store = SqliteWorkStore::open_in_memory().unwrap();
        let conversation: ranzip_core::ConversationId = "assistant-abc".parse().unwrap();
        let a = work("local", "A", 10);
        let mut b = work("local", "B", 20);
        b.conversation = Some(conversation.clone());
        let other = work("someone-else", "Other", 30);
        for w in [&a, &b, &other] {
            store.insert_work(w).await.unwrap();
        }
        b.begin_round(Timestamp(21)).unwrap();
        store.save_work(&mut b).await.unwrap();
        let local = TenantId::local();
        let all = store.works(&local, &WorkFilter::default()).await.unwrap();
        assert_eq!(all.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), ["B", "A"]);
        let running = store
            .works(&local, &WorkFilter { status: Some(vec![WorkStatus::Running]), ..Default::default() })
            .await
            .unwrap();
        assert_eq!(running.len(), 1);
        let two = store
            .works(
                &local,
                &WorkFilter { status: Some(vec![WorkStatus::Planned, WorkStatus::Running]), ..Default::default() },
            )
            .await
            .unwrap();
        assert_eq!(two.len(), 2);
        let none = store.works(&local, &WorkFilter { status: Some(vec![]), ..Default::default() }).await.unwrap();
        assert!(none.is_empty(), "an empty list of states is no state, not every state");
        let from =
            store.works(&local, &WorkFilter { conversation: Some(conversation), ..Default::default() }).await.unwrap();
        assert_eq!(from.len(), 1);
        assert_eq!(store.works(&local, &WorkFilter { limit: Some(1), ..Default::default() }).await.unwrap().len(), 1);
        assert_eq!(store.running(&local).await.unwrap().len(), 1);
        assert!(store.work(&local, other.id).await.unwrap().is_none(), "another tenant's work is not here");
        assert!(!store.delete_work(&local, other.id).await.unwrap(), "and cannot be deleted from here");
        let mut stolen = a.clone();
        stolen.tenant = tenant("someone-else");
        assert!(store.save_work(&mut stolen).await.is_err(), "a record cannot be written into another tenant");
    }

    #[tokio::test]
    async fn the_journal_gets_a_number_for_each_line_is_read_from_a_place_and_keeps_only_the_last_lines() {
        let store = SqliteWorkStore::open_in_memory().unwrap();
        let w = work("local", "Journal", 10);
        store.insert_work(&w).await.unwrap();
        let line = |n: u64| WorkEvent::new(w.id, Timestamp(n as i64), WorkEventKind::Note, &format!("line {n}"));
        for n in 1..=3 {
            assert_eq!(store.append_event(line(n)).await.unwrap().seq, n);
        }
        let local = TenantId::local();
        let all = store.events(&local, w.id, 0, 100).await.unwrap();
        assert_eq!(all.iter().map(|e| e.seq).collect::<Vec<_>>(), [1, 2, 3]);
        assert_eq!((all[1].kind, all[1].text.as_str(), all[1].at), (WorkEventKind::Note, "line 2", Timestamp(2)));
        assert_eq!(store.events(&local, w.id, 2, 100).await.unwrap().len(), 1, "from the line after 2");
        assert_eq!(store.events(&local, w.id, 0, 2).await.unwrap().len(), 2);
        assert!(store.events(&tenant("someone-else"), w.id, 0, 100).await.unwrap().is_empty());
        let nowhere = WorkEvent::new(WorkId::new(), Timestamp(1), WorkEventKind::Note, "x");
        assert!(store.append_event(nowhere).await.is_err());
        let leaky =
            WorkEvent::new(w.id, Timestamp(9), WorkEventKind::Note, "key ghp_abcdefghijklmnopqrstuvwxyz0123456789");
        let secret = store.append_event(leaky).await.unwrap();
        assert!(!secret.text.contains("ghp_abcdefghij"));
        for n in 5..=MAX_EVENTS + 20 {
            store.append_event(line(n)).await.unwrap();
        }
        let oldest = store.events(&local, w.id, 0, 5).await.unwrap();
        assert!(oldest.first().unwrap().seq > 20, "the oldest lines went");
        let newest = store.events(&local, w.id, MAX_EVENTS, 1000).await.unwrap();
        assert_eq!(newest.last().unwrap().seq, MAX_EVENTS + 20, "the newest stayed");
    }

    #[tokio::test]
    async fn deleting_a_piece_of_work_takes_its_journal_with_it() {
        let store = SqliteWorkStore::open_in_memory().unwrap();
        let w = work("local", "Short", 10);
        store.insert_work(&w).await.unwrap();
        store.append_event(WorkEvent::new(w.id, Timestamp(1), WorkEventKind::Created, "made")).await.unwrap();
        let local = TenantId::local();
        assert!(store.delete_work(&local, w.id).await.unwrap());
        assert!(store.work(&local, w.id).await.unwrap().is_none());
        assert!(store.events(&local, w.id, 0, 10).await.unwrap().is_empty());
        assert!(!store.delete_work(&local, w.id).await.unwrap(), "nothing left to delete");
    }

    #[tokio::test]
    async fn a_record_that_holds_a_secret_is_not_kept() {
        let store = SqliteWorkStore::open_in_memory().unwrap();
        let mut w = work("local", "Careful", 10);
        // The record redacts what goes into it; one that was edited around that is refused when it is kept.
        w.title = "token ghp_abcdefghijklmnopqrstuvwxyz0123456789".into();
        assert!(store.insert_work(&w).await.is_err());
    }
}
