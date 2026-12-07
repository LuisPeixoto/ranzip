//! The SQLite implementation of [`PlanStore`] (ADR-0090). It opens its own connection like the other stores and every query carries
//! the tenant. A plan is one record with its steps, so they are always written together, and its revision guards against two
//! writers. A plan holds text a model wrote, so it is refused if any of it looks like a secret: redacting it instead would change
//! what the person approved.

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use parking_lot::Mutex;
use ranzip_core::plan::{MAX_PLANS, Plan, PlanFilter, PlanStore};
use ranzip_core::reason::Reason;
use ranzip_core::{ConversationId, Error, PlanId, Result, TenantId};
use rusqlite::{Connection as Db, OptionalExtension, TransactionBehavior, params};

use crate::errors::storage;

/// The plans listed when the caller names no limit.
const LISTED: usize = 50;
/// The most one listing returns.
const MOST_LISTED: usize = 500;
/// The states of a plan that still wants something, as stored.
const OPEN: &str = "('proposed', 'approved', 'applying', 'waiting')";

/// Stores the assistant's plans in the same SQLite file as everything else.
#[derive(Clone)]
pub struct SqlitePlanStore {
    conn: Arc<Mutex<Db>>,
}

fn invalid(what: impl Into<String>) -> Error {
    Error::InvalidInput(what.into())
}

fn build(raw: (i64, String)) -> Result<Plan> {
    let mut plan: Plan =
        serde_json::from_str(&raw.1).map_err(|e| Error::Storage(format!("a stored record could not be read: {e}")))?;
    plan.revision = u64::try_from(raw.0).unwrap_or(0);
    Ok(plan)
}

/// The record as text, refused if redacting it would change it.
fn encode(plan: &Plan) -> Result<String> {
    let value = serde_json::to_value(plan).map_err(storage)?;
    if ranzip_core::redact(value.clone()) != value {
        return Err(invalid(
            "The plan holds something that looks like a secret. Secrets are never kept in a plan: connect the service in Integrations instead.",
        ));
    }
    serde_json::to_string(&value).map_err(storage)
}

impl SqlitePlanStore {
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
impl PlanStore for SqlitePlanStore {
    async fn insert_plan(&self, plan: &Plan) -> Result<()> {
        let doc = encode(plan)?;
        let (id, tenant) = (plan.id.to_string(), plan.tenant.as_str().to_string());
        let (conversation, by) = (plan.conversation.to_string(), plan.proposed_by.to_string());
        let (status, created) = (plan.status.as_str(), plan.created_at.millis());
        self.run(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
            let held: i64 = tx
                .query_row("SELECT COUNT(*) FROM plans WHERE tenant = ?1", [&tenant], |r| r.get(0))
                .map_err(storage)?;
            if usize::try_from(held).unwrap_or(0) >= MAX_PLANS {
                let dropped = tx
                    .execute(
                        &format!(
                            "DELETE FROM plans WHERE id = (SELECT id FROM plans WHERE tenant = ?1 AND status NOT IN {OPEN}
                             ORDER BY created_at, id LIMIT 1)"
                        ),
                        [&tenant],
                    )
                    .map_err(storage)?;
                if dropped == 0 {
                    return Err(invalid(format!(
                        "There are {MAX_PLANS} open plans. Answer or stop some before proposing another."
                    )));
                }
            }
            tx.execute(
                "INSERT INTO plans (id, tenant, conversation, proposed_by, status, created_at, revision, doc)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, 0, ?7)",
                params![id, tenant, conversation, by, status, created, doc],
            )
            .map_err(storage)?;
            tx.commit().map_err(storage)
        })
        .await
    }

    async fn plan(&self, tenant: &TenantId, id: PlanId) -> Result<Option<Plan>> {
        let (tenant, id) = (tenant.as_str().to_string(), id.to_string());
        self.run(move |db| {
            db.query_row("SELECT revision, doc FROM plans WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| {
                Ok((r.get(0)?, r.get(1)?))
            })
            .optional()
            .map_err(storage)?
            .map(build)
            .transpose()
        })
        .await
    }

    async fn plans(&self, tenant: &TenantId, filter: &PlanFilter) -> Result<Vec<Plan>> {
        let tenant = tenant.as_str().to_string();
        let conversation = filter.conversation.as_ref().map(ToString::to_string);
        let open = filter.open;
        let limit = if filter.limit == 0 { LISTED } else { filter.limit.min(MOST_LISTED) };
        self.run(move |db| {
            let only = if open { format!("AND status IN {OPEN}") } else { String::new() };
            let mut statement = db
                .prepare(&format!(
                    "SELECT revision, doc FROM plans WHERE tenant = ?1 AND (?2 IS NULL OR conversation = ?2) {only}
                     ORDER BY created_at DESC, id DESC LIMIT ?3"
                ))
                .map_err(storage)?;
            let rows = statement
                .query_map(params![tenant, conversation, limit as i64], |r| Ok((r.get(0)?, r.get(1)?)))
                .map_err(storage)?;
            rows.map(|row| build(row.map_err(storage)?)).collect()
        })
        .await
    }

    async fn unfinished(&self, tenant: &TenantId) -> Result<Vec<Plan>> {
        let tenant = tenant.as_str().to_string();
        self.run(move |db| {
            let mut statement = db
                .prepare(
                    "SELECT revision, doc FROM plans WHERE tenant = ?1 AND (status IN ('approved', 'applying', 'waiting')
                         OR EXISTS (SELECT 1 FROM json_each(plans.doc, '$.steps')
                                    WHERE json_extract(value, '$.status') = 'applying'))
                     ORDER BY created_at DESC, id DESC",
                )
                .map_err(storage)?;
            let rows = statement.query_map(params![tenant], |r| Ok((r.get(0)?, r.get(1)?))).map_err(storage)?;
            rows.map(|row| build(row.map_err(storage)?)).collect()
        })
        .await
    }

    async fn save_plan(&self, plan: &mut Plan) -> Result<()> {
        let read = plan.revision;
        let mut next = plan.clone();
        next.revision = read + 1;
        let doc = encode(&next)?;
        let (id, tenant) = (plan.id.to_string(), plan.tenant.as_str().to_string());
        let status = plan.status.as_str();
        self.run(move |db| {
            let tx = db.transaction_with_behavior(TransactionBehavior::Immediate).map_err(storage)?;
            let written = tx
                .execute(
                    "UPDATE plans SET status = ?1, revision = revision + 1, doc = ?2
                     WHERE tenant = ?3 AND id = ?4 AND revision = ?5",
                    params![status, doc, tenant, id, i64::try_from(read).map_err(storage)?],
                )
                .map_err(storage)?;
            if written == 0 {
                let there: Option<i64> = tx
                    .query_row("SELECT 1 FROM plans WHERE tenant = ?1 AND id = ?2", params![tenant, id], |r| r.get(0))
                    .optional()
                    .map_err(storage)?;
                return Err(match there {
                    Some(_) => Error::Refused(Box::new(Reason::new("plan.changed", []))),
                    None => Error::Missing(format!("There is no plan {id}.")),
                });
            }
            tx.commit().map_err(storage)
        })
        .await?;
        plan.revision = read + 1;
        Ok(())
    }

    async fn delete_plans(&self, tenant: &TenantId, conversation: &ConversationId) -> Result<u32> {
        let (tenant, conversation) = (tenant.as_str().to_string(), conversation.to_string());
        self.run(move |db| {
            let gone = db
                .execute("DELETE FROM plans WHERE tenant = ?1 AND conversation = ?2", params![tenant, conversation])
                .map_err(storage)?;
            let _ = db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(()));
            Ok(u32::try_from(gone).unwrap_or(u32::MAX))
        })
        .await
    }
}
