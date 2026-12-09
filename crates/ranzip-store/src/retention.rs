//! Retention (ADR-0044): what happens to a finished run that is old enough.
//!
//! A run is eligible when it and every run in its tree has finished and is older than the cutoff. *Compact* removes what is bulky (events,
//! checkpoints, tool calls, approvals, the recall snapshot) and keeps the run itself with its request, its answer, its usage, its cost and its
//! times, so lists, spend figures and budgets stay as they were. *Delete* removes the run too, unless a task, a workflow run, a report or an
//! organisation event refers to it, in which case it is compacted instead.
//!
//! Work is done in small transactions so it never holds the database for long, and `preview` counts without changing anything.
//!
//! A person may also delete runs one by one (ADR-0086): [`SqliteRetention::erase`] removes everything a run said and read, from every table
//! and from the log, and leaves a row with its numbers, so that no budget is reset by deleting.

use std::collections::{HashMap, HashSet};
use std::path::Path;
use std::sync::Arc;

use crate::errors::storage;
use parking_lot::Mutex;
use ranzip_core::{
    AgentId, AppSettings, Clock, ConversationId, EVAL_LABEL, EraseReport, Error, EvalRunId, Execution, ExecutionId,
    KeepReason, KeptRun, Result, RetentionMode, RetentionReport, SettingsCell, TenantId, Timestamp, exchange_key,
    operation_key,
};
use rusqlite::{Connection as Db, OptionalExtension, params};
use tokio_util::sync::CancellationToken;

/// How many runs one transaction handles.
const BATCH: usize = 200;

/// Applies retention to the same SQLite file as everything else.
#[derive(Clone)]
pub struct SqliteRetention {
    conn: Arc<Mutex<Db>>,
}

impl SqliteRetention {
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

    /// One pass for the saved settings: `None` when retention is off. `now` is when it is, so the cutoff is `days` before it.
    pub async fn pass(
        &self,
        tenant: &TenantId,
        settings: &AppSettings,
        now: Timestamp,
        dry_run: bool,
    ) -> Result<Option<RetentionReport>> {
        let Some(days) = settings.retention.days else { return Ok(None) };
        let cutoff = Timestamp(now.millis().saturating_sub(i64::from(days) * 86_400_000));
        let mode = settings.retention.mode;
        Ok(Some(if dry_run {
            self.preview(tenant, cutoff, mode).await?
        } else {
            self.apply(tenant, cutoff, mode).await?
        }))
    }

    /// Run a pass ten minutes after the program starts and then once a day, for as long as the program runs. It reads the settings each time, so
    /// turning retention on or off needs no restart, and a pass that fails is logged and tried again the next day.
    pub fn run_daily(
        &self,
        tenant: TenantId,
        settings: SettingsCell,
        clock: Arc<dyn Clock>,
        stop: CancellationToken,
    ) -> tokio::task::JoinHandle<()> {
        let retention = self.clone();
        tokio::spawn(async move {
            let mut wait = std::time::Duration::from_secs(600);
            loop {
                tokio::select! {
                    _ = tokio::time::sleep(wait) => {}
                    _ = stop.cancelled() => return,
                }
                wait = std::time::Duration::from_secs(86_400);
                match retention.pass(&tenant, &settings.get(), clock.now(), false).await {
                    Ok(Some(report)) if report.runs > 0 => tracing::info!(
                        runs = report.runs,
                        deleted = report.deleted,
                        compacted = report.compacted,
                        bytes = report.bytes,
                        "retention made room"
                    ),
                    Ok(_) => {}
                    Err(error) => tracing::warn!(%error, "retention could not run; it tries again tomorrow"),
                }
            }
        })
    }

    /// What `apply` would do with the same arguments, without changing anything.
    pub async fn preview(&self, tenant: &TenantId, cutoff: Timestamp, mode: RetentionMode) -> Result<RetentionReport> {
        self.work(tenant, cutoff, mode, true).await
    }

    /// Compact or delete the runs of `tenant` that finished before `cutoff`.
    pub async fn apply(&self, tenant: &TenantId, cutoff: Timestamp, mode: RetentionMode) -> Result<RetentionReport> {
        self.work(tenant, cutoff, mode, false).await
    }

    /// Delete the runs a person chose, each with everything it started. A run that cannot go is reported and left whole.
    pub async fn erase(&self, tenant: &TenantId, ids: &[ExecutionId]) -> Result<EraseReport> {
        self.erase_with(tenant, ids, EraseOptions::default()).await
    }

    /// [`erase`](Self::erase), with what else the person asked to go.
    pub async fn erase_with(
        &self,
        tenant: &TenantId,
        ids: &[ExecutionId],
        options: EraseOptions,
    ) -> Result<EraseReport> {
        let (conn, tenant, ids) = (self.conn.clone(), tenant.clone(), ids.to_vec());
        tokio::task::spawn_blocking(move || erase(&mut conn.lock(), &tenant, &ids, options))
            .await
            .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }

    /// The runs a person asked for in a conversation (every conversation when `None`), of one agent when given, oldest first:
    /// what deleting a conversation deletes.
    pub async fn conversation_roots(
        &self,
        tenant: &TenantId,
        conversation: Option<&ConversationId>,
        agent: Option<AgentId>,
    ) -> Result<Vec<ExecutionId>> {
        let (conn, tenant) = (self.conn.clone(), tenant.clone());
        let (conversation, agent) = (conversation.map(ToString::to_string), agent.map(|a| a.to_string()));
        tokio::task::spawn_blocking(move || {
            ids_where(
                &conn.lock(),
                "SELECT id FROM executions WHERE tenant = ?1 AND parent IS NULL AND erased = 0 AND conversation IS NOT NULL
                 AND (?2 IS NULL OR conversation = ?2) AND (?3 IS NULL OR agent = ?3) ORDER BY created_at, id",
                params![tenant.as_str(), conversation, agent],
            )
        })
        .await
        .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }

    /// The conversations of a caller that marks its runs with `label` set to `true`, in conversations named from `prefix`, newest
    /// first. The grouping is done here, over every run, so a long conversation keeps its first question as its title and its
    /// run count, and an old one does not drop off a list that read only the newest runs. A name a person gave wins over the
    /// first question.
    pub async fn labelled_conversations(
        &self,
        tenant: &TenantId,
        prefix: &str,
        label: &str,
        limit: usize,
    ) -> Result<Vec<ranzip_core::AgentConversation>> {
        if label.is_empty() || !label.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
            return Err(Error::InvalidInput("A label is letters, digits and underscores.".into()));
        }
        let (conn, tenant) = (self.conn.clone(), tenant.clone());
        let like = format!("{}%", prefix.replace('\\', "\\\\").replace('%', "\\%").replace('_', "\\_"));
        let path = format!("$.request.metadata.{label}");
        tokio::task::spawn_blocking(move || {
            let db = conn.lock();
            let mut statement = db
                .prepare(
                    "SELECT e.conversation, COUNT(*), MAX(e.created_at),
                        COALESCE(
                          (SELECT title FROM conversation_titles t WHERE t.tenant = e.tenant AND t.conversation = e.conversation),
                          (SELECT json_extract(e2.doc, '$.request.prompt') FROM executions e2
                           WHERE e2.tenant = e.tenant AND e2.conversation = e.conversation AND e2.parent IS NULL AND e2.erased = 0
                             AND json_extract(e2.doc, ?4) = 'true'
                           ORDER BY e2.created_at ASC, e2.id ASC LIMIT 1)),
                        SUM(e.state NOT IN ('completed', 'failed', 'cancelled'))
                     FROM executions e
                     WHERE e.tenant = ?1 AND e.parent IS NULL AND e.erased = 0 AND e.conversation LIKE ?2 ESCAPE '\\'
                       AND json_extract(e.doc, ?4) = 'true'
                     GROUP BY e.conversation ORDER BY MAX(e.created_at) DESC, e.conversation LIMIT ?3",
                )
                .map_err(storage)?;
            let rows = statement
                .query_map(params![tenant.as_str(), like, limit.max(1) as i64, path], |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, u32>(1)?,
                        row.get::<_, i64>(2)?,
                        row.get::<_, Option<String>>(3)?,
                        row.get::<_, i64>(4)?,
                    ))
                })
                .map_err(storage)?;
            rows.map(|r| {
                let (conversation, runs, last, title, going) = r.map_err(storage)?;
                Ok(ranzip_core::AgentConversation {
                    going: going > 0,
                    conversation: ConversationId::new(conversation).map_err(storage)?,
                    title: title.unwrap_or_default().trim().chars().take(80).collect(),
                    runs,
                    last_at: Timestamp(last),
                })
            })
            .collect()
        })
        .await
        .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }

    /// How many conversations an agent has, and how many of their runs are still going.
    pub async fn conversation_counts(&self, tenant: &TenantId, agent: AgentId) -> Result<(u32, u32)> {
        let (conn, tenant, agent) = (self.conn.clone(), tenant.clone(), agent.to_string());
        tokio::task::spawn_blocking(move || {
            conn.lock()
                .query_row(
                    "SELECT COUNT(DISTINCT conversation),
                            COALESCE(SUM(state NOT IN ('completed', 'failed', 'cancelled')), 0)
                     FROM executions WHERE tenant = ?1 AND agent = ?2 AND parent IS NULL AND erased = 0 AND conversation IS NOT NULL",
                    params![tenant.as_str(), agent],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .map_err(storage)
        })
        .await
        .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }

    /// The runs an evaluation's cases made and that are still there, oldest first, and how many of them are still going.
    pub async fn eval_roots(&self, tenant: &TenantId, run: EvalRunId) -> Result<(Vec<ExecutionId>, u32)> {
        let (conn, tenant, run) = (self.conn.clone(), tenant.clone(), run.to_string());
        tokio::task::spawn_blocking(move || {
            let db = conn.lock();
            let made = "FROM executions WHERE tenant = ?1 AND parent IS NULL AND erased = 0
                        AND json_extract(doc, ?2) = ?3";
            let label = format!("$.request.metadata.\"{EVAL_LABEL}\"");
            let values = params![tenant.as_str(), label, run];
            let ids = ids_where(&db, &format!("SELECT id {made} ORDER BY created_at, id"), values)?;
            let going = db
                .query_row(
                    &format!("SELECT COUNT(*) {made} AND state NOT IN ('completed', 'failed', 'cancelled', 'paused')"),
                    params![tenant.as_str(), label, run],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            Ok((ids, going))
        })
        .await
        .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }

    /// Every run a person asked for that has finished and is still there, oldest first: what "delete all finished" deletes.
    pub async fn finished_roots(&self, tenant: &TenantId) -> Result<Vec<ExecutionId>> {
        let (conn, tenant) = (self.conn.clone(), tenant.clone());
        tokio::task::spawn_blocking(move || {
            ids_where(
                &conn.lock(),
                "SELECT id FROM executions WHERE tenant = ?1 AND parent IS NULL AND erased = 0
                 AND state IN ('completed', 'failed', 'cancelled') ORDER BY created_at, id",
                params![tenant.as_str()],
            )
        })
        .await
        .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }

    async fn work(
        &self,
        tenant: &TenantId,
        cutoff: Timestamp,
        mode: RetentionMode,
        dry_run: bool,
    ) -> Result<RetentionReport> {
        let (conn, tenant) = (self.conn.clone(), tenant.clone());
        tokio::task::spawn_blocking(move || run(&mut conn.lock(), &tenant, cutoff, mode, dry_run))
            .await
            .map_err(|e| Error::Internal(format!("a storage task failed: {e}")))?
    }
}

/// The runs that may go: finished, before the cutoff, and alone in no tree that has something still moving or newer.
fn eligible(db: &Db, tenant: &TenantId, cutoff: Timestamp) -> Result<Vec<String>> {
    // (id, tree, finished before the cutoff and terminal)
    let mut stmt = db
        .prepare(
            "SELECT id, COALESCE(root, id), state, COALESCE(json_extract(doc, '$.finished_at'), created_at) FROM executions
             WHERE tenant = ?1 AND compacted = 0 ORDER BY created_at, id",
        )
        .map_err(storage)?;
    let rows = stmt
        .query_map(params![tenant.as_str()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, String>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(storage)?;
    let mut trees: HashMap<String, (Vec<String>, bool)> = HashMap::new();
    for row in rows {
        let (id, tree, state, finished) = row.map_err(storage)?;
        let old_and_done = matches!(state.as_str(), "completed" | "failed" | "cancelled") && finished < cutoff.millis();
        let entry = trees.entry(tree).or_insert_with(|| (Vec::new(), true));
        entry.0.push(id);
        entry.1 &= old_and_done;
    }
    let mut ids: Vec<String> = trees.into_values().filter(|(_, ok)| *ok).flat_map(|(ids, _)| ids).collect();
    ids.sort();
    Ok(ids)
}

/// Every id of an execution that a record of another kind mentions.
fn referenced(db: &Db) -> Result<HashSet<String>> {
    let mut found = HashSet::new();
    for sql in [
        "SELECT doc FROM tasks",
        "SELECT doc FROM project_events",
        "SELECT doc FROM workflow_runs",
        "SELECT doc FROM org_reports",
        "SELECT doc FROM org_events",
    ] {
        let mut stmt = db.prepare(sql).map_err(storage)?;
        let rows = stmt.query_map([], |r| r.get::<_, String>(0)).map_err(storage)?;
        for doc in rows {
            let doc = doc.map_err(storage)?;
            found.extend(uuids_in(&doc));
        }
    }
    Ok(found)
}

/// The text of every `8-4-4-4-12` hexadecimal id in `text`.
fn uuids_in(text: &str) -> Vec<String> {
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut at = 0;
    while at + 36 <= bytes.len() {
        let window = &bytes[at..at + 36];
        let fits = window.iter().enumerate().all(|(i, b)| match i {
            8 | 13 | 18 | 23 => *b == b'-',
            _ => b.is_ascii_hexdigit(),
        });
        if fits {
            found.push(text[at..at + 36].to_ascii_lowercase());
            at += 36;
        } else {
            at += 1;
        }
    }
    found
}

fn count(db: &Db, sql: &str, ids: &[String]) -> Result<(u64, u64)> {
    // Counts and bytes for the rows of these executions.
    let marks = vec!["?"; ids.len()].join(",");
    let sql = sql.replace("{ids}", &marks);
    let (n, bytes): (i64, i64) =
        db.query_row(&sql, rusqlite::params_from_iter(ids.iter()), |r| Ok((r.get(0)?, r.get(1)?))).map_err(storage)?;
    Ok((n as u64, bytes as u64))
}

fn add_counts(db: &Db, ids: &[String], report: &mut RetentionReport) -> Result<()> {
    let (n, b) =
        count(db, "SELECT COUNT(*), COALESCE(SUM(length(payload)), 0) FROM events WHERE execution_id IN ({ids})", ids)?;
    report.events += n;
    report.bytes += b;
    let (n, b) = count(
        db,
        "SELECT COUNT(*), COALESCE(SUM(length(doc)), 0) FROM checkpoints WHERE execution_id IN ({ids})",
        ids,
    )?;
    report.checkpoints += n;
    report.bytes += b;
    let (n, b) =
        count(db, "SELECT COUNT(*), COALESCE(SUM(length(doc)), 0) FROM tool_calls WHERE execution_id IN ({ids})", ids)?;
    report.tool_calls += n;
    report.bytes += b;
    let (n, b) =
        count(db, "SELECT COUNT(*), COALESCE(SUM(length(doc)), 0) FROM approvals WHERE execution_id IN ({ids})", ids)?;
    report.approvals += n;
    report.bytes += b;
    let (n, b) = count(
        db,
        "SELECT COUNT(*), COALESCE(SUM(length(doc)), 0) FROM context_snapshots WHERE execution_id IN ({ids})",
        ids,
    )?;
    report.snapshots += n;
    report.bytes += b;
    // The text of the files a person attached goes when a run is compacted; its name and size stay (ADR-0049).
    let (_, b) = count(
        db,
        "SELECT 0, COALESCE(SUM(length(json_extract(a.value, '$.text'))), 0) FROM executions e, json_each(e.doc, '$.request.attachments') a WHERE e.id IN ({ids})",
        ids,
    )?;
    report.bytes += b;
    Ok(())
}

fn run(
    db: &mut Db,
    tenant: &TenantId,
    cutoff: Timestamp,
    mode: RetentionMode,
    dry_run: bool,
) -> Result<RetentionReport> {
    let mut report = RetentionReport::default();
    let ids = eligible(db, tenant, cutoff)?;
    if ids.is_empty() {
        return Ok(report);
    }
    let refer = if mode == RetentionMode::Delete { referenced(db)? } else { HashSet::new() };
    for batch in ids.chunks(BATCH) {
        add_counts(db, batch, &mut report)?;
        for id in batch {
            report.runs += 1;
            if mode == RetentionMode::Delete && !refer.contains(&id.to_ascii_lowercase()) {
                report.deleted += 1;
            } else {
                report.compacted += 1;
                if mode == RetentionMode::Delete {
                    report.kept_because_referenced += 1;
                }
            }
        }
        if dry_run {
            continue;
        }
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
        for id in batch {
            for table in
                ["events", "checkpoints", "tool_calls", "approvals", "context_snapshots", "snapshot_items", "leases"]
            {
                tx.execute(&format!("DELETE FROM {table} WHERE execution_id = ?1"), params![id]).map_err(storage)?;
            }
            // The tree's shared notes are the root's: they go with it, compacted or deleted.
            tx.execute("DELETE FROM tree_notes WHERE root = ?1", params![id]).map_err(storage)?;
            if mode == RetentionMode::Delete && !refer.contains(&id.to_ascii_lowercase()) {
                // The record of what the run did (its past work) goes with it, and so does its text in other runs' frozen recall.
                if let Ok(execution) = id.parse::<ExecutionId>() {
                    crate::memory::scrub(&tx, &[operation_key(execution)])?;
                }
                tx.execute("DELETE FROM operations WHERE execution_id = ?1", params![id]).map_err(storage)?;
                crate::ledger::erase(&tx, &id)?;
                tx.execute("DELETE FROM plans WHERE proposed_by = ?1", params![id]).map_err(storage)?;
                tx.execute("DELETE FROM executions WHERE id = ?1", params![id]).map_err(storage)?;
            } else {
                // What was in an attached file is bulky and may be private; the run keeps that the file was given, and its name and size.
                tx.execute(
                    "UPDATE executions SET compacted = 1,
                        doc = CASE WHEN json_type(doc, '$.request.attachments') = 'array'
                            THEN json_set(json_set(doc, '$.compacted', json('true')), '$.request.attachments',
                                json((SELECT json_group_array(json_set(a.value, '$.text', ''))
                                      FROM json_each(executions.doc, '$.request.attachments') a)))
                            ELSE json_set(doc, '$.compacted', json('true')) END
                     WHERE id = ?1",
                    params![id],
                )
                .map_err(storage)?;
            }
        }
        tx.commit().map_err(storage)?;
    }
    if !dry_run {
        // The freed pages and the log forget what was removed (secure_delete overwrote it).
        let busy: i64 = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |r| r.get(0)).map_err(storage)?;
        if busy != 0 {
            tracing::warn!("another reader held the log: what was deleted leaves it at the next checkpoint");
        }
    }
    Ok(report)
}

/// The execution ids a query selects.
fn ids_where(db: &Db, sql: &str, values: impl rusqlite::Params) -> Result<Vec<ExecutionId>> {
    let mut stmt = db.prepare(sql).map_err(storage)?;
    let rows = stmt.query_map(values, |r| r.get::<_, String>(0)).map_err(storage)?;
    let mut out = Vec::new();
    for row in rows {
        if let Ok(id) = row.map_err(storage)?.parse() {
            out.push(id);
        }
    }
    Ok(out)
}

/// What a deletion removes besides the runs themselves.
#[derive(Clone, Copy, Debug, Default)]
pub struct EraseOptions {
    /// Forget what was remembered from these runs, wherever it applies.
    pub forget_learned: bool,
}

/// Whether a run may be deleted, and if so the ids of its tree.
fn tree_of(db: &Db, tenant: &TenantId, id: &str) -> Result<std::result::Result<Vec<String>, KeepReason>> {
    let found: Option<(Option<String>, i64)> = db
        .query_row(
            "SELECT parent, erased FROM executions WHERE id = ?1 AND tenant = ?2",
            params![id, tenant.as_str()],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()
        .map_err(storage)?;
    match found {
        None | Some((_, 1)) => return Ok(Err(KeepReason::Missing)),
        Some((Some(_), _)) => return Ok(Err(KeepReason::SubRun)),
        Some(_) => {}
    }
    let mut stmt = db
        .prepare_cached("SELECT id, state FROM executions WHERE tenant = ?1 AND (id = ?2 OR root = ?2)")
        .map_err(storage)?;
    let rows = stmt
        .query_map(params![tenant.as_str(), id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(storage)?;
    let mut tree = Vec::new();
    for row in rows {
        let (id, state) = row.map_err(storage)?;
        if !matches!(state.as_str(), "completed" | "failed" | "cancelled") {
            return Ok(Err(KeepReason::Active));
        }
        tree.push(id);
    }
    // Something that is still going may read the run once more: a workflow its step, a task its answer, a report its text.
    for id in &tree {
        let needle = format!("%{id}%");
        for (sql, why) in [
            (
                "SELECT 1 FROM workflow_runs WHERE tenant = ?1 AND state IN ('running', 'waiting') AND doc LIKE ?2 LIMIT 1",
                KeepReason::Workflow,
            ),
            (
                "SELECT 1 FROM tasks t, json_each(t.doc, '$.runs') r WHERE t.tenant = ?1 AND t.doc LIKE ?2
                 AND json_extract(r.value, '$.outcome') IN ('running', 'waiting') AND json_extract(r.value, '$.execution') LIKE ?2 LIMIT 1",
                KeepReason::Task,
            ),
            ("SELECT 1 FROM org_reports WHERE tenant = ?1 AND status = 'running' AND doc LIKE ?2 LIMIT 1", KeepReason::Report),
        ] {
            let needed: Option<i64> =
                db.query_row(sql, params![tenant.as_str(), needle], |r| r.get(0)).optional().map_err(storage)?;
            if needed.is_some() {
                return Ok(Err(why));
            }
        }
    }
    Ok(Ok(tree))
}

fn erase(db: &mut Db, tenant: &TenantId, ids: &[ExecutionId], options: EraseOptions) -> Result<EraseReport> {
    let mut report = EraseReport::default();
    let mut seen = HashSet::new();
    for id in ids.iter().filter(|id| seen.insert(**id)) {
        let tx = db.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
        match tree_of(&tx, tenant, &id.to_string())? {
            Err(why) => report.kept.push(KeptRun { id: *id, why }),
            Ok(tree) => {
                for run in &tree {
                    if options.forget_learned {
                        report.forgotten += crate::memory::forget_from(&tx, tenant, run)?;
                    }
                    erase_one(&tx, tenant, run)?;
                }
                report.records += tree.len() as u64;
                report.deleted.push(*id);
                tx.commit().map_err(storage)?;
            }
        }
    }
    if !report.deleted.is_empty() {
        settle(db)?;
    }
    Ok(report)
}

/// Delete the content of these runs, each with everything it started, inside the caller's transaction. A run that is gone
/// already is skipped; the first one that cannot go says why, and the caller rolls everything back.
pub(crate) fn erase_runs(
    tx: &Db,
    tenant: &TenantId,
    ids: &[ExecutionId],
) -> Result<std::result::Result<u64, KeepReason>> {
    let mut erased = 0;
    for id in ids {
        match tree_of(tx, tenant, &id.to_string())? {
            Err(KeepReason::Missing | KeepReason::SubRun) => {}
            Err(why) => return Ok(Err(why)),
            Ok(tree) => {
                for run in &tree {
                    erase_one(tx, tenant, run)?;
                }
                erased += tree.len() as u64;
            }
        }
    }
    Ok(Ok(erased))
}

/// After a deletion was committed: merge the text indexes, so no deleted word stays in an old segment, then let the log forget
/// what `secure_delete` overwrote.
pub(crate) fn settle(db: &Db) -> Result<()> {
    db.execute("INSERT INTO operations_fts (operations_fts) VALUES ('optimize')", []).map_err(storage)?;
    db.execute("INSERT INTO memory_fts (memory_fts) VALUES ('optimize')", []).map_err(storage)?;
    let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
    Ok(())
}

/// Remove one finished run's content, inside the transaction of its tree.
fn erase_one(tx: &Db, tenant: &TenantId, id: &str) -> Result<()> {
    let doc: String =
        tx.query_row("SELECT doc FROM executions WHERE id = ?1", params![id], |r| r.get(0)).map_err(storage)?;
    let mut execution: Execution =
        serde_json::from_str(&doc).map_err(|e| Error::Storage(format!("a stored record could not be read: {e}")))?;
    let conversation = execution.conversation.as_ref().map(|c| c.to_string());
    // Its text in the frozen recall of other runs: its past work, and the exchange later runs of its conversation read.
    crate::memory::scrub(tx, &[operation_key(execution.id), exchange_key(execution.id)])?;
    for table in [
        "events",
        "checkpoints",
        "tool_calls",
        "approvals",
        "context_snapshots",
        "snapshot_items",
        "leases",
        "operations",
    ] {
        tx.execute(&format!("DELETE FROM {table} WHERE execution_id = ?1"), params![id]).map_err(storage)?;
    }
    tx.execute("DELETE FROM tree_notes WHERE root = ?1", params![id]).map_err(storage)?;
    tx.execute("DELETE FROM plans WHERE proposed_by = ?1", params![id]).map_err(storage)?;
    tx.execute("UPDATE memory_changes SET execution_id = NULL WHERE execution_id = ?1", params![id])
        .map_err(storage)?;
    tx.execute("UPDATE learning_runs SET error = NULL WHERE execution_id = ?1", params![id]).map_err(storage)?;
    crate::memory::withdraw_learned(tx, tenant, id)?;
    crate::ledger::unlink(tx, id)?;
    execution.erase();
    execution.version += 1;
    let doc = serde_json::to_string(&execution).map_err(storage)?;
    tx.execute(
        "UPDATE executions SET erased = 1, compacted = 1, conversation = NULL, version = ?1, doc = ?2 WHERE id = ?3",
        params![execution.version as i64, doc, id],
    )
    .map_err(storage)?;
    // A conversation with no run left takes its name and what was remembered only for it.
    if let Some(conversation) = conversation {
        let left: i64 = tx
            .query_row(
                "SELECT COUNT(*) FROM executions WHERE tenant = ?1 AND conversation = ?2",
                params![tenant.as_str(), conversation],
                |r| r.get(0),
            )
            .map_err(storage)?;
        if left == 0 {
            crate::memory::forget_conversation(tx, tenant, &conversation)?;
        }
    }
    // The vector of a text nobody else has goes with it.
    tx.execute(
        "DELETE FROM vectors WHERE text_hash NOT IN (SELECT content_hash FROM memory_items UNION SELECT text_hash FROM knowledge_chunks UNION SELECT text_hash FROM operations)",
        [],
    )
    .map_err(storage)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_found_in_a_record_whatever_surrounds_them() {
        let id = "0192f3a4-7b1c-7d2e-8f3a-4b5c6d7e8f90";
        let doc =
            format!(r#"{{"run":"{id}","also":["{}", "not-an-id", "0192f3a4-7b1c-7d2e-8f3a"]}}"#, id.to_uppercase());
        assert_eq!(uuids_in(&doc), vec![id.to_string(), id.to_string()]);
        assert!(uuids_in("").is_empty());
        assert!(uuids_in("0192f3a4-7b1c-7d2e-8f3a-4b5c6d7e8f9").is_empty(), "one character short");
    }
}
