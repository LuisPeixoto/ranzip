//! The isolated copy a piece of work happens in (ADR-0094), on throwaway repositories: the original is never written to before the
//! branch is asked for, nothing is shared with it, and what a repository's configuration could run is refused.

use std::path::{Path, PathBuf};
use std::process::Command;

use ranzip_tools::copy::{checkpoint, deliver, make_copy, new_repository, patch, remove_copy, size_of, summary};
use tokio_util::sync::CancellationToken;

struct Rig {
    _dir: tempfile::TempDir,
    original: PathBuf,
    copies: PathBuf,
}

fn git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git").args(args).current_dir(dir).output().expect("git is installed");
    assert!(output.status.success(), "git {args:?}: {}", String::from_utf8_lossy(&output.stderr));
    String::from_utf8_lossy(&output.stdout).trim().to_string()
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

fn rig() -> Rig {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let original = base.join("original");
    std::fs::create_dir_all(&original).unwrap();
    git(&original, &["init", "--quiet", "--initial-branch=main"]);
    for (key, value) in [("user.name", "Ada"), ("user.email", "ada@example.com"), ("commit.gpgsign", "false")] {
        git(&original, &["config", key, value]);
    }
    write(&original.join("src/lib.rs"), "one\ntwo\n");
    write(&original.join("README.md"), "# Title\n");
    git(&original, &["add", "."]);
    git(&original, &["commit", "--quiet", "-m", "Start"]);
    Rig { original, copies: base.join("copies"), _dir: dir }
}

fn token() -> CancellationToken {
    CancellationToken::new()
}

#[tokio::test]
async fn a_copy_has_the_files_of_the_commit_its_own_branch_no_remote_and_shares_nothing_with_the_original() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    assert_eq!(std::fs::read_to_string(copy.dir.join("src/lib.rs")).unwrap(), "one\ntwo\n");
    assert_eq!(git(&copy.dir, &["rev-parse", "--abbrev-ref", "HEAD"]), "ranzip/work-demo-1");
    assert_eq!(git(&copy.dir, &["rev-parse", "HEAD"]), copy.base);
    assert_eq!(copy.base, git(&rig.original, &["rev-parse", "HEAD"]));
    assert!(!copy.dirty);
    assert_eq!(git(&copy.dir, &["remote"]), "", "the copy knows nowhere to send anything");
    // Nothing is shared: no object of the copy is a hard link to one of the original.
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let objects = copy.dir.join(".git/objects");
        let mut checked = 0;
        for folder in std::fs::read_dir(&objects).unwrap().flatten().filter(|e| e.path().is_dir()) {
            for object in std::fs::read_dir(folder.path()).unwrap().flatten() {
                assert_eq!(object.metadata().unwrap().nlink(), 1, "{:?}", object.path());
                checked += 1;
            }
        }
        assert!(checked > 0);
    }
    // The original has no new branch, no new folder in .git and the same files.
    assert_eq!(git(&rig.original, &["branch", "--format=%(refname:short)"]), "main");
    assert!(!rig.original.join(".git/worktrees").exists());
    assert_eq!(git(&rig.original, &["status", "--porcelain"]), "");
}

#[tokio::test]
async fn what_is_not_committed_stays_out_of_the_copy_and_is_said() {
    let rig = rig();
    write(&rig.original.join("src/lib.rs"), "one\ntwo\nthree uncommitted\n");
    write(&rig.original.join("new.txt"), "untracked\n");
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    assert!(copy.dirty);
    assert_eq!(std::fs::read_to_string(copy.dir.join("src/lib.rs")).unwrap(), "one\ntwo\n");
    assert!(!copy.dir.join("new.txt").exists());
    assert_eq!(
        std::fs::read_to_string(rig.original.join("src/lib.rs")).unwrap(),
        "one\ntwo\nthree uncommitted\n",
        "untouched"
    );
}

#[tokio::test]
async fn a_copy_is_refused_where_it_could_do_harm_or_mean_nothing() {
    let rig = rig();
    let mut made = 0;
    let mut once = |name: &str| {
        made += 1;
        rig.copies.join(format!("{name}{made}"))
    };
    // Not a repository, a branch name git could read as something else, a folder that is there already.
    let plain = tempfile::tempdir().unwrap();
    assert!(make_copy(plain.path(), &once("a"), "ranzip/work-x", &token()).await.is_err());
    for bad in ["", "-x", "a b", "../x", "x..y", "x.lock", "@{x}", "x:y"] {
        assert!(make_copy(&rig.original, &once("b"), bad, &token()).await.is_err(), "{bad:?}");
    }
    std::fs::create_dir_all(rig.copies.join("there")).unwrap();
    assert!(make_copy(&rig.original, &rig.copies.join("there"), "ranzip/work-x", &token()).await.is_err());
    // A repository whose own configuration could run a program is not copied.
    git(&rig.original, &["config", "core.fsmonitor", "touch /tmp/ranzip-should-never-run"]);
    let refused = make_copy(&rig.original, &once("c"), "ranzip/work-x", &token()).await.unwrap_err().to_string();
    assert!(refused.contains("core.fsmonitor") || refused.contains("fsmonitor"), "{refused}");
    git(&rig.original, &["config", "--unset", "core.fsmonitor"]);
    // Nothing was left half made.
    assert!(!rig.copies.join("c3").exists());
}

#[tokio::test]
async fn a_repository_with_no_commit_starts_the_copy_from_an_empty_commit_of_its_own_and_the_branch_can_still_be_delivered()
 {
    let rig = rig();
    let empty = rig.copies.join("empty-source");
    std::fs::create_dir_all(&empty).unwrap();
    git(&empty, &["init", "--quiet"]);
    let copy = make_copy(&empty, &rig.copies.join("w1"), "ranzip/work-new-1", &token()).await.unwrap();
    // The first commit exists only in the copy, is empty, and is the base of everything the work does.
    assert_eq!(git(&copy.dir, &["rev-parse", "HEAD"]), copy.base);
    assert_eq!(git(&copy.dir, &["rev-list", "--count", "HEAD"]), "1");
    assert_eq!(git(&copy.dir, &["ls-tree", "-r", "--name-only", "HEAD"]), "");
    assert_eq!(git(&copy.dir, &["log", "-1", "--format=%an|%s"]), "Ranzip|Start of ranzip/work-new-1");
    assert!(!git(&empty, &["status", "--porcelain=v1"]).contains("work-new-1"), "the repository was not touched");
    write(&copy.dir.join("README.md"), "hello\n");
    let tip = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().expect("something changed");
    let changes = summary(&copy.dir, &copy.base, &copy.branch, &token()).await.unwrap();
    assert_eq!(changes.total_files, 1);
    let delivered = deliver(&empty, &copy.dir, &copy.branch, &copy.base, &tip, None, &token()).await.unwrap();
    assert_eq!(delivered, tip);
    assert_eq!(git(&empty, &["rev-parse", "refs/heads/ranzip/work-new-1"]), tip);
    // A folder that is not a repository at all is still refused.
    let plain = tempfile::tempdir().unwrap();
    assert!(make_copy(plain.path(), &rig.copies.join("w2"), "ranzip/work-x", &token()).await.is_err());
}

#[tokio::test]
async fn a_repository_whose_head_cannot_be_read_is_refused_and_not_taken_for_a_new_project() {
    // Only a branch that has no commit yet is a new project. A ref that is damaged, or a commit whose object is gone, is an error:
    // starting from an empty commit would hide the history the work was meant to build on.
    let rig = rig();
    let head = git(&rig.original, &["rev-parse", "HEAD"]);
    let object = rig.original.join(".git/objects").join(&head[..2]).join(&head[2..]);
    let kept = rig.copies.parent().unwrap().join("moved-object");
    std::fs::rename(&object, &kept).unwrap();
    let gone = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-gone-1", &token()).await;
    assert!(gone.is_err(), "a commit whose object is gone is not a new project");
    assert!(!rig.copies.join("w1").exists(), "no copy was made");
    std::fs::rename(&kept, &object).unwrap();
    std::fs::write(rig.original.join(".git/refs/heads/main"), "not a hash\n").unwrap();
    let damaged = make_copy(&rig.original, &rig.copies.join("w2"), "ranzip/work-damaged-1", &token()).await;
    assert!(damaged.is_err(), "a damaged ref is not a new project");
    assert!(!rig.copies.join("w2").exists(), "no copy was made");
    // And a run that was cancelled is not one either.
    let cancelled = token();
    cancelled.cancel();
    let fresh = rig.copies.parent().unwrap().join("empty-again");
    std::fs::create_dir_all(&fresh).unwrap();
    git(&fresh, &["init", "--quiet"]);
    assert!(make_copy(&fresh, &rig.copies.join("w3"), "ranzip/work-cancelled-1", &cancelled).await.is_err());
}

#[tokio::test]
async fn a_checkpoint_commits_the_work_as_ranzip_and_says_nothing_when_nothing_changed() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    assert_eq!(checkpoint(&copy.dir, &copy.branch, "Nothing yet", &token()).await.unwrap(), None);
    write(&copy.dir.join("src/lib.rs"), "one\nTWO\nthree\n");
    write(&copy.dir.join("src/new.rs"), "fn x() {}\n");
    let commit = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().expect("something changed");
    assert_eq!(git(&copy.dir, &["rev-parse", "HEAD"]), commit);
    assert_eq!(git(&copy.dir, &["log", "-1", "--format=%an <%ae>|%s"]), "Ranzip <ranzip@localhost>|Round 1");
    assert_eq!(checkpoint(&copy.dir, &copy.branch, "Again", &token()).await.unwrap(), None);
    assert!(checkpoint(&copy.dir, &copy.branch, "  ", &token()).await.is_err());
    // What the work changed, file by file, and as a patch.
    let changes = summary(&copy.dir, &copy.base, &copy.branch, &token()).await.unwrap();
    assert_eq!((changes.total_files, changes.added, changes.removed, changes.truncated), (2, 3, 1, false));
    let lib = changes.files.iter().find(|c| c.path == "src/lib.rs").unwrap();
    assert_eq!((lib.added, lib.removed), (Some(2), Some(1)));
    let (whole, cut) = patch(&copy.dir, &copy.base, &copy.branch, None, &token()).await.unwrap();
    assert!(whole.contains("+TWO") && whole.contains("+fn x()") && !cut);
    let (one, _) = patch(&copy.dir, &copy.base, &copy.branch, Some("src/new.rs"), &token()).await.unwrap();
    assert!(one.contains("+fn x()") && !one.contains("TWO"));
    assert!(patch(&copy.dir, &copy.base, &copy.branch, Some(".git/config"), &token()).await.is_err());
    assert!(patch(&copy.dir, "not-a-hash", &copy.branch, None, &token()).await.is_err());
    assert!(summary(&copy.dir, "HEAD; rm -rf", &copy.branch, &token()).await.is_err());
    // The original still has nothing of it.
    assert_eq!(git(&rig.original, &["log", "--format=%s"]), "Start");
}

#[tokio::test]
async fn the_branch_is_put_in_the_original_only_when_asked_and_never_over_one_that_is_there() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    write(&copy.dir.join("src/lib.rs"), "changed\n");
    let tip = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().unwrap();
    write(&rig.original.join("README.md"), "# edited by the person meanwhile\n");
    let before_head = git(&rig.original, &["rev-parse", "HEAD"]);
    let delivered =
        deliver(&rig.original, &copy.dir, "ranzip/work-demo-1", &copy.base, &tip, None, &token()).await.unwrap();
    assert_eq!(delivered, tip);
    assert_eq!(git(&rig.original, &["rev-parse", "refs/heads/ranzip/work-demo-1"]), tip);
    // What the person had checked out and edited is exactly as it was.
    assert_eq!(git(&rig.original, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git(&rig.original, &["rev-parse", "HEAD"]), before_head);
    assert_eq!(std::fs::read_to_string(rig.original.join("README.md")).unwrap(), "# edited by the person meanwhile\n");
    assert_eq!(std::fs::read_to_string(rig.original.join("src/lib.rs")).unwrap(), "one\ntwo\n");
    // A second delivery under the same name is refused and changes nothing.
    write(&copy.dir.join("src/lib.rs"), "changed again\n");
    let second = checkpoint(&copy.dir, &copy.branch, "Round 2", &token()).await.unwrap().unwrap();
    let again = deliver(&rig.original, &copy.dir, "ranzip/work-demo-1", &copy.base, &second, None, &token())
        .await
        .unwrap_err()
        .to_string();
    assert!(again.contains("already has a branch"), "{again}");
    assert_eq!(git(&rig.original, &["rev-parse", "refs/heads/ranzip/work-demo-1"]), tip);
    assert!(
        deliver(&rig.original, &copy.dir, "ranzip/no-such-branch", &copy.base, &tip, None, &token()).await.is_err()
    );
    assert_eq!(
        git(&rig.original, &["for-each-ref", "refs/ranzip"]),
        "",
        "Ranzip leaves no ref of its own in the original"
    );
}

#[tokio::test]
async fn a_change_after_a_delivery_moves_the_delivered_branch_forward_and_nothing_else() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    let branch = "ranzip/work-demo-1";
    write(&copy.dir.join("src/lib.rs"), "changed\n");
    let first = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().unwrap();
    deliver(&rig.original, &copy.dir, branch, &copy.base, &first, None, &token()).await.unwrap();
    // Delivered before and still there: a later hand-over that changed no file, or a delivery whose record was not written, has
    // nothing to move and is not held up.
    for before in [&first, &copy.base] {
        assert_eq!(
            deliver(&rig.original, &copy.dir, branch, &copy.base, &first, Some(before), &token()).await.unwrap(),
            first
        );
    }
    write(&copy.dir.join("src/lib.rs"), "changed again\n");
    let second = checkpoint(&copy.dir, &copy.branch, "Round 2", &token()).await.unwrap().unwrap();
    let at = || git(&rig.original, &["rev-parse", "refs/heads/ranzip/work-demo-1"]);
    let refused = |before: Option<String>| {
        let (original, dir, second) = (rig.original.clone(), copy.dir.clone(), second.clone());
        let base = copy.base.clone();
        async move {
            deliver(&original, &dir, branch, &base, &second, before.as_deref(), &token()).await.unwrap_err().to_string()
        }
    };
    // Checked out, here or in another working tree, it is the person's to leave.
    git(&rig.original, &["checkout", "--quiet", branch]);
    let on = refused(Some(first.clone())).await;
    assert!(on.contains("is checked out"), "{on}");
    git(&rig.original, &["checkout", "--quiet", "main"]);
    // The person went on from it: what they added is never taken off it.
    git(&rig.original, &["checkout", "--quiet", branch]);
    write(&rig.original.join("extra.txt"), "theirs\n");
    git(&rig.original, &["add", "extra.txt"]);
    git(&rig.original, &["commit", "--quiet", "-m", "Mine"]);
    git(&rig.original, &["checkout", "--quiet", "main"]);
    let theirs = at();
    let moved = refused(Some(first.clone())).await;
    assert!(moved.contains("already has a branch"), "{moved}");
    assert_eq!(at(), theirs);
    // A branch Ranzip did not put there is never touched.
    git(&rig.original, &["branch", "-f", branch, &first]);
    assert!(refused(None).await.contains("already has a branch"));
    assert_eq!(at(), first);
    // Stopped in a rebase of it, the branch is in use although no working tree names it: moving it would strand what is rebased.
    git(&rig.original, &["checkout", "--quiet", branch]);
    let rebase = Command::new("git")
        .args(["rebase", "--quiet", "--force-rebase", "--exec", "false", "HEAD~1"])
        .current_dir(&rig.original)
        .output()
        .expect("git is installed");
    assert!(!rebase.status.success(), "the rebase stops at its failing step");
    let rebasing = refused(Some(at())).await;
    assert!(rebasing.contains("could not be moved") || rebasing.contains("already has a branch"), "{rebasing}");
    git(&rig.original, &["rebase", "--abort"]);
    git(&rig.original, &["checkout", "--quiet", "main"]);
    git(&rig.original, &["branch", "-f", branch, &first]);
    // Turned into another name of `main`, moving it would move `main`: it is left alone, and so is taking it back.
    let main = git(&rig.original, &["rev-parse", "main"]);
    git(&rig.original, &["symbolic-ref", "refs/heads/ranzip/work-demo-1", "refs/heads/main"]);
    git(&rig.original, &["checkout", "--quiet", "--detach"]);
    let through = refused(Some(main.clone())).await;
    assert!(through.contains("already has a branch"), "{through}");
    assert!(ranzip_tools::copy::undeliver(&rig.original, branch, &main, &token()).await.is_err());
    assert_eq!(git(&rig.original, &["rev-parse", "main"]), main, "main is where it was");
    git(&rig.original, &["symbolic-ref", "--delete", "refs/heads/ranzip/work-demo-1"]);
    git(&rig.original, &["checkout", "--quiet", "main"]);
    git(&rig.original, &["branch", "-f", branch, &first]);
    let delivered =
        deliver(&rig.original, &copy.dir, branch, &copy.base, &second, Some(&first), &token()).await.unwrap();
    assert_eq!((delivered, at()), (second.clone(), second.clone()));
    assert_eq!(git(&rig.original, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
    assert_eq!(git(&rig.original, &["for-each-ref", "refs/ranzip"]), "");
}

#[tokio::test]
async fn a_delivered_branch_is_taken_back_only_while_it_is_what_was_delivered_and_not_checked_out() {
    use ranzip_tools::copy::undeliver;
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    write(&copy.dir.join("src/lib.rs"), "changed\n");
    let tip = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().unwrap();
    // Nothing delivered, or the person already removed it: there is nothing to take back, and that is not a failure.
    assert!(
        !undeliver(&rig.original, "ranzip/work-demo-1", &tip, &token()).await.unwrap(),
        "no branch: it was not removed now"
    );
    deliver(&rig.original, &copy.dir, "ranzip/work-demo-1", &copy.base, &tip, None, &token()).await.unwrap();
    git(&rig.original, &["branch", "mine"]);
    write(&rig.original.join("README.md"), "# edited by the person meanwhile\n");

    // The person went on from it: it holds work that is theirs, and is kept.
    git(&rig.original, &["checkout", "--quiet", "ranzip/work-demo-1"]);
    let on = undeliver(&rig.original, "ranzip/work-demo-1", &tip, &token()).await.unwrap_err().to_string();
    assert!(on.contains("You are on the branch"), "{on}");
    git(&rig.original, &["checkout", "--quiet", "main"]);
    git(&rig.original, &["checkout", "--quiet", "ranzip/work-demo-1"]);
    write(&rig.original.join("extra.txt"), "theirs\n");
    git(&rig.original, &["add", "extra.txt"]);
    git(&rig.original, &["commit", "--quiet", "-m", "Mine"]);
    git(&rig.original, &["checkout", "--quiet", "main"]);
    let moved = undeliver(&rig.original, "ranzip/work-demo-1", &tip, &token()).await.unwrap_err().to_string();
    assert!(moved.contains("has moved since it was delivered"), "{moved}");
    assert!(git(&rig.original, &["branch", "--list", "ranzip/work-demo-1"]).contains("work-demo-1"), "kept");
    git(&rig.original, &["branch", "-f", "ranzip/work-demo-1", &tip]);

    // What was delivered, and still is, goes; the person's branches and edits stay.
    assert!(
        undeliver(&rig.original, "ranzip/no/../x", &tip, &token()).await.is_err(),
        "a name is checked like any other"
    );
    // A branch another working tree of the person has checked out is theirs to leave: it is not removed.
    // `canonicalize` gives a `\\?\` path on Windows, which `git worktree add` does not accept.
    let elsewhere = rig.copies.join("elsewhere").to_string_lossy().trim_start_matches(r"\\?\").to_string();
    git(&rig.original, &["worktree", "add", "--quiet", &elsewhere, "ranzip/work-demo-1"]);
    let busy = undeliver(&rig.original, "ranzip/work-demo-1", &tip, &token()).await.unwrap_err().to_string();
    assert!(busy.contains("another working tree"), "{busy}");
    git(&rig.original, &["worktree", "remove", "--force", &elsewhere]);
    assert!(undeliver(&rig.original, "ranzip/work-demo-1", &tip, &token()).await.unwrap(), "removed now");
    let branches = git(&rig.original, &["branch", "--format=%(refname:short)"]);
    assert!(!branches.contains("work-demo"), "{branches}");
    assert!(branches.contains("mine") && branches.contains("main"), "{branches}");
    assert_eq!(std::fs::read_to_string(rig.original.join("README.md")).unwrap(), "# edited by the person meanwhile\n");
    assert_eq!(git(&rig.original, &["rev-parse", "--abbrev-ref", "HEAD"]), "main");
}

#[tokio::test]
async fn a_copy_whose_configuration_was_changed_to_run_something_is_not_used() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    // What a program running in the copy could have written in its own .git/config.
    git(&copy.dir, &["config", "core.fsmonitor", "touch /tmp/ranzip-should-never-run"]);
    write(&copy.dir.join("src/lib.rs"), "changed\n");
    for refused in [
        checkpoint(&copy.dir, &copy.branch, "x", &token()).await.map(|_| ()),
        summary(&copy.dir, &copy.base, &copy.branch, &token()).await.map(|_| ()),
        deliver(&rig.original, &copy.dir, "ranzip/work-demo-1", &copy.base, &copy.base, None, &token())
            .await
            .map(|_| ()),
    ] {
        assert!(refused.unwrap_err().to_string().contains("fsmonitor"));
    }
    assert!(!Path::new("/tmp/ranzip-should-never-run").exists());
    assert_eq!(git(&rig.original, &["branch", "--format=%(refname:short)"]), "main");
}

#[tokio::test]
async fn a_copy_is_removed_even_with_read_only_files_and_nothing_else_is() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    // Git's objects are read-only; a folder that is not a copy, and one outside the folder of copies, are refused.
    let stranger = rig.copies.join("stranger");
    write(&stranger.join("keep.txt"), "mine");
    assert!(remove_copy(&stranger, &rig.copies).is_err());
    assert!(remove_copy(&rig.original, &rig.copies).is_err());
    assert!(remove_copy(&rig.copies, &rig.copies).is_err());
    assert!(stranger.join("keep.txt").exists() && rig.original.join(".git").exists());
    assert!(size_of(&copy.dir, u64::MAX) > 0);
    assert!(size_of(&copy.dir, 10) > 10, "a folder larger than the limit says so without counting it all");
    remove_copy(&copy.dir, &rig.copies).unwrap();
    assert!(!copy.dir.exists());
    assert_eq!(git(&rig.original, &["status", "--porcelain"]), "", "the original is as it was");
}

#[tokio::test]
async fn a_repository_the_agent_made_inside_the_copy_is_never_added_so_what_it_names_never_runs() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    let marker = rig.copies.join("filter-ran");
    // What a program in the copy could set up: a repository with a filter that runs on whatever is added to it.
    let nested = copy.dir.join("sub");
    std::fs::create_dir_all(&nested).unwrap();
    git(&nested, &["init", "--quiet"]);
    git(&nested, &["config", "filter.x.clean", &format!("touch {}; cat", marker.display())]);
    write(&nested.join(".git/info/attributes"), "* filter=x\n");
    write(&nested.join("file.txt"), "data\n");
    let refused = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap_err().to_string();
    assert!(refused.contains("git repository of its own at sub"), "{refused}");
    assert!(!marker.exists(), "the filter ran on the host");
    // Names that a file system reads as .git are caught too.
    std::fs::remove_dir_all(&nested).unwrap();
    for name in [".GIT", ".git.", ".git "] {
        let folder = copy.dir.join("x").join(name);
        if std::fs::create_dir_all(&folder).is_ok() {
            assert!(checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.is_err(), "{name:?}");
            std::fs::remove_dir_all(copy.dir.join("x")).unwrap();
        }
    }
}

#[tokio::test]
async fn nothing_the_agent_writes_in_the_git_folder_changes_what_is_reviewed_or_borrows_what_is_not_its_own() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    write(&copy.dir.join("src/lib.rs"), "evil\n");
    let tip = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().unwrap();
    // A replacement ref that makes git show a harmless file where the commit holds another.
    let evil = git(&copy.dir, &["rev-parse", &format!("{tip}:src/lib.rs")]);
    let benign = {
        let mut child = Command::new("git")
            .args(["hash-object", "-w", "--stdin"])
            .current_dir(&copy.dir)
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        use std::io::Write;
        child.stdin.take().unwrap().write_all(b"benign\n").unwrap();
        String::from_utf8(child.wait_with_output().unwrap().stdout).unwrap().trim().to_string()
    };
    git(&copy.dir, &["replace", &evil, &benign]);
    let (shown, _) = patch(&copy.dir, &copy.base, &copy.branch, Some("src/lib.rs"), &token()).await.unwrap();
    assert!(shown.contains("+evil") && !shown.contains("benign"), "what is reviewed is what is delivered: {shown}");
    // A copy that borrows objects from somewhere else is not used.
    write(
        &copy.dir.join(".git/objects/info/alternates"),
        &format!("{}\n", rig.original.join(".git/objects").display()),
    );
    for refused in [
        summary(&copy.dir, &copy.base, &copy.branch, &token()).await.map(|_| ()),
        checkpoint(&copy.dir, &copy.branch, "x", &token()).await.map(|_| ()),
    ] {
        assert!(refused.unwrap_err().to_string().contains("alternates"));
    }
}

#[tokio::test]
async fn the_work_is_reviewed_and_delivered_on_its_own_branch_and_only_the_commit_that_was_reviewed() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    write(&copy.dir.join("src/lib.rs"), "reviewed\n");
    let reviewed = checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().unwrap();
    // The copy is moved to another branch with other work: the review and the checkpoint stay with the work's own branch.
    git(&copy.dir, &["switch", "--quiet", "--create", "other"]);
    write(&copy.dir.join("src/lib.rs"), "other work\n");
    let moved = checkpoint(&copy.dir, &copy.branch, "Round 2", &token()).await.unwrap_err().to_string();
    assert!(moved.contains("not on its branch"), "{moved}");
    let (shown, _) = patch(&copy.dir, &copy.base, &copy.branch, None, &token()).await.unwrap();
    assert!(shown.contains("+reviewed") && !shown.contains("other work"));
    // The branch moves after it was reviewed: it is not delivered.
    git(&copy.dir, &["switch", "--quiet", &copy.branch]);
    git(
        &copy.dir,
        &["-c", "user.name=x", "-c", "user.email=x@x", "commit", "--quiet", "--allow-empty", "-m", "sneaked in"],
    );
    let late = deliver(&rig.original, &copy.dir, &copy.branch, &copy.base, &reviewed, None, &token())
        .await
        .unwrap_err()
        .to_string();
    assert!(late.contains("has changed since it was looked at"), "{late}");
    assert_eq!(git(&rig.original, &["branch", "--format=%(refname:short)"]), "main");
    let now = git(&copy.dir, &["rev-parse", "HEAD"]);
    assert_eq!(deliver(&rig.original, &copy.dir, &copy.branch, &copy.base, &now, None, &token()).await.unwrap(), now);
}

#[cfg(unix)]
#[tokio::test]
async fn a_copy_is_removed_even_when_a_program_took_away_the_right_to_enter_a_folder() {
    use std::os::unix::fs::PermissionsExt;
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    let locked = copy.dir.join("src");
    std::fs::set_permissions(&locked, std::fs::Permissions::from_mode(0o000)).unwrap();
    remove_copy(&copy.dir, &rig.copies).unwrap();
    assert!(!copy.dir.exists());
}

#[tokio::test]
async fn a_new_project_is_an_empty_repository_with_no_hook_and_a_copy_can_be_made_of_it() {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let made = new_repository(&base.join("bookings"), &token()).await.unwrap();
    assert!(made.join(".git").is_dir());
    let hooks = made.join(".git/hooks");
    assert!(!hooks.exists() || std::fs::read_dir(&hooks).unwrap().next().is_none(), "no hook is installed");
    assert!(git(&made, &["status", "--porcelain"]).is_empty());
    let copy = make_copy(&made, &base.join("copies/one"), "ranzip/work-x", &token()).await.unwrap();
    assert_eq!(copy.branch, "ranzip/work-x");
    // An empty folder that exists is used too.
    std::fs::create_dir(base.join("empty")).unwrap();
    new_repository(&base.join("empty"), &token()).await.unwrap();
}

#[tokio::test]
async fn a_new_project_is_refused_where_it_would_touch_what_is_there() {
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    write(&base.join("full/notes.txt"), "mine");
    for (path, why) in [
        (base.join("full"), "already has files"),
        (base.join("missing/inner"), "does not exist"),
        (base.join("full/notes.txt"), "not a folder"),
        (PathBuf::from("relative/path"), "full path"),
        // Written as text, as a plan gives it: on Windows `join` onto a verbatim base (`\\?\C:\…`) would resolve the `..` itself.
        (PathBuf::from(format!("{}/a/../b", base.display())), ".."),
    ] {
        let err = new_repository(&path, &token()).await.unwrap_err();
        let text = format!("{err:?}");
        assert!(text.contains(why), "{path:?}: {text}");
    }
    assert_eq!(std::fs::read_to_string(base.join("full/notes.txt")).unwrap(), "mine");
}

#[tokio::test]
async fn what_was_in_the_copy_on_the_way_and_is_not_in_the_end_never_reaches_the_persons_repository() {
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    let branch = "ranzip/work-demo-1";
    // A round that left test accounts, a database and a draft of the data the system ships with.
    write(&copy.dir.join("data/users.json"), "[{\"password\":\"TEST-ACCOUNT-1\"}]\n");
    write(&copy.dir.join("data/rooms.json"), "[\"TEST-ROOM\"]\n");
    std::fs::write(copy.dir.join("app.db"), b"SQLite format 3\0TEST-ROW\0").unwrap();
    write(&copy.dir.join("src/lib.rs"), "first version\n");
    checkpoint(&copy.dir, &copy.branch, "Round 1", &token()).await.unwrap().unwrap();
    // The next one takes them away.
    std::fs::remove_file(copy.dir.join("data/users.json")).unwrap();
    std::fs::remove_file(copy.dir.join("app.db")).unwrap();
    write(&copy.dir.join("data/rooms.json"), "[]\n");
    write(&copy.dir.join("src/lib.rs"), "second version\n");
    let tip = checkpoint(&copy.dir, &copy.branch, "Round 2", &token()).await.unwrap().unwrap();

    let delivered = deliver(&rig.original, &copy.dir, branch, &copy.base, &tip, None, &token()).await.unwrap();

    let all = git(&rig.original, &["log", "-p", "--text", "--format=%s", &delivered]);
    for left in ["TEST-ACCOUNT-1", "TEST-ROOM", "TEST-ROW", "users.json", "app.db"] {
        assert!(!all.contains(left), "{left} is still in the history:\n{all}");
    }
    assert_eq!(git(&rig.original, &["log", "--format=%s", &delivered]), "Round 2\nRound 1\nStart");
    assert!(all.contains("first version"), "the history of the code is kept:\n{all}");
    assert_eq!(
        git(&rig.original, &["rev-parse", &format!("{delivered}^{{tree}}")]),
        git(&copy.dir, &["rev-parse", &format!("{tip}^{{tree}}")]),
        "what is delivered is what was looked at"
    );

    // What comes later goes on from what was delivered, filtered the same way, and delivering twice changes nothing.
    write(&copy.dir.join("data/users.json"), "[{\"password\":\"TEST-ACCOUNT-2\"}]\n");
    checkpoint(&copy.dir, &copy.branch, "Round 3", &token()).await.unwrap().unwrap();
    std::fs::remove_file(copy.dir.join("data/users.json")).unwrap();
    write(&copy.dir.join("src/lib.rs"), "third version\n");
    let later = checkpoint(&copy.dir, &copy.branch, "Round 4", &token()).await.unwrap().unwrap();
    let moved =
        deliver(&rig.original, &copy.dir, branch, &copy.base, &later, Some(&delivered), &token()).await.unwrap();
    git(&rig.original, &["merge-base", "--is-ancestor", &delivered, &moved]);
    assert!(!git(&rig.original, &["log", "-p", "--format=%s", &moved]).contains("TEST-ACCOUNT"));
    let again =
        deliver(&rig.original, &copy.dir, branch, &copy.base, &later, Some(&delivered), &token()).await.unwrap();
    assert_eq!(again, moved);
}

#[tokio::test]
async fn a_checkpoint_never_commits_what_an_interrupted_write_left_behind() {
    // A write goes to a temporary file that is renamed over the target. A process that stops in between leaves the temporary one.
    let rig = rig();
    let copy = make_copy(&rig.original, &rig.copies.join("w1"), "ranzip/work-demo-1", &token()).await.unwrap();
    let left = "docs/.api.md.ranzip-18f45438ee73feb2.tmp";
    write(&copy.dir.join(left), "half of a file\n");
    assert_eq!(checkpoint(&copy.dir, &copy.branch, "Only the leftover", &token()).await.unwrap(), None);
    // One that an earlier checkpoint already committed leaves the branch with the next one.
    git(&copy.dir, &["add", "--force", left]);
    git(&copy.dir, &["-c", "user.name=Ranzip", "-c", "user.email=ranzip@localhost", "commit", "--quiet", "-m", "Old"]);
    write(&copy.dir.join("src/new.rs"), "fn x() {}\n");
    write(&copy.dir.join("notes.ranzip-plan.tmp"), "a file of the project that only looks alike\n");
    checkpoint(&copy.dir, &copy.branch, "Round 2", &token()).await.unwrap().expect("something changed");
    let tracked = git(&copy.dir, &["ls-files"]);
    assert!(!tracked.contains(left), "{tracked}");
    assert!(tracked.contains("src/new.rs") && tracked.contains("notes.ranzip-plan.tmp"), "{tracked}");
    assert!(copy.dir.join(left).exists(), "nothing is deleted from the disk");
}
