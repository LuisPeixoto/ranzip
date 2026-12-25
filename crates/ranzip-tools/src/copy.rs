//! The isolated copy of a repository that a piece of work happens in (ADR-0094).
//!
//! The copy is a clone of the repository, made through git's own transport, so it holds only what the repository reaches (no
//! unreachable object, nothing shared with the original, not even a hard link): nothing running in the copy can change a file of the
//! original. It starts at the commit the original is at, on a branch of its own, and has no remote. The original is not written to until
//! a person asks for the result: then the branch is fetched into it, checked object by object, and only as a new branch that never
//! replaces one.
//!
//! An agent can write anything in the copy, `.git` included, so every git command here is the hardened one of [`crate::git`] run
//! without the person's own configuration, with a refusal of a copy whose configuration could run something, of a repository inside
//! the copy, and of one that borrows objects from somewhere else.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ranzip_core::ToolError;
use tokio_util::sync::CancellationToken;

use crate::git::{LOCAL_TIMEOUT, MAX_OUTPUT, Repo, failed, for_git, plain_name};
use crate::workspace::RelativePath;

/// How long a clone, or a fetch of a branch into the original, may take.
const BIG_TIMEOUT: Duration = Duration::from_secs(600);
/// The most files a summary of changes lists.
pub const MAX_SUMMARY_FILES: usize = 500;

/// A copy that was made.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WorkCopy {
    /// The copy's top folder, which is the workspace of the work.
    pub dir: PathBuf,
    /// The branch the work happens on.
    pub branch: String,
    /// The commit the copy started from.
    pub base: String,
    /// The original had changes that were not committed. They are not in the copy.
    pub dirty: bool,
}

/// One file the work changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    /// Where, from the top of the repository.
    pub path: String,
    /// Lines added, or `None` for a file that is not text.
    pub added: Option<u64>,
    /// Lines removed, or `None` for a file that is not text.
    pub removed: Option<u64>,
}

/// What the work changed, as a whole.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Summary {
    /// The files, up to [`MAX_SUMMARY_FILES`].
    pub files: Vec<Changed>,
    /// How many files changed in all.
    pub total_files: usize,
    /// Lines added in all.
    pub added: u64,
    /// Lines removed in all.
    pub removed: u64,
    /// There are more files than are listed.
    pub truncated: bool,
}

fn text(path: &Path) -> Result<String, ToolError> {
    for_git(path)
        .to_str()
        .map(str::to_string)
        .ok_or_else(|| failed("A folder with a name that is not text cannot be used."))
}

fn plain_commit(hash: &str) -> Result<(), ToolError> {
    if matches!(hash.len(), 40 | 64) && hash.bytes().all(|b| b.is_ascii_hexdigit()) {
        Ok(())
    } else {
        Err(failed("A commit is named by its full hash."))
    }
}

/// Whether a name is `.git` as a file system reads it: without case, without the characters macOS ignores, and without the dots and
/// spaces Windows drops from the end of a name (or as its short name).
fn is_git_name(name: &str) -> bool {
    let kept: String = name
        .chars()
        .filter(
            |c| !matches!(c, '\u{200c}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{206a}'..='\u{206f}' | '\u{feff}'),
        )
        .collect();
    let trimmed = kept.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    trimmed == ".git" || trimmed.starts_with("git~")
}

/// Refuse a copy that holds a repository of its own below the top. Git would take such a folder for a submodule and read its
/// configuration and attributes when adding or looking at it, which can run a program the agent named.
fn refuse_nested_repositories(dir: &Path) -> Result<(), ToolError> {
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let path = entry.path();
            let top = folder == dir;
            if is_git_name(&entry.file_name().to_string_lossy()) {
                if top && entry.file_name() == ".git" {
                    continue;
                }
                let shown = path.strip_prefix(dir).unwrap_or(&path).display().to_string();
                return Err(failed(format!(
                    "The copy has a git repository of its own at {shown}, which Ranzip does not commit. Remove it and try again."
                )));
            }
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
            }
        }
    }
    Ok(())
}

/// The copy as a repository git can be run in: its git folder is a folder of its own that borrows nothing from anywhere else, and its
/// configuration can run nothing.
async fn open_copy(dir: &Path, cancel: &CancellationToken) -> Result<Repo, ToolError> {
    let git = dir.join(".git");
    if !std::fs::symlink_metadata(&git).is_ok_and(|meta| meta.is_dir()) {
        return Err(failed("The copy has no git folder of its own."));
    }
    for borrowed in ["objects/info/alternates", "objects/info/http-alternates", "commondir", "shallow", "info/grafts"] {
        if std::fs::symlink_metadata(git.join(borrowed)).is_ok() {
            return Err(failed(format!(
                "The copy's git folder has {borrowed}, which lets it show what is not its own, so Ranzip does not use it."
            )));
        }
    }
    Repo::open_isolated(dir, cancel).await
}

/// Make a new, empty repository at `dir` for a new project (ADR-0105): the folder must not exist yet, or be empty, and its parent must
/// exist. Nothing is configured in it and no hook is installed (`--template=`); no commit is made, so the work's copy starts from an
/// empty commit of its own.
pub async fn new_repository(dir: &Path, cancel: &CancellationToken) -> Result<PathBuf, ToolError> {
    if !dir.is_absolute() {
        return Err(failed("The folder of a new project is a full path."));
    }
    if ranzip_core::design::climbs(dir) {
        return Err(failed("The folder of a new project cannot go up with “..”."));
    }
    let parent = dir.parent().ok_or_else(|| failed("A new project needs a folder to be made in."))?;
    let name = dir.file_name().ok_or_else(|| failed("A new project needs a name."))?;
    let parent = std::fs::canonicalize(parent)
        .map_err(|_| failed("The folder a new project is made in does not exist: make it first, or choose another."))?;
    let dir = parent.join(name);
    match std::fs::symlink_metadata(&dir) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            std::fs::create_dir(&dir)
                .map_err(|e| failed(format!("The folder of the new project could not be made: {e}")))?;
        }
        Ok(meta) if meta.file_type().is_dir() => {
            let empty = std::fs::read_dir(&dir).map(|mut d| d.next().is_none()).unwrap_or(false);
            if !empty {
                return Err(failed(
                    "That folder already has files: a new project goes in a folder that is empty or does not exist yet.",
                ));
            }
        }
        Ok(_) => return Err(failed("That path is a file or a link, not a folder for a new project.")),
        Err(e) => return Err(failed(format!("The folder of the new project cannot be used: {e}"))),
    }
    let dir_text = text(&dir)?;
    Repo::at(parent).ok(["init", "--quiet", "--template=", dir_text.as_str()], cancel).await?;
    Ok(dir)
}

/// Make a copy of the repository at `source` in `dir` (which must not exist yet), on a new branch `branch` started at the commit the
/// repository is at (or at an empty commit of its own, when the repository has none yet). The repository must be the top of a plain repository whose configuration can run nothing.
pub async fn make_copy(
    source: &Path,
    dir: &Path,
    branch: &str,
    cancel: &CancellationToken,
) -> Result<WorkCopy, ToolError> {
    plain_name("branch", branch)?;
    let original = Repo::open(Some(source), cancel).await?;
    // A repository with no commit yet (a new project) is copied too: the copy starts from an empty commit of its own, so the work has a
    // base to be measured from. That commit is never in the person's repository until the branch is delivered.
    let base = match original.ok(["rev-parse", "--verify", "-q", "HEAD^{commit}"], cancel).await {
        Ok(found) => Some(found.stdout.trim().to_string()),
        Err(_) => None,
    };
    let dirty =
        !original.ok(["status", "--porcelain=v1", "-z", "--untracked-files=normal"], cancel).await?.stdout.is_empty();
    if dir.exists() {
        return Err(failed("The folder for the copy already exists."));
    }
    let parent = dir.parent().ok_or_else(|| failed("The copy needs a folder to be made in."))?;
    std::fs::create_dir_all(parent).map_err(|e| failed(format!("The folder for the copy could not be made: {e}")))?;
    let parent =
        std::fs::canonicalize(parent).map_err(|e| failed(format!("The folder for the copy cannot be used: {e}")))?;
    let dir = parent.join(dir.file_name().ok_or_else(|| failed("The copy needs a name."))?);
    let source_text =
        text(&std::fs::canonicalize(source).map_err(|e| failed(format!("The repository cannot be used: {e}")))?)?;
    let dir_text = text(&dir)?;

    // Through git's own transport (`--no-local`), so only what the repository reaches is sent and every object is a new file: a
    // process in the copy that rewrote one could not rewrite the original's, and old secrets in what nothing points to are not copied.
    let cloned = Repo::at(parent)
        .run(
            [
                "clone",
                "--no-local",
                "--origin",
                "origin",
                "--no-checkout",
                "--no-tags",
                "--quiet",
                "--",
                &source_text,
                &dir_text,
            ],
            None,
            cancel,
            BIG_TIMEOUT,
        )
        .await;
    let outcome = match cloned {
        Ok(out) if out.ok => Ok(()),
        Ok(out) => Err(failed(format!("The repository could not be copied: {}", out.stderr))),
        Err(e) => Err(e),
    };
    let made = match outcome {
        Ok(()) => {
            async {
                let copy = open_copy(&dir, cancel).await?;
                // The copy knows nowhere to send anything, and nothing of the original's address.
                copy.ok(["remote", "remove", "origin"], cancel).await?;
                copy.ok(["config", "core.longpaths", "true"], cancel).await?;
                match &base {
                    Some(base) => {
                        copy.ok(["switch", "--quiet", "--create", branch, base.as_str()], cancel).await?;
                        Ok::<String, ToolError>(base.clone())
                    }
                    None => {
                        copy.ok(["switch", "--quiet", "--orphan", branch], cancel).await?;
                        let started = copy
                            .run(
                                [
                                    "-c",
                                    "user.name=Ranzip",
                                    "-c",
                                    "user.email=ranzip@localhost",
                                    "-c",
                                    "commit.gpgsign=false",
                                    "commit",
                                    "--allow-empty",
                                    "--no-verify",
                                    "--quiet",
                                    "--file=-",
                                ],
                                Some(&format!("Start of {branch}")),
                                cancel,
                                LOCAL_TIMEOUT,
                            )
                            .await?;
                        if !started.ok {
                            return Err(failed(format!("The first commit of the copy failed: {}", started.stderr)));
                        }
                        Ok(copy.ok(["rev-parse", "HEAD"], cancel).await?.stdout.trim().to_string())
                    }
                }
            }
            .await
        }
        Err(e) => Err(e),
    };
    let base = match made {
        Ok(base) => base,
        Err(e) => {
            let _ = std::fs::remove_dir_all(&dir);
            return Err(e);
        }
    };
    Ok(WorkCopy { dir, branch: branch.to_string(), base, dirty })
}

/// The temporary files of the workspace tools' writes (`.<name>.ranzip-<16 hex digits>.tmp`), wherever they are in a copy.
const TEMPORARY_FILES: &str = ":(glob)**/.*.ranzip-????????????????.tmp";

/// Commit what is in the copy as it stands, under the name Ranzip, and say the commit, or `None` when nothing changed. The copy must be
/// on `branch`.
pub async fn checkpoint(
    dir: &Path,
    branch: &str,
    message: &str,
    cancel: &CancellationToken,
) -> Result<Option<String>, ToolError> {
    plain_name("branch", branch)?;
    if message.trim().is_empty() {
        return Err(failed("A checkpoint needs a message."));
    }
    let copy = open_copy(dir, cancel).await?;
    let on =
        copy.ok(["symbolic-ref", "-q", "HEAD"], cancel).await.map_err(|_| failed("The copy is not on a branch."))?;
    if on.stdout.trim() != format!("refs/heads/{branch}") {
        return Err(failed(format!("The copy is not on its branch {branch}, so nothing is committed.")));
    }
    refuse_nested_repositories(dir)?;
    copy.ok(["add", "--all", "--ignore-errors"], cancel).await?;
    // A write that was interrupted leaves its temporary file beside the target. It is not part of the work: take it out of what is
    // committed, one that an earlier checkpoint took in included. The file stays on disk, so a write going on right now is not hurt.
    // Pathspecs are literal in every other run; this one is a fixed pattern of Ranzip's own, so it is read as one.
    let dropped = copy
        .run_with(
            ["rm", "--cached", "--quiet", "--force", "--ignore-unmatch", "--", TEMPORARY_FILES],
            None,
            &[("GIT_LITERAL_PATHSPECS", "0".as_ref())],
            MAX_OUTPUT,
            cancel,
            LOCAL_TIMEOUT,
        )
        .await?;
    if !dropped.ok {
        return Err(failed(format!("Git did not leave out the temporary files: {}", dropped.stderr)));
    }
    if copy
        .ok(["status", "--porcelain=v1", "-z", "--untracked-files=no", "--ignore-submodules=all"], cancel)
        .await?
        .stdout
        .is_empty()
    {
        return Ok(None);
    }
    let committed = copy
        .run(
            [
                "-c",
                "user.name=Ranzip",
                "-c",
                "user.email=ranzip@localhost",
                "-c",
                "commit.gpgsign=false",
                "commit",
                "--no-verify",
                "--quiet",
                "--file=-",
            ],
            Some(message),
            cancel,
            LOCAL_TIMEOUT,
        )
        .await?;
    if !committed.ok {
        return Err(failed(format!("Git did not commit: {} {}", committed.stderr, committed.stdout.trim())));
    }
    Ok(Some(copy.ok(["rev-parse", &format!("refs/heads/{branch}")], cancel).await?.stdout.trim().to_string()))
}

/// Put a work's copy back to what `branch` holds: what a program run in it changed or added since the last checkpoint is thrown away.
/// What `.gitignore` names (dependencies, build output) stays. Only for the work's own copy, right after a [`checkpoint`]: anything not
/// committed is lost.
pub async fn put_back(dir: &Path, branch: &str, cancel: &CancellationToken) -> Result<(), ToolError> {
    plain_name("branch", branch)?;
    let copy = open_copy(dir, cancel).await?;
    let on =
        copy.ok(["symbolic-ref", "-q", "HEAD"], cancel).await.map_err(|_| failed("The copy is not on a branch."))?;
    if on.stdout.trim() != format!("refs/heads/{branch}") {
        return Err(failed(format!("The copy is not on its branch {branch}, so nothing in it is put back.")));
    }
    copy.ok(["reset", "--quiet", "--hard", "HEAD"], cancel).await?;
    copy.ok(["clean", "--quiet", "--force", "-d"], cancel).await?;
    Ok(())
}

/// The commit the branch of the copy is at.
pub async fn branch_tip(dir: &Path, branch: &str, cancel: &CancellationToken) -> Result<String, ToolError> {
    plain_name("branch", branch)?;
    let copy = open_copy(dir, cancel).await?;
    let found = copy.ok(["rev-parse", "--verify", "-q", &format!("refs/heads/{branch}")], cancel).await?;
    Ok(found.stdout.trim().to_string())
}

/// What the work changed on `branch` since `base`, file by file.
pub async fn summary(dir: &Path, base: &str, branch: &str, cancel: &CancellationToken) -> Result<Summary, ToolError> {
    plain_commit(base)?;
    plain_name("branch", branch)?;
    let copy = open_copy(dir, cancel).await?;
    let tip = format!("refs/heads/{branch}");
    let out = copy
        .ok(["diff", "--no-ext-diff", "--no-textconv", "--no-renames", "--numstat", "-z", base, &tip, "--"], cancel)
        .await?;
    let mut summary = Summary { truncated: out.cut, ..Summary::default() };
    for entry in out.stdout.split('\0').filter(|e| !e.is_empty()) {
        let mut parts = entry.splitn(3, '\t');
        let (added, removed, path) =
            (parts.next().unwrap_or("-"), parts.next().unwrap_or("-"), parts.next().unwrap_or(""));
        let (added, removed) = (added.parse::<u64>().ok(), removed.parse::<u64>().ok());
        summary.total_files += 1;
        summary.added += added.unwrap_or(0);
        summary.removed += removed.unwrap_or(0);
        if summary.files.len() < MAX_SUMMARY_FILES {
            summary.files.push(Changed { path: path.to_string(), added, removed });
        } else {
            summary.truncated = true;
        }
    }
    Ok(summary)
}

/// Every file the commit `tip` of the copy holds that `base` did not hold as it is, with the name git gives its content.
pub async fn added_or_changed(
    dir: &Path,
    base: &str,
    tip: &str,
    cancel: &CancellationToken,
) -> Result<Vec<(String, String)>, ToolError> {
    plain_commit(base)?;
    plain_commit(tip)?;
    let copy = open_copy(dir, cancel).await?;
    let listed = listing(&copy, ["diff-tree", "-r", "-z", "--no-renames", base, tip], cancel).await?;
    let mut fields = listed.split('\0');
    let mut found = Vec::new();
    while let (Some(head), Some(path)) = (fields.next(), fields.next()) {
        let parts: Vec<&str> = head.split(' ').collect();
        if let [_, _, _, object, kind] = parts[..]
            && kind != "D"
        {
            found.push((path.to_string(), object.to_string()));
        }
    }
    Ok(found)
}

/// The start of the content of a file of the copy, by the name git gives it, as text.
pub async fn content(dir: &Path, object: &str, cancel: &CancellationToken) -> Result<String, ToolError> {
    plain_commit(object)?;
    let copy = open_copy(dir, cancel).await?;
    let out = copy.run_with(["cat-file", "blob", object], None, &[], MAX_LOOKED_AT, cancel, LOCAL_TIMEOUT).await?;
    // Cut at the cap, git may not end well; what was read is still looked at.
    if !out.ok && !out.cut {
        return Err(failed(format!("Git said: {}", out.stderr)));
    }
    Ok(out.stdout)
}

/// The patch the work made on `branch` since `base`, of one file or of all, cut at the size of a reply. Says whether it was cut.
pub async fn patch(
    dir: &Path,
    base: &str,
    branch: &str,
    path: Option<&str>,
    cancel: &CancellationToken,
) -> Result<(String, bool), ToolError> {
    plain_commit(base)?;
    plain_name("branch", branch)?;
    let copy = open_copy(dir, cancel).await?;
    let tip = format!("refs/heads/{branch}");
    let mut args: Vec<String> = ["diff", "--no-ext-diff", "--no-textconv", "--no-renames", base, tip.as_str(), "--"]
        .map(str::to_string)
        .to_vec();
    if let Some(path) = path {
        let named = RelativePath::parse(path)?;
        if named.is_root() || named.in_git_folder() {
            return Err(failed("Name a file, not the whole folder or anything in .git."));
        }
        args.push(named.display());
    }
    let out = copy.ok(args, cancel).await?;
    Ok((out.stdout, out.cut))
}

/// Put the work's branch in the original repository as a new branch of the same name, and say the commit it is at. What is put there is
/// the history rebuilt by [`rewrite`]: the same commits, without what was in the copy on the way and is not in what was reviewed, so
/// test data never reaches the person's repository. `base` is the commit the copy started from. `expected_tip` is
/// the commit that was reviewed: if the branch has moved since, nothing is delivered. The original's own files, branches and settings
/// are not changed, and what is checked out stays. A branch that is already there is replaced only when it is still at
/// `delivered_before`, the commit an earlier delivery put there, the new commit comes after it and no working tree has it checked
/// out: it is moved forward, and nothing on it is lost.
pub async fn deliver(
    source: &Path,
    dir: &Path,
    branch: &str,
    base: &str,
    expected_tip: &str,
    delivered_before: Option<&str>,
    cancel: &CancellationToken,
) -> Result<String, ToolError> {
    plain_name("branch", branch)?;
    plain_commit(base)?;
    plain_commit(expected_tip)?;
    if let Some(before) = delivered_before {
        plain_commit(before)?;
    }
    let copy = open_copy(dir, cancel).await?;
    let own = format!("refs/heads/{branch}");
    let tip = copy
        .ok(["rev-parse", "--verify", "-q", own.as_str()], cancel)
        .await
        .map_err(|_| failed(format!("The copy has no branch called {branch}.")))?
        .stdout
        .trim()
        .to_string();
    if tip != expected_tip {
        return Err(failed(
            "The branch of the copy has changed since it was looked at, so it was not delivered. Look at it again.",
        ));
    }
    let reviewed = tip;
    let tip = rewrite(&copy, base, &reviewed, delivered_before, cancel).await?;
    // Only this ref is fetched, so nothing but what it reaches leaves the copy.
    let outgoing = format!("refs/ranzip/deliver/{branch}");
    copy.ok(["update-ref", outgoing.as_str(), tip.as_str()], cancel).await?;
    let original = Repo::open(Some(source), cancel).await?;
    let taken = || {
        failed(format!(
            "The repository already has a branch called {branch}. Give the work another name, or remove that branch."
        ))
    };
    // A name that only stands for another branch would move that one.
    if original.run(["symbolic-ref", "-q", own.as_str()], None, cancel, LOCAL_TIMEOUT).await?.ok {
        return Err(taken());
    }
    let there = original.run(["rev-parse", "--verify", "-q", own.as_str()], None, cancel, LOCAL_TIMEOUT).await?;
    let onward = if there.ok {
        let at = there.stdout.trim();
        match delivered_before {
            // It is there already: nothing moves, whether no file changed since or the record of a delivery was not written.
            Some(_) if at == tip => return Ok(tip),
            Some(before) if before == at => Some(at.to_string()),
            _ => return Err(taken()),
        }
    } else {
        None
    };
    let from = text(&std::fs::canonicalize(dir).map_err(|e| failed(format!("The copy cannot be used: {e}")))?)?;
    // Fetched into a ref of Ranzip's own with every object checked, then made the branch only if there is none: two things that would
    // meet in between (the person making the same branch) cannot be overwritten.
    let incoming = format!("refs/ranzip/incoming/{branch}");
    let refspec = format!("+{outgoing}:{incoming}");
    let fetched = original
        .run(
            [
                "-c",
                "transfer.fsckObjects=true",
                "-c",
                "fetch.fsckObjects=true",
                "fetch",
                "--quiet",
                "--no-tags",
                "--no-write-fetch-head",
                "--no-recurse-submodules",
                "--atomic",
                "--",
                from.as_str(),
                refspec.as_str(),
            ],
            None,
            cancel,
            BIG_TIMEOUT,
        )
        .await?;
    let result = async {
        if !fetched.ok {
            return Err(failed(format!("The branch could not be put in the repository: {}", fetched.stderr)));
        }
        let got = original.ok(["rev-parse", "--verify", "-q", incoming.as_str()], cancel).await?;
        if got.stdout.trim() != tip {
            return Err(failed("The branch that arrived is not the one of the copy."));
        }
        let Some(old) = &onward else {
            // Made only if there is none: if the person made it meanwhile, git refuses.
            let none = "0".repeat(tip.len());
            let made = original
                .run(["update-ref", "--no-deref", own.as_str(), tip.as_str(), none.as_str()], None, cancel, LOCAL_TIMEOUT)
                .await?;
            if made.ok {
                return Ok(());
            }
            return Err(failed(format!("The branch could not be made in the repository: {}", made.stderr)));
        };
        let after =
            original.run(["merge-base", "--is-ancestor", old.as_str(), tip.as_str()], None, cancel, LOCAL_TIMEOUT);
        if !after.await?.ok {
            return Err(taken());
        }
        // Looked at last, after the slow part. A list that cannot be read, or not whole, is taken as naming it.
        let trees = original.run(["worktree", "list", "--porcelain"], None, cancel, LOCAL_TIMEOUT).await?;
        if !trees.ok || trees.cut || trees.stdout.lines().any(|line| line.strip_prefix("branch ") == Some(own.as_str())) {
            return Err(failed(format!(
                "The branch {branch} is checked out in your repository. Switch to another branch first, then deliver again."
            )));
        }
        // A fetch of the repository from itself that is not forced is how git moves a branch only forward, and only one that no
        // working tree has checked out, is rebasing or is bisecting.
        let here = text(&std::fs::canonicalize(source).map_err(|e| failed(format!("The repository cannot be used: {e}")))?)?;
        let onto = format!("{incoming}:{own}");
        let moved = original
            .run(
                [
                    "fetch",
                    "--quiet",
                    "--no-tags",
                    "--no-write-fetch-head",
                    "--no-recurse-submodules",
                    "--",
                    here.as_str(),
                    onto.as_str(),
                ],
                None,
                cancel,
                BIG_TIMEOUT,
            )
            .await?;
        if moved.ok {
            Ok(())
        } else {
            Err(failed(format!("The branch could not be moved in the repository: {}", moved.stderr)))
        }
    }
    .await;
    // Whatever came of it, Ranzip's own ref goes.
    let _ = original.run(["update-ref", "-d", incoming.as_str()], None, cancel, LOCAL_TIMEOUT).await;
    result?;
    Ok(tip)
}

/// How much of a file is looked into for accounts.
const MAX_LOOKED_AT: usize = 2 * 1024 * 1024;

/// The most of a listing of files a rewrite reads; more is refused, since a list cut short would leave files unfiltered.
const MAX_LISTING: usize = 8 * 1024 * 1024;

/// Extensions of files that hold data and not code. Only their final version is ever delivered: a version on the way may hold the
/// records and accounts a team made while it tried the system.
const DATA_EXTENSIONS: [&str; 11] =
    ["json", "jsonl", "ndjson", "csv", "tsv", "yaml", "yml", "sql", "db", "sqlite", "sqlite3"];

/// Whether the file at `path` is one that holds data, by its name. A binary file is taken as data whatever its name.
pub fn is_data_file(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    name.rsplit_once('.').is_some_and(|(_, ext)| DATA_EXTENSIONS.iter().any(|d| ext.eq_ignore_ascii_case(d)))
}

async fn listing<I, S>(copy: &Repo, args: I, cancel: &CancellationToken) -> Result<String, ToolError>
where
    I: IntoIterator<Item = S>,
    S: AsRef<std::ffi::OsStr>,
{
    let out = copy.run_with(args, None, &[], MAX_LISTING, cancel, LOCAL_TIMEOUT).await?;
    if !out.ok {
        return Err(failed(format!("Git said: {}", out.stderr)));
    }
    if out.cut {
        return Err(failed("The work changed too many files to prepare its history, so nothing was delivered."));
    }
    Ok(out.stdout)
}

/// The paths of `listed` (the `-z` output of `diff-tree` or `ls-tree`) with the mode and object of each.
fn entries_of(listed: &str) -> std::collections::HashMap<String, String> {
    let mut found = std::collections::HashMap::new();
    for entry in listed.split('\0') {
        let Some((head, path)) = entry.split_once('\t') else { continue };
        let mut parts = head.split(' ');
        if let (Some(mode), Some(_kind), Some(object)) = (parts.next(), parts.next(), parts.next()) {
            found.insert(path.to_string(), format!("{mode} {object}"));
        }
    }
    found
}

/// Make, in the copy, the history that is delivered for `tip` and say its last commit. Each commit since what was delivered before (or
/// since `base`) is made again with the same message, author and date, holding:
///
/// - a file of the reviewed tree as that commit had it, or, for a data or binary file, as the reviewed tree has it;
/// - a file that is not in the reviewed tree only as `base` had it, so what was added on the way appears nowhere.
///
/// A commit the filtering leaves with no change is dropped. The last tree must be the reviewed one, or nothing is delivered. Commits that need no
/// filtering come out identical, and the same input always gives the same commits.
async fn rewrite(
    copy: &Repo,
    base: &str,
    tip: &str,
    delivered_before: Option<&str>,
    cancel: &CancellationToken,
) -> Result<String, ToolError> {
    // What was delivered before stays as it is; the new commits go on from it, from the commit of the copy it was made of.
    let (mut parent, from) = match delivered_before {
        Some(before) => {
            let made_of = format!("refs/ranzip/delivered/{before}^{{commit}}");
            let found =
                copy.run(["rev-parse", "--verify", "-q", made_of.as_str()], None, cancel, LOCAL_TIMEOUT).await?;
            // A delivery made before histories were rebuilt put a commit of the copy itself there.
            let from = if found.ok { found.stdout.trim().to_string() } else { before.to_string() };
            let ancestor =
                copy.run(["merge-base", "--is-ancestor", from.as_str(), tip], None, cancel, LOCAL_TIMEOUT).await?;
            if ancestor.ok { (before.to_string(), from) } else { (base.to_string(), base.to_string()) }
        }
        None => (base.to_string(), base.to_string()),
    };
    let range = format!("{from}..{tip}");
    let commits = listing(copy, ["rev-list", "--reverse", "--first-parent", range.as_str()], cancel).await?;
    let wanted_tree = copy.ok(["rev-parse", &format!("{tip}^{{tree}}")], cancel).await?.stdout.trim().to_string();
    // Given to git, which does not take the form Windows canonicalises a path to.
    let index = for_git(copy.root()).join(".git").join("ranzip-delivery-index");
    for commit in commits.lines() {
        let status =
            listing(copy, ["diff-tree", "-r", "-z", "--no-renames", "--no-commit-id", commit, tip], cancel).await?;
        let numbers = listing(
            copy,
            ["diff-tree", "-r", "-z", "--no-renames", "--no-commit-id", "--numstat", commit, tip],
            cancel,
        )
        .await?;
        let binary: std::collections::HashSet<&str> =
            numbers.split('\0').filter_map(|e| e.strip_prefix("-\t-\t")).collect();
        // What to change in this commit's tree: `None` asks for the version of `base`.
        let mut changes: Vec<(String, Option<String>)> = Vec::new();
        let mut fields = status.split('\0');
        while let (Some(head), Some(path)) = (fields.next(), fields.next()) {
            let parts: Vec<&str> = head.trim_start_matches(':').split(' ').collect();
            let [_, mode_in_tip, _, object_in_tip, kind] = parts[..] else {
                return Err(failed("Git listed a change Ranzip cannot read, so nothing was delivered."));
            };
            match kind {
                // Not in this commit: nothing of it to filter.
                "A" => {}
                "D" => changes.push((path.to_string(), None)),
                _ if is_data_file(path) || binary.contains(path) => {
                    changes.push((path.to_string(), Some(format!("{mode_in_tip} {object_in_tip}"))));
                }
                _ => {}
            }
        }
        let gone: Vec<&str> = changes.iter().filter(|(_, to)| to.is_none()).map(|(p, _)| p.as_str()).collect();
        let at_base = if gone.is_empty() {
            std::collections::HashMap::new()
        } else {
            let mut args = vec!["ls-tree", "-r", "-z", "--full-tree", base, "--"];
            args.extend(gone);
            entries_of(&listing(copy, args, cancel).await?)
        };
        let envs: [(&str, &std::ffi::OsStr); 1] = [("GIT_INDEX_FILE", index.as_os_str())];
        let in_index = async |args: &[&str], input: Option<&str>| {
            let out = copy.run_with(args, input, &envs, MAX_LISTING, cancel, LOCAL_TIMEOUT).await?;
            if out.ok { Ok(out.stdout) } else { Err(failed(format!("Git said: {}", out.stderr))) }
        };
        in_index(&["read-tree", commit], None).await?;
        if !changes.is_empty() {
            let zero = "0".repeat(tip.len());
            let lines: String = changes
                .into_iter()
                .map(|(path, to)| {
                    let entry = to.or_else(|| at_base.get(&path).cloned()).unwrap_or_else(|| format!("0 {zero}"));
                    format!("{entry}\t{path}\0")
                })
                .collect();
            in_index(&["update-index", "-z", "--index-info"], Some(&lines)).await?;
        }
        let tree = in_index(&["write-tree"], None).await?.trim().to_string();
        // Dropped only when the filtering left it with nothing: a commit that changed nothing as it was stays.
        if tree == copy.ok(["rev-parse", &format!("{parent}^{{tree}}")], cancel).await?.stdout.trim() {
            let trees = [format!("{commit}^{{tree}}"), format!("{commit}^^{{tree}}")];
            let out = copy.ok(["rev-parse", &trees[0], &trees[1]], cancel).await?.stdout;
            let mut lines = out.lines();
            if lines.next() != lines.next() {
                continue;
            }
        }
        parent = commit_like(copy, commit, &tree, &parent, cancel).await?;
    }
    let _ = std::fs::remove_file(&index);
    if copy.ok(["rev-parse", &format!("{parent}^{{tree}}")], cancel).await?.stdout.trim() != wanted_tree {
        return Err(failed(
            "The history could not be prepared without changing what was looked at, so nothing was delivered.",
        ));
    }
    copy.ok(["update-ref", &format!("refs/ranzip/delivered/{parent}"), tip], cancel).await?;
    Ok(parent)
}

/// A commit with `tree` on `parent`, with the message, author and committer of `original`.
async fn commit_like(
    copy: &Repo,
    original: &str,
    tree: &str,
    parent: &str,
    cancel: &CancellationToken,
) -> Result<String, ToolError> {
    let format = "--format=%an%x00%ae%x00%ad%x00%cn%x00%ce%x00%cd%x00%B";
    let said = listing(copy, ["log", "-1", "--date=raw", format, original], cancel).await?;
    let parts: Vec<&str> = said.splitn(7, '\0').collect();
    let [author, email, date, committer, committer_email, committed, message] = parts[..] else {
        return Err(failed("A commit of the copy could not be read."));
    };
    let envs: [(&str, &std::ffi::OsStr); 6] = [
        ("GIT_AUTHOR_NAME", author.as_ref()),
        ("GIT_AUTHOR_EMAIL", email.as_ref()),
        ("GIT_AUTHOR_DATE", date.as_ref()),
        ("GIT_COMMITTER_NAME", committer.as_ref()),
        ("GIT_COMMITTER_EMAIL", committer_email.as_ref()),
        ("GIT_COMMITTER_DATE", committed.as_ref()),
    ];
    // `log` ends what it prints with a newline of its own.
    let message = message.strip_suffix('\n').unwrap_or(message);
    let made = copy
        .run_with(
            ["-c", "commit.gpgsign=false", "commit-tree", tree, "-p", parent],
            Some(message),
            &envs,
            MAX_LISTING,
            cancel,
            LOCAL_TIMEOUT,
        )
        .await?;
    if !made.ok {
        return Err(failed(format!("Git did not commit: {}", made.stderr)));
    }
    Ok(made.stdout.trim().to_string())
}

/// Take back what [`deliver`] did: remove the branch it put in the original repository, and only that. The branch is removed only if it
/// is still at `expected_tip`, the commit that was delivered, and only in one step that checks it (a branch the person went on from, or
/// that moved while this runs, is never removed), and never the branch that is checked out. The original's files and every other branch
/// are not touched. Whether it removed the branch is the answer: a branch that is not there (the person removed it) is `false`, and is
/// not a failure.
pub async fn undeliver(
    source: &Path,
    branch: &str,
    expected_tip: &str,
    cancel: &CancellationToken,
) -> Result<bool, ToolError> {
    plain_name("branch", branch)?;
    plain_commit(expected_tip)?;
    let own = format!("refs/heads/{branch}");
    let original = Repo::open(Some(source), cancel).await?;
    let now = original.run(["rev-parse", "--verify", "-q", own.as_str()], None, cancel, LOCAL_TIMEOUT).await?;
    if !now.ok {
        return Ok(false);
    }
    let linked = original.run(["symbolic-ref", "-q", own.as_str()], None, cancel, LOCAL_TIMEOUT).await?;
    if linked.ok || now.stdout.trim() != expected_tip {
        return Err(failed(format!(
            "The branch {branch} has moved since it was delivered, so it was not removed. It holds work that is not Ranzip's: remove it yourself if you do not need it."
        )));
    }
    let head = original.run(["symbolic-ref", "-q", "HEAD"], None, cancel, LOCAL_TIMEOUT).await?;
    if head.ok && head.stdout.trim() == own {
        return Err(failed(format!(
            "You are on the branch {branch}. Switch to another branch first, then take it back."
        )));
    }
    // A branch that another working tree of the repository has checked out is in use there: it is not removed from under it.
    let trees = original.run(["worktree", "list", "--porcelain"], None, cancel, LOCAL_TIMEOUT).await?;
    if !trees.ok || trees.cut || trees.stdout.lines().any(|line| line.strip_prefix("branch ") == Some(own.as_str())) {
        return Err(failed(format!(
            "The branch {branch} is checked out in another working tree of your repository. Switch it to another branch first, then take it back."
        )));
    }
    // Deleting with the commit it must still be at: if it moved between the look and now, git refuses and nothing is lost.
    let gone = original
        .run(["update-ref", "--no-deref", "-d", own.as_str(), expected_tip], None, cancel, LOCAL_TIMEOUT)
        .await?;
    if gone.ok { Ok(true) } else { Err(failed(format!("The branch could not be removed: {}", gone.stderr))) }
}

/// Remove a copy. `parent` is the folder all copies are made in: nothing else is removed, and what is not a copy is refused. Whatever
/// was running in the copy has been stopped by then.
pub fn remove_copy(dir: &Path, parent: &Path) -> Result<(), ToolError> {
    let (dir, parent) = (
        std::fs::canonicalize(dir).map_err(|e| failed(format!("The copy cannot be found: {e}")))?,
        std::fs::canonicalize(parent).map_err(|e| failed(format!("The folder of the copies cannot be found: {e}")))?,
    );
    if dir == parent
        || !dir.starts_with(&parent)
        || !std::fs::symlink_metadata(dir.join(".git")).is_ok_and(|m| m.is_dir())
    {
        return Err(failed("That folder is not a copy made by Ranzip, so it is not removed."));
    }
    if std::fs::remove_dir_all(&dir).is_ok() {
        return Ok(());
    }
    // Git keeps its objects read-only, and Windows will not remove those until they are not; a program may also have taken the right to
    // enter a folder away.
    make_writable(&dir);
    std::fs::remove_dir_all(&dir).map_err(|e| failed(format!("The copy could not be removed: {e}")))
}

/// Give back to the owner the right to read, write and enter what is under `dir` (and `dir` itself). Links are not followed.
fn make_writable(dir: &Path) {
    allow_owner(dir);
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(Result::ok) {
        let path = entry.path();
        let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
        if meta.file_type().is_symlink() {
            continue;
        }
        allow_owner(&path);
        if meta.is_dir() {
            make_writable(&path);
        }
    }
}

#[cfg(unix)]
fn allow_owner(path: &Path) {
    use std::os::unix::fs::PermissionsExt;
    let Ok(meta) = std::fs::symlink_metadata(path) else { return };
    if meta.file_type().is_symlink() {
        return;
    }
    let wanted = meta.permissions().mode() | if meta.is_dir() { 0o700 } else { 0o600 };
    let _ = std::fs::set_permissions(path, std::fs::Permissions::from_mode(wanted));
}

#[cfg(not(unix))]
fn allow_owner(path: &Path) {
    if let Ok(meta) = std::fs::symlink_metadata(path) {
        let mut permissions = meta.permissions();
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        let _ = std::fs::set_permissions(path, permissions);
    }
}

/// How many bytes the files under `dir` hold, counted up to `stop_after` (a larger folder answers with a number above it). Links are
/// not followed.
pub fn size_of(dir: &Path, stop_after: u64) -> u64 {
    let mut total = 0u64;
    let mut pending = vec![dir.to_path_buf()];
    while let Some(folder) = pending.pop() {
        let Ok(entries) = std::fs::read_dir(&folder) else { continue };
        for entry in entries.filter_map(Result::ok) {
            let Ok(meta) = entry.metadata() else { continue };
            let kind = meta.file_type();
            if kind.is_symlink() {
                continue;
            }
            if kind.is_dir() {
                pending.push(entry.path());
            } else {
                total += meta.len();
                if total > stop_after {
                    return total;
                }
            }
        }
    }
    total
}
