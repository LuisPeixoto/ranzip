//! The copy of the database that is made before it is upgraded (ADR-0115). An upgrade cannot be undone, and an older Ranzip refuses a
//! newer database, so the database as it was is kept beside it: putting that file in its place is the way back.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rusqlite::{Connection, OpenFlags};

use crate::schema::LATEST;

/// How many copies are kept: the newest ones.
pub const KEPT: usize = 2;
/// A copy that was not finished and is older than this was left by a program that stopped.
const ABANDONED: Duration = Duration::from_secs(60 * 60);

/// A copy kept beside the database.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SchemaCopy {
    /// Where it is.
    pub path: PathBuf,
    /// The schema of the database it holds.
    pub schema: u32,
    /// Its size.
    pub bytes: u64,
    /// When it was made, in seconds since 1970.
    pub made_at: u64,
}

fn beside(database: &Path, ending: &str) -> PathBuf {
    let mut name = database.file_name().unwrap_or_default().to_os_string();
    name.push(ending);
    database.with_file_name(name)
}

/// The schema a file of this folder says it is a copy of, by its name.
fn schema_of(database: &Path, file: &Path) -> Option<u32> {
    let name = file.file_name()?.to_str()?;
    let rest = name.strip_prefix(database.file_name()?.to_str()?)?;
    rest.strip_prefix(".schema-")?.strip_suffix(".bak")?.parse().ok()
}

fn folder(database: &Path) -> &Path {
    match database.parent() {
        Some(parent) if !parent.as_os_str().is_empty() => parent,
        _ => Path::new("."),
    }
}

fn modified(meta: &std::fs::Metadata) -> u64 {
    meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs())
}

/// The copies kept of the database at `database`, the newest first.
pub fn schema_copies(database: &Path) -> std::io::Result<Vec<SchemaCopy>> {
    let entries = match std::fs::read_dir(folder(database)) {
        Ok(entries) => entries,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => return Err(e),
    };
    let mut found = Vec::new();
    for entry in entries {
        let path = entry?.path();
        let Some(schema) = schema_of(database, &path) else { continue };
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.is_file() {
            found.push(SchemaCopy { path, schema, bytes: meta.len(), made_at: modified(&meta) });
        }
    }
    found.sort_by_key(|c| std::cmp::Reverse((c.made_at, c.schema)));
    Ok(found)
}

/// Remove every copy of the database at `database`, and what an unfinished one left. Says how many copies went.
pub fn remove_schema_copies(database: &Path) -> std::io::Result<usize> {
    let copies = schema_copies(database)?;
    for copy in &copies {
        std::fs::remove_file(&copy.path)?;
    }
    remove_unfinished(database, Duration::ZERO);
    Ok(copies.len())
}

/// Remove the unfinished copies that are at least `older` old. What cannot be removed stays for next time.
fn remove_unfinished(database: &Path, older: Duration) {
    let Some(prefix) = database.file_name().and_then(|n| n.to_str()).map(|n| format!("{n}.copying-")) else { return };
    let Ok(entries) = std::fs::read_dir(folder(database)) else { return };
    for entry in entries.filter_map(Result::ok) {
        let abandoned = entry
            .metadata()
            .and_then(|m| m.modified())
            .is_ok_and(|t| SystemTime::now().duration_since(t).is_ok_and(|age| age >= older));
        if abandoned && entry.file_name().to_string_lossy().starts_with(&prefix) {
            let _ = std::fs::remove_file(entry.path());
        }
    }
}

/// Make an empty file only the owner can read, which SQLite then writes the copy into.
fn private_file(path: &Path) -> std::io::Result<()> {
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options.open(path).map(drop)
}

/// Write the database into `part`, check that what was written can be read, and give it its name.
fn write_copy(conn: &Connection, database: &Path, part: &Path) -> Result<(), String> {
    let target = part.to_str().ok_or("the folder has a name that is not text")?;
    private_file(part).map_err(|e| e.to_string())?;
    conn.execute("VACUUM INTO ?1", [target]).map_err(|e| e.to_string())?;
    let schema: u32 = {
        let copy = Connection::open_with_flags(part, OpenFlags::SQLITE_OPEN_READ_ONLY).map_err(|e| e.to_string())?;
        let sound: String = copy.query_row("PRAGMA quick_check(1)", [], |r| r.get(0)).map_err(|e| e.to_string())?;
        if sound != "ok" {
            return Err(format!("the copy is not sound: {sound}"));
        }
        copy.pragma_query_value(None, "user_version", |r| r.get(0)).map_err(|e| e.to_string())?
    };
    // Another program finished the upgrade while this one was copying: its copy is the one that matters.
    if schema >= LATEST {
        return std::fs::remove_file(part).map_err(|e| e.to_string());
    }
    // Made to last before the database changes. Opened for writing: Windows refuses to flush a file opened only to be read.
    std::fs::OpenOptions::new().write(true).open(part).and_then(|f| f.sync_all()).map_err(|e| e.to_string())?;
    std::fs::rename(part, beside(database, &format!(".schema-{schema}.bak"))).map_err(|e| e.to_string())
}

/// Keep a copy of the database of `conn` before it is upgraded. A database that is not in a file has none. When no copy can be made
/// this fails, and the database must not be changed.
pub(crate) fn before_upgrade(conn: &Connection) -> Result<(), String> {
    let database = match conn.path() {
        Some("") => return Ok(()),
        Some(path) => PathBuf::from(path),
        None => return Err(failed("its folder has a name that is not text")),
    };
    remove_unfinished(&database, ABANDONED);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    static NUMBER: AtomicU64 = AtomicU64::new(0);
    let number = NUMBER.fetch_add(1, Ordering::Relaxed);
    let part = beside(&database, &format!(".copying-{}-{nanos}-{number}", std::process::id()));
    if let Err(why) = write_copy(conn, &database, &part) {
        let _ = std::fs::remove_file(&part);
        return Err(failed(&why));
    }
    for old in schema_copies(&database).unwrap_or_default().into_iter().skip(KEPT) {
        if let Err(error) = std::fs::remove_file(&old.path) {
            tracing::warn!(%error, "an old copy of the database could not be removed");
        }
    }
    tracing::info!(folder = %folder(&database).display(), "the database was copied before upgrading it");
    Ok(())
}

fn failed(why: &str) -> String {
    format!(
        "The database could not be copied before upgrading it, so nothing was changed: {why}. Free some space or check the permissions of the data folder, then open Ranzip again."
    )
}
