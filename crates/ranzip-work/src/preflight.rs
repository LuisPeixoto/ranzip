//! What is checked before a piece of work starts (ADR-0103): everything it will need, once, so a person is told what is missing now
//! and not in the middle of the task.
//!
//! Each finding says what is wrong and what to do about it. A **blocking** one stops the work from being made, because it would stop
//! the task or interrupt it later; a **warning** does not stop it but changes what the person should expect, and goes to the journal.

use std::path::Path;

use ranzip_core::{Envelope, PermissionMode};

use crate::service::WorkService;

/// One thing found missing or different.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Finding {
    /// What is wrong.
    pub what: String,
    /// What to do about it.
    pub instead: String,
    /// Whether the work cannot start until it is dealt with.
    pub blocking: bool,
}

impl Finding {
    fn blocking(what: impl Into<String>, instead: impl Into<String>) -> Self {
        Self { what: what.into(), instead: instead.into(), blocking: true }
    }

    fn warning(what: impl Into<String>, instead: impl Into<String>) -> Self {
        Self { what: what.into(), instead: instead.into(), blocking: false }
    }

    /// One sentence for a person.
    pub fn sentence(&self) -> String {
        ranzip_core::refusal(&self.what, &self.instead)
    }
}

/// Everything the check found, in the order it looked.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Preflight {
    /// The findings.
    pub items: Vec<Finding>,
}

impl Preflight {
    /// What stops the work.
    pub fn blocking(&self) -> Vec<&Finding> {
        self.items.iter().filter(|f| f.blocking).collect()
    }

    /// What does not stop it but changes what to expect.
    pub fn warnings(&self) -> Vec<&Finding> {
        self.items.iter().filter(|f| !f.blocking).collect()
    }

    /// Every blocking finding in one message, or nothing when the work may start.
    pub fn refusal(&self) -> Option<String> {
        let blocking = self.blocking();
        if blocking.is_empty() {
            return None;
        }
        let lines: Vec<String> = blocking.iter().map(|f| format!("- {}", f.sentence())).collect();
        Some(format!("Before this work starts, {} to settle:\n{}", count(blocking.len()), lines.join("\n")))
    }
}

fn count(n: usize) -> String {
    if n == 1 { "one thing is".into() } else { format!("{n} things are") }
}

/// The programs a project of this kind needs, found by the files it keeps.
const TOOLCHAINS: &[(&str, &[&str])] = &[
    ("Cargo.toml", &["cargo"]),
    ("package.json", &["node", "npm"]),
    ("go.mod", &["go"]),
    ("pyproject.toml", &["python3"]),
    ("requirements.txt", &["python3"]),
];

impl WorkService {
    /// Check what a work with this `envelope` on `repository` needs, on this computer, now.
    pub async fn preflight(&self, envelope: &Envelope, repository: Option<&Path>) -> Preflight {
        self.preflight_with(envelope, repository, ranzip_sandbox::confine::enforced().files).await
    }

    /// [`WorkService::preflight`] with the answer to "does this system confine a command" given, so a test can ask about a system that
    /// does not without being on one.
    pub async fn preflight_with(&self, envelope: &Envelope, repository: Option<&Path>, confined: bool) -> Preflight {
        let mut found = Vec::new();
        if let Err(error) = self.hold_to_allowance(envelope, None) {
            found.push(Finding::blocking(
                error.to_string(),
                "lower what the work asks for, or raise the ceiling first.",
            ));
        }
        if let Err(error) = self.model_check() {
            found.push(Finding::blocking(
                error.to_string(),
                "connect a provider with a key in Settings › Providers, or choose a model that works.",
            ));
        }
        if let Some(repository) = repository {
            // These read files and run `git`: off the thread that serves the screens, so a big repository or a slow disk waits alone.
            let (envelope, repository) = (envelope.clone(), repository.to_path_buf());
            match tokio::task::spawn_blocking(move || check_repository(&envelope, &repository)).await {
                Ok(items) => found.extend(items),
                Err(why) => found.push(Finding::warning(
                    format!("The check of the repository could not be completed: {why}."),
                    "start the work again; if it happens again, tell the maintainers.",
                )),
            }
        }
        if envelope.permissions != PermissionMode::Contained && !envelope.outbox.is_empty() {
            found.push(Finding::warning(
                "The envelope names an outbox, but only a contained work keeps one, so nothing will wait in it.",
                "choose the contained mode, or take the outbox out of the envelope.",
            ));
        }
        if envelope.permissions == PermissionMode::Contained {
            if !confined {
                found.push(Finding::warning(
                    "This system cannot confine a command to the copy, so commands are not run without asking.",
                    "answer them as they come; they are not run on a guess. ADR-0104 plans the isolation that removes the questions.",
                ));
            }
            self.check_outbox(envelope, &mut found);
            if let Some(repository) = repository {
                let (envelope, repository) = (envelope.clone(), repository.to_path_buf());
                match tokio::task::spawn_blocking(move || check_remotes(&envelope, &repository)).await {
                    Ok(items) => found.extend(items),
                    Err(why) => found.push(Finding::warning(
                        format!("The check of the remotes could not be completed: {why}."),
                        "start the work again.",
                    )),
                }
            } else {
                for entry in envelope.outbox.iter().filter(|e| e.starts_with("git-push:")) {
                    let remote = entry["git-push:".len()..].split('/').next().unwrap_or_default();
                    found.push(Finding::blocking(
                        format!("The outbox names a push to {remote}, and this work has no repository."),
                        "give the work a repository, or take the push out of the outbox.",
                    ));
                }
            }
        }
        Preflight { items: found }
    }

    /// What the outbox names has to exist: the tool that would send it, and for a push the remote it would go to.
    fn check_outbox(&self, envelope: &Envelope, found: &mut Vec<Finding>) {
        let runner = self.runner.lock().clone();
        if !envelope.outbox.is_empty() && runner.is_none() {
            found.push(Finding::blocking(
                "This program has nothing that could send what the outbox keeps.",
                "start the work from the desktop app or the command line, which can.",
            ));
        }
        if let Some(runner) = runner {
            for permission in envelope.outbox_tools().iter() {
                if !runner.knows(&permission.resource) {
                    found.push(Finding::blocking(
                        format!("The outbox names {}, which is not connected on this computer.", permission.resource),
                        "connect it in Settings › Integrations (or add the MCP server), or take it out of the outbox.",
                    ));
                }
            }
        }
    }
}

/// Whether a program is on the `PATH`. On Windows a program is a file with an extension (`git.exe`, `npm.cmd`) that the name on the command
/// line leaves out, so the extensions the system tries are tried here too; without them a computer with git reads as having none.
fn on_path(program: &str) -> bool {
    use ranzip_sandbox::confine::find_program;
    if find_program(program, None).is_some() {
        return true;
    }
    cfg!(windows)
        && [".exe", ".cmd", ".bat", ".com"]
            .iter()
            .any(|extension| find_program(&format!("{program}{extension}"), None).is_some())
}

fn check_repository(envelope: &Envelope, repository: &Path) -> Vec<Finding> {
    let mut found = Vec::new();
    if !repository.is_dir() {
        found.push(Finding::blocking(
            format!("{} is not a folder on this computer.", repository.display()),
            "name the folder of the repository.",
        ));
        return found;
    }
    if !on_path("git") {
        found.push(Finding::blocking(
            "git is not installed, and the work needs it to make a copy and a branch.",
            "install git, then start the work again.",
        ));
    }
    found.extend(missing_programs(repository, on_path));
    let cap = u64::from(envelope.disk_mb) * 1024 * 1024;
    if ranzip_tools::copy::size_of(repository, cap) > cap {
        found.push(Finding::blocking(
            format!("The repository is larger than the {} MB the envelope allows for the copy.", envelope.disk_mb),
            "raise the disk the work may use, or work on a smaller part of the repository.",
        ));
    }
    found
}

/// The remotes a push of the outbox goes to have to be there. Run off the async threads: it asks `git`.
fn check_remotes(envelope: &Envelope, repository: &Path) -> Vec<Finding> {
    let mut found = Vec::new();
    for entry in &envelope.outbox {
        let Some(rest) = entry.strip_prefix("git-push:") else { continue };
        let remote = rest.split('/').next().unwrap_or_default();
        match has_remote(repository, remote) {
            Ok(true) => {}
            Ok(false) => found.push(Finding::blocking(
                format!("The outbox names a push to “{remote}”, which the repository does not have as a remote."),
                format!("add it with `git remote add {remote} <address>`, or name the remote it has."),
            )),
            Err(why) => found.push(Finding::blocking(
                format!("The remotes of the repository could not be read ({why}), so a push to “{remote}” cannot be checked."),
                "make sure `git` can read the repository (`git -C <folder> remote -v`), then start the work again.",
            )),
        }
    }
    found
}

/// Whether `repository` has a remote called `name`: yes, no, or why `git` could not say. Read from its configuration, never by asking
/// the network. A failing `git` is not "no remote".
fn has_remote(repository: &Path, name: &str) -> Result<bool, String> {
    let out = std::process::Command::new("git")
        .arg("-C")
        .arg(repository)
        .args(["config", "--get"])
        .arg(format!("remote.{name}.url"))
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|e| e.to_string())?;
    match out.status.code() {
        Some(0) => Ok(true),
        // `git config --get` says exit 1 for a key that is not there.
        Some(1) => Ok(false),
        _ => Err(String::from_utf8_lossy(&out.stderr).trim().chars().take(160).collect::<String>()),
    }
}

/// The programs the project in `repository` needs that `installed` says are not there. A pure rule over the files it keeps.
fn missing_programs(repository: &Path, installed: impl Fn(&str) -> bool) -> Vec<Finding> {
    let mut seen = std::collections::BTreeSet::new();
    let mut found = Vec::new();
    for (marker, programs) in TOOLCHAINS {
        if !repository.join(marker).is_file() {
            continue;
        }
        for program in *programs {
            if seen.insert(*program) && !installed(program) {
                found.push(Finding::blocking(
                    format!("{program} is not installed, and this project ({marker}) needs it to build and test."),
                    format!("install {program}, then start the work again."),
                ));
            }
        }
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_on_the_path_is_found_with_or_without_the_extension_the_system_adds() {
        assert!(!on_path("ranzip-no-such-program-anywhere"));
        #[cfg(unix)]
        assert!(on_path("sh"));
        // `cmd` is `cmd.exe` on every Windows: the name a person types is not the name of the file. This failed on the CI runner before
        // the extensions were tried, and every plan was refused with "git is not installed".
        #[cfg(windows)]
        assert!(on_path("cmd") && on_path("git"));
    }

    #[test]
    fn a_program_the_project_needs_and_the_computer_lacks_is_named_once_with_what_to_do() {
        let dir = tempfile::tempdir().unwrap();
        for file in ["package.json", "go.mod", "pyproject.toml", "requirements.txt"] {
            std::fs::write(dir.path().join(file), "").unwrap();
        }
        let found = missing_programs(dir.path(), |program| program == "node");
        let said: Vec<String> = found.iter().map(|f| f.what.clone()).collect();
        assert_eq!(found.len(), 3, "{said:?}");
        assert!(said[0].starts_with("npm "), "{said:?}");
        assert!(said.iter().filter(|w| w.starts_with("python3")).count() == 1, "python3 only once: {said:?}");
        assert!(found.iter().all(|f| f.blocking && f.sentence().contains(ranzip_core::INSTEAD)));
        assert!(missing_programs(dir.path(), |_| true).is_empty());
        let empty = tempfile::tempdir().unwrap();
        assert!(missing_programs(empty.path(), |_| false).is_empty(), "a folder with no project needs nothing");
    }

    #[test]
    fn what_blocks_is_said_together_and_a_warning_alone_blocks_nothing() {
        let blocking = Preflight {
            items: vec![
                Finding::blocking("a is missing.", "add a."),
                Finding::warning("b is odd.", "look at b."),
                Finding::blocking("c is missing.", "add c."),
            ],
        };
        let said = blocking.refusal().unwrap();
        assert!(said.starts_with("Before this work starts, 2 things are to settle:"), "{said}");
        assert!(
            said.contains("a is missing.") && said.contains("c is missing.") && !said.contains("b is odd"),
            "{said}"
        );
        let only_warning = Preflight { items: vec![Finding::warning("b is odd.", "look at b.")] };
        assert!(only_warning.refusal().is_none() && only_warning.warnings().len() == 1);
    }

    fn git(dir: &Path, args: &[&str]) {
        let ok = std::process::Command::new("git").arg("-C").arg(dir).args(args).output().unwrap().status.success();
        assert!(ok, "git {args:?}");
    }

    #[test]
    fn a_remote_is_found_missing_or_unreadable_and_an_unreadable_repository_is_not_called_missing() {
        let dir = tempfile::tempdir().unwrap();
        git(dir.path(), &["init", "--quiet"]);
        git(dir.path(), &["remote", "add", "origin", "https://example.invalid/x.git"]);
        assert_eq!(has_remote(dir.path(), "origin"), Ok(true));
        assert_eq!(has_remote(dir.path(), "upstream"), Ok(false));
        // A folder that is not a repository: git fails, and that is an error to report, not "no such remote".
        let plain = tempfile::tempdir().unwrap();
        // Keep a repository above it from being found.
        let found = has_remote(plain.path(), "origin");
        assert!(found.is_err() || found == Ok(false), "{found:?}");
        let envelope = Envelope { outbox: vec!["git-push:upstream/feat/*".into()], ..Envelope::default() };
        let items = check_remotes(&envelope, dir.path());
        assert!(items.len() == 1 && items[0].blocking && items[0].what.contains("upstream"), "{items:?}");
    }
}
