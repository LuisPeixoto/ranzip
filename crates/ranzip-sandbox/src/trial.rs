//! Throwaway copies of a work's tree, where the system of the work is tried (ADR-0114).
//!
//! A system that is started writes where it runs: its database, its accounts, its sample records. Run in the work's own copy, all of
//! that was committed with the work and delivered. So it runs in a copy of the tree made for the occasion, and the names of the files
//! it added or changed there are kept: a hand-over that holds one of them is refused.
//!
//! The list and the snapshot it is measured against are kept beside the copy, where nothing the sandbox runs can write.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use crate::ExecConfig;
use crate::exec_tool::exec_state_dir;

/// The most files a copy to try the system in holds.
const MAX_FILES: usize = 200_000;
/// The most bytes it holds.
const MAX_BYTES: u64 = 4 * 1024 * 1024 * 1024;
/// The most written files that are remembered by name.
const MAX_WRITTEN: usize = 10_000;

/// A file as it was when the copy was made: its length and when it was last changed.
type Snapshot = BTreeMap<String, (u64, u128)>;

/// One copy to try the system in.
pub struct Trial {
    /// The copy, which is where the system runs.
    pub tree: PathBuf,
    holder: PathBuf,
    config: ExecConfig,
    root: PathBuf,
}

/// Where the copies to try the system of the work at `root` are kept.
fn base(config: &ExecConfig, root: &Path) -> PathBuf {
    let mut name = exec_state_dir(config, root).into_os_string();
    name.push(".trials");
    PathBuf::from(name)
}

/// The list is read and written by one at a time.
fn guard() -> std::sync::MutexGuard<'static, ()> {
    static LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());
    LOCK.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
}

fn list_file(config: &ExecConfig, root: &Path) -> PathBuf {
    base(config, root).join("written.json")
}

fn read_list(config: &ExecConfig, root: &Path) -> std::io::Result<BTreeSet<String>> {
    match std::fs::read(list_file(config, root)) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
        Err(e) => Err(e),
    }
}

/// The files under `dir`, by their path from it with `/` between the parts, without `.git` at the top. Links are not followed.
fn walk(
    dir: &Path,
    mut file: impl FnMut(&str, &Path, &std::fs::Metadata) -> std::io::Result<()>,
) -> std::io::Result<()> {
    let mut pending = vec![(dir.to_path_buf(), String::new())];
    while let Some((folder, inside)) = pending.pop() {
        for entry in std::fs::read_dir(&folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            if inside.is_empty() && name.eq_ignore_ascii_case(".git") {
                continue;
            }
            let path = entry.path();
            let relative = if inside.is_empty() { name } else { format!("{inside}/{name}") };
            let meta = std::fs::symlink_metadata(&path)?;
            if meta.is_dir() {
                pending.push((path, relative));
            } else {
                file(&relative, &path, &meta)?;
            }
        }
    }
    Ok(())
}

fn stamp(meta: &std::fs::Metadata) -> (u64, u128) {
    let changed = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_nanos());
    (meta.len(), changed)
}

/// What a copy holds that is not as it was when it was made.
fn differences(holder: &Path) -> std::io::Result<BTreeSet<String>> {
    let before: Snapshot = match std::fs::read(holder.join("snapshot.json")) {
        Ok(bytes) => serde_json::from_slice(&bytes).map_err(std::io::Error::other)?,
        // A copy that was never finished ran nothing.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(BTreeSet::new()),
        Err(e) => return Err(e),
    };
    let mut changed = BTreeSet::new();
    walk(&holder.join("tree"), |path, _, meta| {
        if before.get(path) != Some(&stamp(meta)) && changed.len() < MAX_WRITTEN {
            changed.insert(path.to_string());
        }
        Ok(())
    })?;
    Ok(changed)
}

/// Add what one copy saw written to the list of the work, and remove the copy.
fn fold(config: &ExecConfig, root: &Path, holder: &Path) -> std::io::Result<()> {
    if !holder.exists() {
        return Ok(());
    }
    let changed = differences(holder)?;
    if !changed.is_empty() {
        let mut all = read_list(config, root)?;
        all.extend(changed);
        while all.len() > MAX_WRITTEN {
            all.pop_last();
        }
        let bytes = serde_json::to_vec(&all).map_err(std::io::Error::other)?;
        let part = list_file(config, root).with_extension("part");
        std::fs::write(&part, bytes)?;
        std::fs::rename(part, list_file(config, root))?;
    }
    std::fs::remove_dir_all(holder)
}

#[cfg(unix)]
fn copy_link(from: &Path, to: &Path) -> std::io::Result<()> {
    std::os::unix::fs::symlink(std::fs::read_link(from)?, to)
}

#[cfg(not(unix))]
fn copy_link(from: &Path, to: &Path) -> std::io::Result<()> {
    // A link that leads to a file is copied as that file; any other is left out.
    if std::fs::metadata(from).is_ok_and(|m| m.is_file()) {
        std::fs::copy(from, to)?;
    }
    Ok(())
}

fn fill(root: &Path, tree: &Path) -> std::io::Result<Snapshot> {
    let (mut files, mut bytes) = (0usize, 0u64);
    std::fs::create_dir_all(tree)?;
    walk(root, |relative, path, meta| {
        files += 1;
        bytes = bytes.saturating_add(meta.len());
        if files > MAX_FILES || bytes > MAX_BYTES {
            return Err(std::io::Error::other("the copy of the work is too large to make another of it to try it in"));
        }
        let to = tree.join(relative);
        if let Some(parent) = to.parent() {
            std::fs::create_dir_all(parent)?;
        }
        if meta.file_type().is_symlink() {
            copy_link(path, &to)
        } else {
            // On APFS and other file systems that can, this shares the content until one of the two changes.
            std::fs::copy(path, &to).map(drop)
        }
    })?;
    let mut snapshot = Snapshot::new();
    walk(tree, |relative, _, meta| {
        snapshot.insert(relative.to_string(), stamp(meta));
        Ok(())
    })?;
    Ok(snapshot)
}

impl Trial {
    /// Make a copy of the tree at `root`, which must be resolved, to try the system in. `name` says who uses it: a copy of the same
    /// name that is there is counted and removed first.
    pub fn make(config: &ExecConfig, root: &Path, name: &str) -> std::io::Result<Trial> {
        let _one = guard();
        let holder = base(config, root).join(name);
        fold(config, root, &holder)?;
        std::fs::create_dir_all(&holder)?;
        let tree = holder.join("tree");
        let snapshot = fill(root, &tree)?;
        std::fs::write(holder.join("snapshot.json"), serde_json::to_vec(&snapshot).map_err(std::io::Error::other)?)?;
        Ok(Trial { tree: std::fs::canonicalize(tree)?, holder, config: config.clone(), root: root.to_path_buf() })
    }

    /// Count what was written and remove the copy. A copy that is not finished is counted later.
    pub fn end(self) -> std::io::Result<()> {
        let _one = guard();
        fold(&self.config, &self.root, &self.holder)
    }
}

/// The files that running the system of the work at `root` has added or changed, in any copy made to try it, finished or not.
pub fn written(config: &ExecConfig, root: &Path) -> std::io::Result<BTreeSet<String>> {
    let root = std::fs::canonicalize(root)?;
    let _one = guard();
    let mut all = read_list(config, &root)?;
    match std::fs::read_dir(base(config, &root)) {
        Ok(entries) => {
            for entry in entries {
                let path = entry?.path();
                if path.is_dir() {
                    all.extend(differences(&path)?);
                }
            }
        }
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => return Err(e),
    }
    Ok(all)
}

/// Remove everything kept about trying the system of the work at `root`, with the work's copy.
pub fn forget(config: &ExecConfig, root: &Path) {
    let root = std::fs::canonicalize(root).unwrap_or_else(|_| root.to_path_buf());
    let _ = std::fs::remove_dir_all(base(config, &root));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_written_in_a_copy_is_named_and_the_tree_it_was_made_from_is_left_alone() {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let root = base.join("tree");
        std::fs::create_dir_all(root.join(".git")).unwrap();
        std::fs::create_dir_all(root.join("src")).unwrap();
        std::fs::write(root.join(".git/HEAD"), "x").unwrap();
        std::fs::write(root.join("src/app.js"), "code").unwrap();
        std::fs::write(root.join("seed.json"), "[]").unwrap();
        let config = ExecConfig { state_dir: base.join("exec"), data_home: base.clone() };

        let trial = Trial::make(&config, &root, "app").unwrap();
        assert!(!trial.tree.join(".git").exists());
        assert_eq!(std::fs::read_to_string(trial.tree.join("src/app.js")).unwrap(), "code");
        assert_eq!(written(&config, &root).unwrap(), BTreeSet::new());
        std::fs::create_dir_all(trial.tree.join("data")).unwrap();
        std::fs::write(trial.tree.join("data/users.json"), "[1]").unwrap();
        std::fs::write(trial.tree.join("seed.json"), "[1,2,3]").unwrap();
        let both: BTreeSet<String> = ["data/users.json", "seed.json"].map(String::from).into();
        // Named while the copy is there, and still after it is gone or replaced.
        assert_eq!(written(&config, &root).unwrap(), both);
        let again = Trial::make(&config, &root, "app").unwrap();
        assert!(!again.tree.join("data").exists(), "each copy starts from the tree");
        assert_eq!(written(&config, &root).unwrap(), both);
        again.end().unwrap();
        assert_eq!(written(&config, &root).unwrap(), both);
        assert_eq!(std::fs::read_to_string(root.join("seed.json")).unwrap(), "[]");
        assert!(!root.join("data").exists());
        forget(&config, &root);
        assert_eq!(written(&config, &root).unwrap(), BTreeSet::new());
    }
}
