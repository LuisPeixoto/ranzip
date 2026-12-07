//! Writing what an agent learned (ADR-0085). Every change stays inside the agent's own scope, whatever the pass asked for, and
//! the limits are counted here, in the same transaction that writes.

use ranzip_core::learning::{MAX_LEARNED, MAX_PER_DAY, MAX_PER_RUN, MAX_WAITING};
use ranzip_core::{
    AgentId, Error, ExecutionId, LearnChange, LearnedItem, LearningPass, LearningRun, MemoryChange, MemoryId,
    MemoryItem, MemoryOrigin, MemoryStatus, NewMemory, Result, Scope, TenantId, Timestamp, text_hash,
};
use rusqlite::{Connection, OptionalExtension, Row, Transaction, params};

use super::{ITEM_COLUMNS, encode, erased, invalid, item_from, load_item, remove_item};
use crate::errors::storage;

const DAY_MS: i64 = 86_400_000;
const MAX_ERROR: usize = 300;
const LEARNED: &str = "json_extract(origin, '$.by') = 'learned'";

fn count(tx: &Connection, sql: &str, args: &[&dyn rusqlite::ToSql]) -> Result<u64> {
    tx.query_row(sql, args, |r| r.get::<_, i64>(0)).map(|n| n.max(0) as u64).map_err(storage)
}

fn learned_active(tx: &Connection, tenant: &TenantId, key: &str) -> Result<u64> {
    let sql = format!(
        "SELECT COUNT(*) FROM memory_items WHERE tenant = ?1 AND scope = 'agent' AND scope_key = ?2 AND status = 'active' AND {LEARNED}"
    );
    count(tx, &sql, &[&tenant.as_str(), &key])
}

fn waiting_count(tx: &Connection, tenant: &TenantId, key: &str) -> Result<u64> {
    let sql = "SELECT COUNT(*) FROM memory_items WHERE tenant = ?1 AND scope = 'agent' AND scope_key = ?2 AND status = 'waiting'";
    count(tx, sql, &[&tenant.as_str(), &key])
}

/// The item of `id` when it is in the agent's own scope and in force.
fn own_active(tx: &Connection, tenant: &TenantId, scope: &Scope, id: MemoryId) -> Result<Option<MemoryItem>> {
    Ok(load_item(tx, tenant, id)?.filter(|i| &i.scope == scope && i.status == MemoryStatus::Active))
}

/// The item of the agent with this text in this state.
fn same_text(tx: &Connection, tenant: &TenantId, key: &str, hash: &str, status: &str) -> Result<Option<MemoryId>> {
    let found: Option<String> = tx
        .query_row(
            "SELECT id FROM memory_items WHERE tenant = ?1 AND scope = 'agent' AND scope_key = ?2 AND content_hash = ?3 AND status = ?4",
            params![tenant.as_str(), key, hash, status],
            |r| r.get(0),
        )
        .optional()
        .map_err(storage)?;
    Ok(found.and_then(|id| id.parse().ok()))
}

fn note(
    tx: &Connection,
    tenant: &TenantId,
    item: MemoryId,
    kind: &str,
    execution: Option<ExecutionId>,
    now: Timestamp,
) -> Result<()> {
    tx.execute(
        "INSERT INTO memory_changes (tenant, item, kind, execution_id, at) VALUES (?1, ?2, ?3, ?4, ?5)",
        params![tenant.as_str(), item.to_string(), kind, execution.map(|e| e.to_string()), now.millis()],
    )
    .map_err(storage)?;
    Ok(())
}

fn link(tx: &Connection, tenant: &TenantId, from: MemoryId, to: MemoryId, now: Timestamp) -> Result<()> {
    if from != to {
        tx.execute(
            "INSERT OR IGNORE INTO memory_links (tenant, from_id, to_id, created_at) VALUES (?1, ?2, ?3, ?4)",
            params![tenant.as_str(), from.to_string(), to.to_string(), now.millis()],
        )
        .map_err(storage)?;
    }
    Ok(())
}

fn confirm(tx: &Connection, tenant: &TenantId, id: MemoryId, now: Timestamp) -> Result<()> {
    tx.execute(
        "UPDATE memory_items SET confirmed_at = ?1 WHERE id = ?2 AND tenant = ?3",
        params![now.millis(), id.to_string(), tenant.as_str()],
    )
    .map_err(storage)?;
    Ok(())
}

fn supersede(tx: &Connection, tenant: &TenantId, old: MemoryId, by: MemoryId, now: Timestamp) -> Result<()> {
    tx.execute(
        "UPDATE memory_items SET status = 'superseded', superseded_by = ?1, updated_at = ?2 WHERE id = ?3 AND tenant = ?4 AND status = 'active'",
        params![by.to_string(), now.millis(), old.to_string(), tenant.as_str()],
    )
    .map_err(storage)?;
    Ok(())
}

struct Insert<'a> {
    tenant: &'a TenantId,
    scope: &'a Scope,
    item: &'a LearnedItem,
    pass: &'a LearningPass,
    replaces: Vec<MemoryId>,
    status: &'static str,
    now: Timestamp,
}

fn insert(tx: &Transaction<'_>, new: Insert<'_>) -> Result<Option<MemoryId>> {
    let content = new.item.content.trim().to_string();
    let subject = new.item.subject.as_deref().map(str::trim).map(str::to_string);
    let origin = MemoryOrigin::Learned {
        execution_id: new.pass.execution_id,
        model: new.pass.model.clone(),
        quote: new.item.quote.clone(),
        replaces: new.replaces,
        approved_by: None,
    };
    let checked = NewMemory {
        scope: new.scope.clone(),
        kind: new.item.kind,
        subject: subject.clone(),
        content: content.clone(),
        valid_until: None,
        origin: origin.clone(),
        replaces: Vec::new(),
    };
    if checked.validate().is_err() {
        return Ok(None);
    }
    let id = MemoryId::new();
    let (scope, key) = new.scope.parts();
    tx.execute(
        "INSERT INTO memory_items (id, tenant, scope, scope_key, kind, subject, content, content_hash, status, superseded_by, origin, created_at, updated_at, confirmed_at, valid_until, use_count)
         VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, NULL, ?10, ?11, ?11, ?11, NULL, 0)",
        params![
            id.to_string(),
            new.tenant.as_str(),
            scope,
            key,
            new.item.kind.as_str(),
            subject,
            content,
            text_hash(&content),
            // A new item is inserted out of force first, so that what it replaces can leave before it enters.
            new.status,
            encode(&origin)?,
            new.now.millis(),
        ],
    )
    .map_err(storage)?;
    Ok(Some(id))
}

fn run_from(row: &Row<'_>) -> rusqlite::Result<LearningRun> {
    let bad = |what: &str| rusqlite::Error::InvalidColumnType(0, what.to_string(), rusqlite::types::Type::Text);
    Ok(LearningRun {
        execution_id: row.get::<_, String>(0)?.parse().map_err(|_| bad("execution_id"))?,
        tenant: TenantId::new(row.get::<_, String>(1)?).map_err(|_| bad("tenant"))?,
        agent: row.get::<_, String>(2)?.parse().map_err(|_| bad("agent"))?,
        at: Timestamp(row.get(3)?),
        model: row.get(4)?,
        cost_micros: row.get::<_, i64>(5)?.max(0) as u64,
        added: row.get(6)?,
        reinforced: row.get(7)?,
        corrected: row.get(8)?,
        waiting: row.get(9)?,
        error: row.get(10)?,
    })
}

const RUN_COLUMNS: &str =
    "execution_id, tenant, agent, at, model, cost_micros, added, reinforced, corrected, waiting, error";

pub(super) fn run_of(conn: &Connection, tenant: &TenantId, execution: ExecutionId) -> Result<Option<LearningRun>> {
    conn.query_row(
        &format!("SELECT {RUN_COLUMNS} FROM learning_runs WHERE tenant = ?1 AND execution_id = ?2"),
        params![tenant.as_str(), execution.to_string()],
        run_from,
    )
    .optional()
    .map_err(storage)
}

pub(super) fn runs_since(
    conn: &Connection,
    tenant: &TenantId,
    agent: Option<AgentId>,
    since: Timestamp,
) -> Result<Vec<LearningRun>> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT {RUN_COLUMNS} FROM learning_runs WHERE tenant = ?1 AND at >= ?2 AND (?3 IS NULL OR agent = ?3) ORDER BY at DESC, execution_id DESC"
        ))
        .map_err(storage)?;
    let rows = statement
        .query_map(params![tenant.as_str(), since.millis(), agent.map(|a| a.to_string())], run_from)
        .map_err(storage)?;
    rows.map(|r| r.map_err(storage)).collect()
}

pub(super) fn record(
    tx: &Transaction<'_>,
    tenant: &TenantId,
    pass: &LearningPass,
    now: Timestamp,
) -> Result<Option<LearningRun>> {
    if run_of(tx, tenant, pass.execution_id)?.is_some() {
        return Ok(None);
    }
    // The run was deleted while the model was answering: the call was paid for, so its cost stays, and nothing else does.
    let gone = erased(tx, pass.execution_id)?;
    let scope = Scope::Agent(pass.agent);
    let (_, key) = scope.parts();
    let today = count(
        tx,
        "SELECT COALESCE(SUM(added + corrected + waiting), 0) FROM learning_runs WHERE tenant = ?1 AND agent = ?2 AND at > ?3",
        &[&tenant.as_str(), &key, &(now.millis() - DAY_MS)],
    )?;
    let mut room = MAX_PER_DAY.saturating_sub(today).min(MAX_PER_RUN as u64);
    let mut run = LearningRun {
        execution_id: pass.execution_id,
        tenant: tenant.clone(),
        agent: pass.agent,
        at: now,
        model: pass.model.clone(),
        cost_micros: pass.cost_micros,
        added: 0,
        reinforced: 0,
        corrected: 0,
        waiting: 0,
        error: pass.error.as_ref().filter(|_| !gone).map(|e| e.chars().take(MAX_ERROR).collect()),
    };
    let mut confirmed: Vec<MemoryId> = Vec::new();
    for change in pass.changes.iter().filter(|_| !gone) {
        match change {
            LearnChange::Reinforce { target } => {
                if !confirmed.contains(target) && own_active(tx, tenant, &scope, *target)?.is_some() {
                    confirm(tx, tenant, *target, now)?;
                    note(tx, tenant, *target, "reinforced", Some(pass.execution_id), now)?;
                    confirmed.push(*target);
                    run.reinforced += 1;
                }
            }
            LearnChange::Link { from, to } => {
                if own_active(tx, tenant, &scope, *from)?.is_some() && own_active(tx, tenant, &scope, *to)?.is_some() {
                    link(tx, tenant, *from, *to, now)?;
                }
            }
            LearnChange::Add { item, waiting } | LearnChange::Correct { item, waiting, .. } => {
                if room == 0 {
                    continue;
                }
                let hash = text_hash(item.content.trim());
                if let Some(id) = same_text(tx, tenant, &key, &hash, "active")? {
                    if !confirmed.contains(&id) {
                        confirm(tx, tenant, id, now)?;
                        note(tx, tenant, id, "reinforced", Some(pass.execution_id), now)?;
                        confirmed.push(id);
                        run.reinforced += 1;
                    }
                    continue;
                }
                if same_text(tx, tenant, &key, &hash, "waiting")?.is_some() {
                    continue;
                }
                let target = match change {
                    LearnChange::Correct { target, .. } => match own_active(tx, tenant, &scope, *target)? {
                        Some(old) => Some(old),
                        // What it meant to replace is not the agent's, or not in force: nothing is changed on a guess.
                        None => continue,
                    },
                    _ => None,
                };
                // What a person wrote or approved is never replaced without a person.
                let persons = target.as_ref().is_some_and(|old| !matches!(old.origin, MemoryOrigin::Learned { .. }));
                let full = target.is_none() && learned_active(tx, tenant, &key)? >= MAX_LEARNED;
                let wait = *waiting || persons || full;
                if wait && waiting_count(tx, tenant, &key)? >= MAX_WAITING {
                    continue;
                }
                let replaces: Vec<MemoryId> = target.iter().map(|old| old.id).collect();
                let new =
                    Insert { tenant, scope: &scope, item, pass, replaces: replaces.clone(), status: "waiting", now };
                let Some(id) = insert(tx, new)? else { continue };
                room -= 1;
                for other in &item.related {
                    if own_active(tx, tenant, &scope, *other)?.is_some() {
                        link(tx, tenant, id, *other, now)?;
                    }
                }
                if wait {
                    note(tx, tenant, id, "proposed", Some(pass.execution_id), now)?;
                    run.waiting += 1;
                    continue;
                }
                for old in &replaces {
                    supersede(tx, tenant, *old, id, now)?;
                }
                tx.execute("UPDATE memory_items SET status = 'active' WHERE id = ?1", params![id.to_string()])
                    .map_err(storage)?;
                if replaces.is_empty() {
                    note(tx, tenant, id, "added", Some(pass.execution_id), now)?;
                    run.added += 1;
                } else {
                    note(tx, tenant, id, "corrected", Some(pass.execution_id), now)?;
                    run.corrected += 1;
                }
            }
        }
    }
    tx.execute(
        &format!("INSERT INTO learning_runs ({RUN_COLUMNS}) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)"),
        params![
            run.execution_id.to_string(),
            tenant.as_str(),
            key,
            now.millis(),
            run.model,
            run.cost_micros.min(i64::MAX as u64) as i64,
            run.added,
            run.reinforced,
            run.corrected,
            run.waiting,
            run.error,
        ],
    )
    .map_err(storage)?;
    Ok((!gone).then_some(run))
}

pub(super) fn links(conn: &Connection, tenant: &TenantId) -> Result<Vec<(MemoryId, MemoryId)>> {
    let mut statement = conn
        .prepare("SELECT from_id, to_id FROM memory_links WHERE tenant = ?1 ORDER BY created_at, from_id, to_id")
        .map_err(storage)?;
    let rows = statement
        .query_map(params![tenant.as_str()], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))
        .map_err(storage)?;
    let mut out = Vec::new();
    for row in rows {
        let (from, to) = row.map_err(storage)?;
        if let (Ok(from), Ok(to)) = (from.parse(), to.parse()) {
            out.push((from, to));
        }
    }
    Ok(out)
}

pub(super) fn changes(conn: &Connection, tenant: &TenantId) -> Result<Vec<MemoryChange>> {
    let mut statement = conn
        .prepare("SELECT item, kind, execution_id, at FROM memory_changes WHERE tenant = ?1 ORDER BY at, seq")
        .map_err(storage)?;
    let rows = statement
        .query_map(params![tenant.as_str()], |r| {
            Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?, r.get::<_, Option<String>>(2)?, r.get::<_, i64>(3)?))
        })
        .map_err(storage)?;
    let mut out = Vec::new();
    for row in rows {
        let (item, kind, execution, at) = row.map_err(storage)?;
        if let Ok(item) = item.parse() {
            out.push(MemoryChange {
                item,
                kind,
                execution_id: execution.and_then(|e| e.parse().ok()),
                at: Timestamp(at),
            });
        }
    }
    Ok(out)
}

pub(super) fn waiting(conn: &Connection, tenant: &TenantId) -> Result<Vec<MemoryItem>> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT {ITEM_COLUMNS} FROM memory_items WHERE tenant = ?1 AND status = 'waiting' ORDER BY created_at, id"
        ))
        .map_err(storage)?;
    let rows = statement.query_map(params![tenant.as_str()], item_from).map_err(storage)?;
    rows.map(|r| r.map_err(storage)).collect()
}

/// Put something that waited in force.
pub(super) fn approve(
    tx: &Transaction<'_>,
    tenant: &TenantId,
    mut item: MemoryItem,
    who: &str,
    now: Timestamp,
) -> Result<MemoryItem> {
    let (_, key) = item.scope.parts();
    if let Some(existing) = same_text(tx, tenant, &key, &text_hash(&item.content), "active")? {
        remove_item(tx, tenant, &item.id.to_string())?;
        confirm(tx, tenant, existing, now)?;
        return load_item(tx, tenant, existing)?.ok_or_else(|| Error::Storage("an item vanished".into()));
    }
    let MemoryOrigin::Learned { replaces, approved_by, .. } = &mut item.origin else {
        return Err(invalid("Only something learned waits for approval."));
    };
    *approved_by = Some(who.chars().take(80).collect());
    let mut old = replaces.clone();
    if let Some(subject) = &item.subject {
        let mut statement = tx
            .prepare("SELECT id FROM memory_items WHERE tenant = ?1 AND scope = 'agent' AND scope_key = ?2 AND subject = ?3 AND status = 'active'")
            .map_err(storage)?;
        let rows =
            statement.query_map(params![tenant.as_str(), key, subject], |r| r.get::<_, String>(0)).map_err(storage)?;
        for id in rows {
            if let Ok(id) = id.map_err(storage)?.parse()
                && !old.contains(&id)
            {
                old.push(id);
            }
        }
    }
    *replaces = old.clone();
    if old.is_empty() && learned_active(tx, tenant, &key)? >= MAX_LEARNED {
        return Err(invalid("This agent keeps 300 learned memories at most. Forget some first."));
    }
    for id in &old {
        supersede(tx, tenant, *id, item.id, now)?;
    }
    tx.execute(
        "UPDATE memory_items SET status = 'active', origin = ?1, updated_at = ?2, confirmed_at = ?2 WHERE id = ?3 AND tenant = ?4",
        params![encode(&item.origin)?, now.millis(), item.id.to_string(), tenant.as_str()],
    )
    .map_err(storage)?;
    note(tx, tenant, item.id, "approved", None, now)?;
    load_item(tx, tenant, item.id)?.ok_or_else(|| Error::Storage("an item vanished".into()))
}

/// Remove something learned and bring back what it replaced. `false` when `id` is not something learned.
pub(super) fn undo(tx: &Transaction<'_>, tenant: &TenantId, id: MemoryId, now: Timestamp) -> Result<bool> {
    let Some(item) = load_item(tx, tenant, id)?.filter(|i| matches!(i.origin, MemoryOrigin::Learned { .. })) else {
        return Ok(false);
    };
    if item.status == MemoryStatus::Superseded {
        // Something newer stands in its place: what it had replaced now points there.
        tx.execute(
            "UPDATE memory_items SET superseded_by = ?1 WHERE tenant = ?2 AND superseded_by = ?3",
            params![item.superseded_by.map(|s| s.to_string()), tenant.as_str(), id.to_string()],
        )
        .map_err(storage)?;
    } else if item.status == MemoryStatus::Active {
        tx.execute("UPDATE memory_items SET status = 'superseded' WHERE id = ?1", params![id.to_string()])
            .map_err(storage)?;
        // `OR IGNORE`: when the same text is in force again already, the old copy stays out.
        tx.execute(
            "UPDATE OR IGNORE memory_items SET status = 'active', superseded_by = NULL, updated_at = ?1 WHERE tenant = ?2 AND superseded_by = ?3",
            params![now.millis(), tenant.as_str(), id.to_string()],
        )
        .map_err(storage)?;
    }
    remove_item(tx, tenant, &id.to_string())
}

/// The learned memories of an agent made since `since`, newest first, so that taking them back in this order restores history.
pub(super) fn learned_since(
    conn: &Connection,
    tenant: &TenantId,
    agent: AgentId,
    since: Timestamp,
) -> Result<Vec<MemoryId>> {
    let mut statement = conn
        .prepare(&format!(
            "SELECT id FROM memory_items WHERE tenant = ?1 AND scope = 'agent' AND scope_key = ?2 AND created_at >= ?3 AND {LEARNED} ORDER BY created_at DESC, rowid DESC"
        ))
        .map_err(storage)?;
    let rows = statement
        .query_map(params![tenant.as_str(), agent.to_string(), since.millis()], |r| r.get::<_, String>(0))
        .map_err(storage)?;
    let mut out = Vec::new();
    for row in rows {
        if let Ok(id) = row.map_err(storage)?.parse() {
            out.push(id);
        }
    }
    Ok(out)
}
