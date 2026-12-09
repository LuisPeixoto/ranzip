//! The usage ledger (ADR-0099). Two tables of numbers and ids: `model_usage`, one row for each model response, and `assignments`, one
//! row for each delegated task. Both are written inside the transaction that records the event or the change they come from, so a run
//! and its ledger never disagree, and `INSERT OR IGNORE` on the event's own key means a repeated write cannot count a call twice. No
//! text is kept: erasing a run removes its rows and leaves nothing of what it said.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;
use ranzip_core::delegation::meta;
use ranzip_core::{
    ActivityKind, Assignment, ClassStat, Degree, EVAL_LABEL, Error, EventKind, Execution, ExecutionEvent, ExecutionId,
    LedgerStore, ModelClass, ModelStat, Result, Spend, TaskRecord, TenantId, Timestamp, Usage, UsageBy, UsageQuery,
    UsageRow,
};
use rusqlite::{Connection as Db, Transaction, params, params_from_iter};

use crate::errors::storage;

/// The most lines of a report.
const MOST_ROWS: usize = ranzip_core::MOST_USAGE_ROWS;
/// The most assignments one tree returns.
const MOST_ASSIGNMENTS: usize = 500;
/// The most tasks one report reads.
const MOST_TASKS: usize = 5_000;

/// The most characters of an id kept in the ledger.
const MAX_ID: usize = 128;

/// A value that is an id (letters, digits, dashes, dots, colons and underscores, not too long), or nothing. Run metadata can be set by
/// whoever starts a run, so what the ledger keeps from it is checked here and never trusted.
fn ident(value: &str) -> Option<String> {
    (!value.is_empty()
        && value.chars().count() <= MAX_ID
        && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':')))
    .then(|| value.to_string())
}

/// A model's name as the router writes it, or nothing.
fn selector(value: &str) -> Option<String> {
    (!value.is_empty()
        && value.chars().count() <= 2 * MAX_ID
        && value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | ':' | '/' | '@' | '+')))
    .then(|| value.to_string())
}

/// An id out of the run's metadata.
fn id_of(execution: &Execution, key: &str) -> Option<String> {
    execution.request.metadata.get(key).and_then(|v| ident(v))
}

/// A word out of the run's metadata that must be one of an enumeration, written the way the enumeration writes it, so that `Low` and
/// `low` are one group.
fn word_of<T: std::str::FromStr>(execution: &Execution, key: &str, name: impl Fn(T) -> &'static str) -> Option<String> {
    execution.request.metadata.get(key).and_then(|v| v.parse::<T>().ok()).map(|v| name(v).to_string())
}

/// A count that fits what the database keeps.
fn int(value: u64) -> i64 {
    i64::try_from(value).unwrap_or(i64::MAX)
}

/// Write what `execution` and the `events` just recorded for it add to the ledger. Called inside the same transaction.
pub(crate) fn project(tx: &Transaction<'_>, execution: &Execution, events: &[ExecutionEvent]) -> Result<()> {
    let id = execution.id.to_string();
    let root = execution.root.unwrap_or(execution.id).to_string();
    let agent = execution.agent.as_ref().map(|a| a.slug.to_string());
    let team = execution.agent.as_ref().and_then(|a| a.team.clone());
    let eval = execution.request.metadata.contains_key(EVAL_LABEL);
    let work = id_of(execution, meta::WORK);
    let project_id = id_of(execution, meta::PROJECT);
    let activity = id_of(execution, meta::ACTIVITY);
    let class = word_of(execution, meta::CLASS, ModelClass::as_str);

    let mut responded = events.iter().filter(|e| e.kind == EventKind::ModelResponded).peekable();
    if responded.peek().is_some() {
        let root_agent: Option<String> = if root == id {
            agent.clone()
        } else {
            match tx.query_row(
                "SELECT json_extract(doc, '$.agent.slug') FROM executions WHERE id = ?1",
                params![root],
                |r| r.get::<_, Option<String>>(0),
            ) {
                Ok(slug) => slug,
                // A tree whose top is gone has no agent to charge.
                Err(rusqlite::Error::QueryReturnedNoRows) => None,
                Err(error) => return Err(storage(error)),
            }
        };
        let mut insert = tx
            .prepare_cached(
                "INSERT OR IGNORE INTO model_usage
                 (execution_id, seq, tenant, root, root_agent, agent, team, work, project, activity, model, provider, class,
                  input_tokens, output_tokens, cost_micros, at, eval, backfilled)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, 0)",
            )
            .map_err(storage)?;
        for event in responded {
            let usage: Usage =
                event.payload.get("usage").and_then(|u| serde_json::from_value(u.clone()).ok()).unwrap_or_default();
            let said =
                |key: &str| event.payload.get(key).and_then(|v| v.as_str()).and_then(selector).unwrap_or_default();
            insert
                .execute(params![
                    id,
                    event.seq as i64,
                    execution.tenant.as_str(),
                    root,
                    root_agent,
                    agent,
                    team,
                    work,
                    project_id,
                    activity,
                    said("model"),
                    said("provider"),
                    class,
                    int(usage.input_tokens),
                    int(usage.output_tokens),
                    int(usage.cost_micros),
                    event.at.millis(),
                    eval,
                ])
                .map_err(storage)?;
        }
    }

    if let Some(parent) = execution.parent {
        let ended = execution.state.is_terminal().then(|| execution.updated_at.millis());
        let model = selector(&execution.request.model);
        let tries: i64 =
            execution.request.metadata.get(meta::TRIES).and_then(|t| t.trim().parse().ok()).unwrap_or(0).clamp(0, 1000);
        let word = |value: Option<serde_json::Value>| value.and_then(|v| v.as_str().map(str::to_string));
        let failure = word(execution.failure.as_ref().and_then(|f| serde_json::to_value(f.kind).ok()));
        let limit = word(execution.failure.as_ref().and_then(|f| f.limit).and_then(|l| serde_json::to_value(l).ok()));
        tx.execute(
            "INSERT INTO assignments
             (child, tenant, root, parent, agent, team, work, project, activity, kind, complexity, risk, class, model, attempt,
              outcome, failure_kind, limit_kind, escalated_from, cost_micros, started_at, ended_at, eval, backfilled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, ?23, 0)
             ON CONFLICT(child) DO UPDATE SET
                outcome = excluded.outcome, failure_kind = excluded.failure_kind, limit_kind = excluded.limit_kind,
                cost_micros = excluded.cost_micros, ended_at = excluded.ended_at, backfilled = 0",
            params![
                id,
                execution.tenant.as_str(),
                root,
                parent.to_string(),
                agent,
                team,
                work,
                project_id,
                activity,
                word_of(execution, meta::KIND, ActivityKind::as_str),
                word_of(execution, meta::COMPLEXITY, Degree::as_str),
                word_of(execution, meta::RISK, Degree::as_str),
                class,
                model,
                tries + 1,
                execution.state.as_str(),
                failure,
                limit,
                id_of(execution, meta::ESCALATED_FROM),
                int(execution.usage.cost_micros),
                execution.created_at.millis(),
                ended,
                eval,
            ],
        )
        .map_err(storage)?;
    }
    Ok(())
}

/// What a person's erase of a run takes from the ledger: everything that says what the run was part of or what it was for. The
/// numbers stay, as the numbers of the run do (ADR-0086), so spend and budgets do not move.
pub(crate) fn unlink(tx: &Db, id: &str) -> Result<()> {
    tx.execute(
        "UPDATE model_usage SET work = NULL, project = NULL, activity = NULL WHERE execution_id = ?1",
        params![id],
    )
    .map_err(storage)?;
    tx.execute(
        "UPDATE assignments SET work = NULL, project = NULL, activity = NULL, kind = NULL, complexity = NULL, risk = NULL,
                escalated_from = NULL WHERE child = ?1",
        params![id],
    )
    .map_err(storage)?;
    Ok(())
}

/// Remove the rows of a run that is being deleted together with its numbers (retention in Delete mode).
pub(crate) fn erase(tx: &Db, id: &str) -> Result<()> {
    tx.execute("DELETE FROM model_usage WHERE execution_id = ?1", params![id]).map_err(storage)?;
    tx.execute("DELETE FROM assignments WHERE child = ?1", params![id]).map_err(storage)?;
    Ok(())
}

/// Reads of the ledger, with its own connection like the other stores.
#[derive(Clone)]
pub struct SqliteLedger {
    conn: Arc<Mutex<Db>>,
}

impl SqliteLedger {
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

fn column(by: UsageBy) -> &'static str {
    match by {
        UsageBy::Agent => "agent",
        UsageBy::Team => "team",
        UsageBy::Project => "project",
        UsageBy::Work => "work",
        UsageBy::Activity => "activity",
        UsageBy::Model => "model",
        UsageBy::Provider => "provider",
    }
}

/// A task that ended in a way that says something about the model: it finished, or it failed for a reason a stronger model could
/// change. An outage, a refusal or a cancel says nothing about the class.
const COUNTS: &str = "attempt = 1 AND escalated_from IS NULL AND eval = 0 AND (outcome = 'completed' OR (outcome = 'failed' AND (failure_kind IN ('validation', 'tool') OR (failure_kind = 'limit_exceeded' AND limit_kind IN ('iterations', 'tool_calls')))))";

#[async_trait]
impl LedgerStore for SqliteLedger {
    async fn usage(&self, tenant: &TenantId, query: &UsageQuery) -> Result<Vec<UsageRow>> {
        let (tenant, query) = (tenant.as_str().to_string(), query.clone());
        self.run(move |db| {
            let key = column(query.by);
            let mut sql = format!(
                "SELECT COALESCE({key}, ''), COUNT(*), SUM(input_tokens), SUM(output_tokens), SUM(cost_micros), MAX(backfilled)
                 FROM model_usage WHERE tenant = ?1 AND at >= ?2 AND at < ?3"
            );
            let mut args: Vec<rusqlite::types::Value> =
                vec![tenant.into(), query.since.millis().into(), query.until.map_or(i64::MAX, |t| t.millis()).into()];
            if !query.include_eval {
                sql.push_str(" AND eval = 0");
            }
            for (name, value) in [("work", &query.work), ("project", &query.project), ("agent", &query.agent)] {
                if let Some(value) = value {
                    args.push(value.clone().into());
                    sql.push_str(&format!(" AND {name} = ?{}", args.len()));
                }
            }
            sql.push_str(&format!(
                " GROUP BY COALESCE({key}, '') ORDER BY SUM(cost_micros) DESC, COALESCE({key}, '') LIMIT {MOST_ROWS}"
            ));
            let mut statement = db.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params_from_iter(args), |r| {
                    Ok(UsageRow {
                        key: r.get(0)?,
                        calls: r.get::<_, i64>(1)?.max(0) as u64,
                        input_tokens: r.get::<_, i64>(2)?.max(0) as u64,
                        output_tokens: r.get::<_, i64>(3)?.max(0) as u64,
                        cost_micros: r.get::<_, i64>(4)?.max(0) as u64,
                        approximate: r.get::<_, i64>(5)? != 0,
                    })
                })
                .map_err(storage)?;
            rows.map(|r| r.map_err(storage)).collect()
        })
        .await
    }

    async fn spent(&self, tenant: &TenantId, scope: &Spend, since: Timestamp) -> Result<u64> {
        let (tenant, scope) = (tenant.as_str().to_string(), scope.clone());
        self.run(move |db| {
            let (filter, value): (&str, Option<String>) = match scope {
                Spend::Advanced => ("class = 'advanced'", None),
                Spend::Agent(slug) => ("root_agent = ?3", Some(slug)),
                Spend::Work(id) => ("work = ?3", Some(id)),
            };
            let sql = format!(
                "SELECT COALESCE(SUM(cost_micros), 0) FROM model_usage WHERE tenant = ?1 AND at >= ?2 AND eval = 0 AND {filter}"
            );
            let total: i64 = match value {
                Some(value) => db.query_row(&sql, params![tenant, since.millis(), value], |r| r.get(0)),
                None => db.query_row(&sql, params![tenant, since.millis()], |r| r.get(0)),
            }
            .map_err(storage)?;
            Ok(total.max(0) as u64)
        })
        .await
    }

    async fn class_stats(&self, tenant: &TenantId, since: Timestamp) -> Result<Vec<ClassStat>> {
        let tenant = tenant.as_str().to_string();
        self.run(move |db| {
            let sql = format!(
                "SELECT class, kind, complexity, COUNT(*), SUM(CASE WHEN outcome = 'completed' THEN 1 ELSE 0 END)
                 FROM assignments WHERE tenant = ?1 AND started_at >= ?2 AND class IS NOT NULL AND kind IS NOT NULL
                   AND complexity IS NOT NULL AND {COUNTS} GROUP BY class, kind, complexity"
            );
            let mut statement = db.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params![tenant, since.millis()], |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, String>(1)?,
                        r.get::<_, String>(2)?,
                        r.get::<_, i64>(3)?,
                        r.get::<_, i64>(4)?,
                    ))
                })
                .map_err(storage)?;
            let mut stats = Vec::new();
            for row in rows {
                let (class, kind, complexity, samples, ok) = row.map_err(storage)?;
                // A word that is not one of ours (a record from some other build) is skipped, never guessed.
                if let (Ok(class), Ok(kind), Ok(complexity)) =
                    (class.parse::<ModelClass>(), kind.parse::<ActivityKind>(), complexity.parse::<Degree>())
                {
                    stats.push(ClassStat { class, kind, complexity, samples: samples as u32, first_try_ok: ok as u32 });
                }
            }
            Ok(stats)
        })
        .await
    }

    async fn model_stats(&self, tenant: &TenantId, since: Timestamp) -> Result<Vec<ModelStat>> {
        let tenant = tenant.as_str().to_string();
        self.run(move |db| {
            let sql = format!(
                "SELECT model, kind, COUNT(*), SUM(CASE WHEN outcome = 'completed' THEN 1 ELSE 0 END)
                 FROM assignments WHERE tenant = ?1 AND started_at >= ?2 AND model IS NOT NULL AND kind IS NOT NULL AND {COUNTS}
                 GROUP BY model, kind"
            );
            let mut statement = db.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params![tenant, since.millis()], |r| {
                    Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, i64>(2)?, r.get::<_, i64>(3)?))
                })
                .map_err(storage)?;
            let mut stats = Vec::new();
            for row in rows {
                let (selector, kind, samples, ok) = row.map_err(storage)?;
                if let Ok(kind) = kind.parse::<ActivityKind>() {
                    stats.push(ModelStat { selector, kind, samples: samples as u32, first_try_ok: ok as u32 });
                }
            }
            Ok(stats)
        })
        .await
    }

    async fn assignments(&self, tenant: &TenantId, root: ExecutionId) -> Result<Vec<Assignment>> {
        let (tenant, root) = (tenant.as_str().to_string(), root.to_string());
        self.run(move |db| {
            let mut statement = db
                .prepare(&format!(
                    "SELECT child, parent, COALESCE(agent, ''), kind, complexity, risk, class, model, attempt, outcome,
                            failure_kind, escalated_from, cost_micros, started_at, ended_at
                     FROM assignments WHERE tenant = ?1 AND root = ?2 ORDER BY started_at, child LIMIT {MOST_ASSIGNMENTS}"
                ))
                .map_err(storage)?;
            let rows = statement
                .query_map(params![tenant, root], |r| {
                    Ok(Assignment {
                        child: r.get(0)?,
                        parent: r.get(1)?,
                        agent: r.get(2)?,
                        kind: r.get(3)?,
                        complexity: r.get(4)?,
                        risk: r.get(5)?,
                        class: r.get(6)?,
                        model: r.get(7)?,
                        attempt: r.get::<_, i64>(8)?.max(1) as u32,
                        outcome: r.get(9)?,
                        failure_kind: r.get(10)?,
                        escalated_from: r.get(11)?,
                        cost_micros: r.get::<_, i64>(12)?.max(0) as u64,
                        started_at: Timestamp(r.get(13)?),
                        ended_at: r.get::<_, Option<i64>>(14)?.map(Timestamp),
                    })
                })
                .map_err(storage)?;
            rows.map(|r| r.map_err(storage)).collect()
        })
        .await
    }

    async fn tasks(&self, tenant: &TenantId, since: Timestamp, limit: usize) -> Result<Vec<TaskRecord>> {
        let tenant = tenant.as_str().to_string();
        let limit = limit.clamp(1, MOST_TASKS);
        self.run(move |db| {
            // The first try of each task is the row the model was chosen for. A later try points at the one it took over from, so
            // the tries of a task are the rows reached from the first by following that pointer: at most `max_escalations` deep.
            let sql = format!(
                "WITH RECURSIVE firsts(child, model, class, kind, complexity, ok, cost, at) AS (
                     SELECT child, model, class, kind, complexity, outcome = 'completed', cost_micros, started_at
                     FROM assignments WHERE tenant = ?1 AND started_at >= ?2 AND {COUNTS}
                     ORDER BY started_at DESC LIMIT ?3
                 ), chain(top, child, cost, depth) AS (
                     SELECT child, child, 0, 0 FROM firsts
                     UNION ALL
                     SELECT c.top, a.child, a.cost_micros, c.depth + 1
                     FROM assignments a JOIN chain c ON a.escalated_from = c.child
                     WHERE a.tenant = ?1 AND c.depth < 16
                 )
                 SELECT f.model, f.class, f.kind, f.complexity, f.ok, f.cost, f.at,
                        (SELECT COUNT(*) FROM chain c WHERE c.top = f.child AND c.depth > 0),
                        (SELECT COALESCE(SUM(c.cost), 0) FROM chain c WHERE c.top = f.child AND c.depth > 0)
                 FROM firsts f ORDER BY f.at DESC"
            );
            let mut statement = db.prepare(&sql).map_err(storage)?;
            let rows = statement
                .query_map(params![tenant, since.millis(), limit as i64], |r| {
                    Ok((
                        r.get::<_, Option<String>>(0)?,
                        r.get::<_, Option<String>>(1)?,
                        r.get::<_, Option<String>>(2)?,
                        r.get::<_, Option<String>>(3)?,
                        r.get::<_, bool>(4)?,
                        r.get::<_, i64>(5)?,
                        r.get::<_, i64>(6)?,
                        r.get::<_, i64>(7)?,
                        r.get::<_, i64>(8)?,
                    ))
                })
                .map_err(storage)?;
            let mut tasks = Vec::new();
            for row in rows {
                let (model, class, kind, complexity, ok, cost, at, escalations, extra) = row.map_err(storage)?;
                tasks.push(TaskRecord {
                    model,
                    // A word that is not one of ours is left out, never guessed.
                    class: class.and_then(|c| c.parse().ok()),
                    kind: kind.and_then(|k| k.parse().ok()),
                    complexity: complexity.and_then(|c| c.parse().ok()),
                    first_try_ok: ok,
                    escalations: escalations.max(0) as u32,
                    cost_micros: cost.max(0) as u64,
                    extra_micros: extra.max(0) as u64,
                    started_at: Timestamp(at),
                });
            }
            Ok(tasks)
        })
        .await
    }
}
