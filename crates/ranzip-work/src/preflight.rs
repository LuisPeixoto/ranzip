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
            self.check_repository(envelope, repository, &mut found);
        }
        if envelope.permissions == PermissionMode::Contained {
            if !confined {
                found.push(Finding::warning(
                    "This system cannot confine a command to the copy, so commands are not run without asking.",
                    "answer them as they come; they are not run on a guess. ADR-0104 plans the isolation that removes the questions.",
                ));
            }
            self.check_outbox(envelope, repository, &mut found);
        }
        Preflight { items: found }
    }

    fn check_repository(&self, envelope: &Envelope, repository: &Path, found: &mut Vec<Finding>) {
        if !repository.is_dir() {
            found.push(Finding::blocking(
                format!("{} is not a folder on this computer.", repository.display()),
                "name the folder of the repository.",
            ));
            return;
        }
        if ranzip_sandbox::confine::find_program("git", None).is_none() {
            found.push(Finding::blocking(
                "git is not installed, and the work needs it to make a copy and a branch.",
                "install git, then start the work again.",
            ));
        }
        found.extend(missing_programs(repository, |program| {
            ranzip_sandbox::confine::find_program(program, None).is_some()
        }));
        let cap = u64::from(envelope.disk_mb) * 1024 * 1024;
        if ranzip_tools::copy::size_of(repository, cap) > cap {
            found.push(Finding::blocking(
                format!("The repository is larger than the {} MB the envelope allows for the copy.", envelope.disk_mb),
                "raise the disk the work may use, or work on a smaller part of the repository.",
            ));
        }
    }

    /// What the outbox names has to exist: the tool that would send it, and for a push the remote it would go to.
    fn check_outbox(&self, envelope: &Envelope, repository: Option<&Path>, found: &mut Vec<Finding>) {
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
        for entry in &envelope.outbox {
            let Some(rest) = entry.strip_prefix("git-push:") else { continue };
            let remote = rest.split('/').next().unwrap_or_default();
            let Some(repository) = repository else {
                found.push(Finding::blocking(
                    format!("The outbox names a push to {remote}, and this work has no repository."),
                    "give the work a repository, or take the push out of the outbox.",
                ));
                continue;
            };
            if !has_remote(repository, remote) {
                found.push(Finding::blocking(
                    format!("The outbox names a push to “{remote}”, which the repository does not have as a remote."),
                    format!("add it with `git remote add {remote} <address>`, or name the remote it has."),
                ));
            }
        }
    }
}

/// Whether `repository` has a remote called `name`. Read from its git configuration, never by asking the network.
fn has_remote(repository: &Path, name: &str) -> bool {
    std::process::Command::new("git")
        .arg("-C")
        .arg(repository)
        .args(["remote"])
        .stdin(std::process::Stdio::null())
        .output()
        .is_ok_and(|out| String::from_utf8_lossy(&out.stdout).lines().any(|line| line.trim() == name))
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
}
