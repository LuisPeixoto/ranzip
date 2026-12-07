//! Accounts of model providers (ADR-0073): what a person chose for a provider, how they sign in to it, which account is
//! the active one, and which commands that print a key they approved. **No secret is stored here**: the secret of an
//! account is in the keychain under its id.

use std::path::Path;
use std::sync::Arc;

use parking_lot::Mutex;
use ranzip_core::{ConnectionId, Error, Reason, Result};
use rusqlite::{Connection as Db, OptionalExtension, Row, params};
use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::errors::storage;

/// The most accounts one provider may have.
pub const MAX_ACCOUNTS_PER_PROVIDER: usize = 20;
/// The longest label.
pub const MAX_LABEL_CHARS: usize = 40;

/// One account of a provider.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Account {
    /// `acct-` and twelve hex digits. Also the name of the account's secret in the keychain.
    pub id: String,
    /// The provider instance it belongs to.
    pub provider: String,
    /// A name for people: "work", "personal".
    pub label: String,
    /// How it signs in: `key`, `env`, `command`, or a cloud or service method.
    pub method: String,
    /// What the method needs besides a secret (a region, a variable name, a command line): never a secret.
    pub detail: Value,
    /// The account calls use. One per provider at most.
    pub active: bool,
    /// When it was made, in milliseconds since the epoch.
    pub created_at: i64,
    /// When a call last used it.
    pub last_used_at: Option<i64>,
}

/// Accounts in the same SQLite file as everything else, on a connection of their own.
#[derive(Clone)]
pub struct SqliteAccountStore {
    conn: Arc<Mutex<Db>>,
}

fn refused<const N: usize>(code: &'static str, args: [(&'static str, String); N]) -> Error {
    Error::Refused(Box::new(Reason::new(code, args)))
}

const COLUMNS: &str = "id, provider, label, method, detail, active, created_at, last_used_at";

fn account_from(row: &Row<'_>) -> rusqlite::Result<Account> {
    let detail: String = row.get(4)?;
    Ok(Account {
        id: row.get(0)?,
        provider: row.get(1)?,
        label: row.get(2)?,
        method: row.get(3)?,
        detail: serde_json::from_str(&detail).unwrap_or(Value::Null),
        active: row.get(5)?,
        created_at: row.get(6)?,
        last_used_at: row.get(7)?,
    })
}

/// The label of an account: text a person can read, with no control characters.
pub fn valid_label(label: &str) -> bool {
    let trimmed = label.trim();
    !trimmed.is_empty()
        && trimmed == label
        && label.chars().count() <= MAX_LABEL_CHARS
        && !label.chars().any(char::is_control)
}

/// True for the id of an account (`acct-` and twelve hex digits).
pub fn is_account_id(id: &str) -> bool {
    id.strip_prefix("acct-").is_some_and(|rest| rest.len() == 12 && rest.chars().all(|c| c.is_ascii_hexdigit()))
}

impl SqliteAccountStore {
    /// Open the database at `path` (creating and migrating it when needed).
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

    fn with<T>(&self, work: impl FnOnce(&mut Db) -> Result<T>) -> Result<T> {
        let mut conn = self.conn.lock();
        work(&mut conn)
    }

    /// The accounts of one provider, or of all of them, oldest first.
    pub fn list(&self, provider: Option<&str>) -> Result<Vec<Account>> {
        self.with(|conn| {
            let sql = format!(
                "SELECT {COLUMNS} FROM provider_accounts WHERE (?1 IS NULL OR provider = ?1) ORDER BY provider, created_at, id"
            );
            let mut statement = conn.prepare(&sql).map_err(storage)?;
            let rows = statement.query_map(params![provider], account_from).map_err(storage)?;
            rows.collect::<rusqlite::Result<Vec<_>>>().map_err(storage)
        })
    }

    /// One account.
    pub fn get(&self, id: &str) -> Result<Option<Account>> {
        self.with(|conn| one(conn, "id", id))
    }

    /// The account calls to `provider` use, when one is set.
    pub fn active(&self, provider: &str) -> Result<Option<Account>> {
        self.with(|conn| {
            conn.query_row(
                &format!("SELECT {COLUMNS} FROM provider_accounts WHERE provider = ?1 AND active = 1"),
                params![provider],
                account_from,
            )
            .optional()
            .map_err(storage)
        })
    }

    /// Add an account. The first account of a provider becomes the active one; so does any account added with `activate`.
    pub fn add(
        &self,
        provider: &str,
        label: &str,
        method: &str,
        detail: &Value,
        activate: bool,
        now_ms: i64,
    ) -> Result<Account> {
        if !valid_label(label) {
            return Err(refused("account.label_invalid", [("label", label.to_string())]));
        }
        self.with(|conn| {
            let count: i64 = conn
                .query_row("SELECT COUNT(*) FROM provider_accounts WHERE provider = ?1", params![provider], |r| r.get(0))
                .map_err(storage)?;
            if count as usize >= MAX_ACCOUNTS_PER_PROVIDER {
                return Err(refused("account.too_many", [("max", MAX_ACCOUNTS_PER_PROVIDER.to_string())]));
            }
            let taken: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM provider_accounts WHERE provider = ?1 AND label = ?2",
                    params![provider, label],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if taken > 0 {
                return Err(refused("account.exists", [("provider", provider.to_string()), ("label", label.to_string())]));
            }
            let raw = ConnectionId::new().to_string().replace('-', "");
            let id = format!("acct-{}", &raw[raw.len() - 12..]);
            let active = activate || count == 0;
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
            if active {
                tx.execute("UPDATE provider_accounts SET active = 0 WHERE provider = ?1", params![provider]).map_err(storage)?;
            }
            tx.execute(
                "INSERT INTO provider_accounts (id, provider, label, method, detail, active, created_at) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![id, provider, label, method, detail.to_string(), active, now_ms],
            )
            .map_err(storage)?;
            tx.commit().map_err(storage)?;
            Ok(Account {
                id,
                provider: provider.into(),
                label: label.into(),
                method: method.into(),
                detail: detail.clone(),
                active,
                created_at: now_ms,
                last_used_at: None,
            })
        })
    }

    /// Make an account the one calls use.
    pub fn activate(&self, id: &str) -> Result<Account> {
        self.with(|conn| {
            let account = one(conn, "id", id)?.ok_or_else(|| refused("account.not_found", [("id", id.to_string())]))?;
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
            tx.execute("UPDATE provider_accounts SET active = 0 WHERE provider = ?1", params![account.provider])
                .map_err(storage)?;
            tx.execute("UPDATE provider_accounts SET active = 1 WHERE id = ?1", params![id]).map_err(storage)?;
            tx.commit().map_err(storage)?;
            Ok(Account { active: true, ..account })
        })
    }

    /// Set one field of an account's detail (what the method needs besides a secret).
    pub fn set_detail_field(&self, id: &str, field: &str, value: &Value) -> Result<()> {
        self.with(|conn| {
            let account = one(conn, "id", id)?.ok_or_else(|| refused("account.not_found", [("id", id.to_string())]))?;
            let mut detail = account.detail;
            if !detail.is_object() {
                detail = Value::Object(Default::default());
            }
            detail[field] = value.clone();
            conn.execute("UPDATE provider_accounts SET detail = ?2 WHERE id = ?1", params![id, detail.to_string()])
                .map_err(storage)?;
            Ok(())
        })
    }

    /// Change the label of an account.
    pub fn rename(&self, id: &str, label: &str) -> Result<()> {
        if !valid_label(label) {
            return Err(refused("account.label_invalid", [("label", label.to_string())]));
        }
        self.with(|conn| {
            let account = one(conn, "id", id)?.ok_or_else(|| refused("account.not_found", [("id", id.to_string())]))?;
            let taken: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM provider_accounts WHERE provider = ?1 AND label = ?2 AND id <> ?3",
                    params![account.provider, label, id],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            if taken > 0 {
                return Err(refused("account.exists", [("provider", account.provider), ("label", label.to_string())]));
            }
            conn.execute("UPDATE provider_accounts SET label = ?2 WHERE id = ?1", params![id, label])
                .map_err(storage)?;
            Ok(())
        })
    }

    /// Remove an account. When it was the active one, the oldest account left takes its place.
    pub fn remove(&self, id: &str) -> Result<Account> {
        self.with(|conn| {
            let account = one(conn, "id", id)?.ok_or_else(|| refused("account.not_found", [("id", id.to_string())]))?;
            let tx = conn.transaction_with_behavior(rusqlite::TransactionBehavior::Immediate).map_err(storage)?;
            tx.execute("DELETE FROM provider_accounts WHERE id = ?1", params![id]).map_err(storage)?;
            if account.active {
                tx.execute(
                    "UPDATE provider_accounts SET active = 1 WHERE id = (SELECT id FROM provider_accounts WHERE provider = ?1 ORDER BY created_at, id LIMIT 1)",
                    params![account.provider],
                )
                .map_err(storage)?;
            }
            tx.commit().map_err(storage)?;
            Ok(account)
        })
    }

    /// Note that a call used an account.
    pub fn touch(&self, id: &str, now_ms: i64) -> Result<()> {
        self.with(|conn| {
            conn.execute("UPDATE provider_accounts SET last_used_at = ?2 WHERE id = ?1", params![id, now_ms])
                .map_err(storage)?;
            Ok(())
        })
    }

    /// Record that a person approved the command whose hash this is.
    pub fn approve_command(&self, hash: &str, provider: &str, now_ms: i64) -> Result<()> {
        self.with(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO approved_commands (hash, provider, approved_at) VALUES (?1, ?2, ?3)",
                params![hash, provider, now_ms],
            )
            .map_err(storage)?;
            Ok(())
        })
    }

    /// Whether the command with this hash was approved for this provider.
    pub fn command_approved(&self, hash: &str, provider: &str) -> Result<bool> {
        self.with(|conn| {
            let found: i64 = conn
                .query_row(
                    "SELECT COUNT(*) FROM approved_commands WHERE hash = ?1 AND provider = ?2",
                    params![hash, provider],
                    |r| r.get(0),
                )
                .map_err(storage)?;
            Ok(found > 0)
        })
    }

    /// Take back the approval of a command.
    pub fn revoke_command(&self, hash: &str) -> Result<()> {
        self.with(|conn| {
            conn.execute("DELETE FROM approved_commands WHERE hash = ?1", params![hash]).map_err(storage)?;
            Ok(())
        })
    }

    /// Take back every command approval of a provider and drop the models it listed.
    pub fn forget_provider(&self, provider: &str) -> Result<()> {
        self.with(|conn| {
            conn.execute("DELETE FROM approved_commands WHERE provider = ?1", params![provider]).map_err(storage)?;
            conn.execute("DELETE FROM provider_models_cache WHERE provider = ?1", params![provider])
                .map_err(storage)?;
            Ok(())
        })
    }

    /// Keep the models a server listed, for while it is off.
    pub fn save_models(&self, provider: &str, models: &Value, now_ms: i64) -> Result<()> {
        self.with(|conn| {
            conn.execute(
                "INSERT OR REPLACE INTO provider_models_cache (provider, fetched_at, models) VALUES (?1, ?2, ?3)",
                params![provider, now_ms, models.to_string()],
            )
            .map_err(storage)?;
            Ok(())
        })
    }

    /// The models a server listed last, and when.
    pub fn cached_models(&self, provider: &str) -> Result<Option<(i64, Value)>> {
        self.with(|conn| {
            let row: Option<(i64, String)> = conn
                .query_row(
                    "SELECT fetched_at, models FROM provider_models_cache WHERE provider = ?1",
                    params![provider],
                    |r| Ok((r.get(0)?, r.get(1)?)),
                )
                .optional()
                .map_err(storage)?;
            Ok(row.and_then(|(at, text)| serde_json::from_str(&text).ok().map(|models| (at, models))))
        })
    }
}

fn one(conn: &Db, key: &str, value: &str) -> Result<Option<Account>> {
    conn.query_row(&format!("SELECT {COLUMNS} FROM provider_accounts WHERE {key} = ?1"), params![value], account_from)
        .optional()
        .map_err(storage)
}
