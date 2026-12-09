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
    LedgerStore, ModelClass, ModelStat, Result, Spend, TenantId, Timestamp, Usage, UsageBy, UsageQuery, UsageRow,
};
use rusqlite::{Connection as Db, Transaction, params, params_from_iter};

use crate::errors::storage;

/// The most lines of a report.
const MOST_ROWS: usize = 500;
/// The most assignments one tree returns.
const MOST_ASSIGNMENTS: usize = 500;

fn text(execution: &Execution, key: &str) -> Option<String> {
    execution.request.metadata.get(key).filter(|v| !v.is_empty()).cloned()
}

/// Write what `execution` and the `events` just recorded for it add to the ledger. Called inside the same transaction.
pub(crate) fn project(tx: &Transaction<'_>, execution: &Execution, events: &[ExecutionEvent]) -> Result<()> {
    let id = execution.id.to_string();
    let root = execution.root.unwrap_or(execution.id).to_string();
    let agent = execution.agent.as_ref().map(|a| a.slug.to_string());
    let team = execution.agent.as_ref().and_then(|a| a.team.clone());
    let eval = execution.request.metadata.contains_key(EVAL_LABEL);
    let work = text(execution, meta::WORK);
    let project_id = text(execution, meta::PROJECT);
    let activity = text(execution, meta::ACTIVITY);
    let class = text(execution, meta::CLASS);

    let mut responded = events.iter().filter(|e| e.kind == EventKind::ModelResponded).peekable();
    if responded.peek().is_some() {
        let root_agent: Option<String> = if root == id {
            agent.clone()
        } else {
            tx.query_row("SELECT json_extract(doc, '$.agent.slug') FROM executions WHERE id = ?1", params![root], |r| {
                r.get(0)
            })
            .unwrap_or(None)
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
            let said = |key: &str| event.payload.get(key).and_then(|v| v.as_str()).unwrap_or_default().to_string();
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
                    usage.input_tokens as i64,
                    usage.output_tokens as i64,
                    usage.cost_micros as i64,
                    event.at.millis(),
                    eval,
                ])
                .map_err(storage)?;
        }
    }

    if let Some(parent) = execution.parent {
        let ended = execution.state.is_terminal().then(|| execution.updated_at.millis());
        let model = Some(execution.request.model.clone()).filter(|m| !m.is_empty());
        let tries: i64 = text(execution, meta::TRIES).and_then(|t| t.parse().ok()).unwrap_or(0);
        let failure = execution
            .failure
            .as_ref()
            .and_then(|f| serde_json::to_value(f.kind).ok())
            .and_then(|v| v.as_str().map(str::to_string));
        tx.execute(
            "INSERT INTO assignments
             (child, tenant, root, parent, agent, team, work, project, activity, kind, complexity, risk, class, model, attempt,
              outcome, failure_kind, escalated_from, cost_micros, started_at, ended_at, eval, backfilled)
             VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13, ?14, ?15, ?16, ?17, ?18, ?19, ?20, ?21, ?22, 0)
             ON CONFLICT(child) DO UPDATE SET
                outcome = excluded.outcome, failure_kind = excluded.failure_kind, cost_micros = excluded.cost_micros,
                ended_at = excluded.ended_at, backfilled = 0",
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
                text(execution, meta::KIND),
                text(execution, meta::COMPLEXITY),
                text(execution, meta::RISK),
                class,
                model,
                tries + 1,
                execution.state.as_str(),
                failure,
                text(execution, meta::ESCALATED_FROM),
                execution.usage.cost_micros as i64,
                execution.created_at.millis(),
                ended,
                eval,
            ],
        )
        .map_err(storage)?;
    }
    Ok(())
}

/// Remove what the ledger holds for a run that is being erased.
pub(crate) fn erase(tx: &Transaction<'_>, id: &str) -> Result<()> {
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
const COUNTS: &str = "attempt = 1 AND eval = 0 AND (outcome = 'completed' OR (outcome = 'failed' AND failure_kind IN ('validation', 'tool', 'limit_exceeded')))";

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
}
