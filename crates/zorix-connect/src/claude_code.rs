//! Finding the Claude Code that is installed here, and approving it (ADR-0078).
//!
//! Finding looks only in the folders programs are found in (`PATH`) and the few places Claude Code installs itself, and only
//! for a file called `claude`. Nothing is run until a person has seen the path and the version it prints, and the approval is
//! for that exact path: a different file at another path is a different program.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use zorix_providers::claude_code::{Approved, valid_command};
use zorix_providers::{ProviderConfig, ProviderKind};

use crate::accounts::{Connect, ConnectError};
use crate::command::{self, Limits};

/// What approvals of programs are filed under.
const APPROVAL_SCOPE: &str = "executable";

/// A Claude Code that was found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    /// Where it is, as an absolute path with links resolved.
    pub path: PathBuf,
    /// What it printed for `--version`, when it answered.
    pub version: Option<String>,
}

fn name() -> &'static str {
    if cfg!(windows) { "claude.exe" } else { "claude" }
}

/// The places to look, in order.
fn candidates() -> Vec<PathBuf> {
    let mut dirs: Vec<PathBuf> =
        std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    if let Some(home) = dirs::home_dir() {
        dirs.push(home.join(".local").join("bin"));
        dirs.push(home.join(".claude").join("local"));
    }
    dirs.push(PathBuf::from("/opt/homebrew/bin"));
    dirs.push(PathBuf::from("/usr/local/bin"));
    dirs.into_iter().map(|d| d.join(name())).collect()
}

fn is_program(path: &Path) -> bool {
    let Ok(metadata) = std::fs::metadata(path) else { return false };
    if !metadata.is_file() {
        return false;
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        metadata.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    {
        true
    }
}

/// The version a program prints, asking it in a bounded way.
pub fn version_of(path: &Path) -> Option<String> {
    let limits = Limits { timeout: Duration::from_secs(10), max_output: 2048, keep: Duration::ZERO };
    command::run_line(&[path.display().to_string(), "--version".to_string()], &limits).ok()
}

/// Look for a Claude Code on this computer. Nothing is run.
pub fn find() -> Option<PathBuf> {
    candidates().into_iter().find(|p| is_program(p)).and_then(|p| std::fs::canonicalize(p).ok())
}

impl Connect {
    /// A check the router uses before it runs a program: was exactly this path approved?
    pub fn executable_check(&self) -> Approved {
        let connect = self.clone();
        Arc::new(move |path: &str| {
            connect.accounts.command_approved(&command::hash(&[path.to_string()]), APPROVAL_SCOPE).unwrap_or(false)
        })
    }

    /// Look for Claude Code and say what was found, so a person can see it before approving. This runs `claude --version`.
    pub fn find_claude_code(&self) -> Option<Found> {
        let path = find()?;
        let version = version_of(&path);
        Some(Found { path, version })
    }

    /// Approve running the program at `path`, and make the provider that uses it. The program must exist and be a file; the
    /// approval is for this exact path.
    pub fn approve_claude_code(&self, path: &Path) -> Result<ProviderConfig, ConnectError> {
        let text = path.display().to_string();
        if !valid_command(&text) {
            return Err(ConnectError::Invalid("The program must be given by its absolute path.".into()));
        }
        let resolved = std::fs::canonicalize(path)
            .map_err(|_| ConnectError::Invalid(format!("There is no program at {text}.")))?;
        if !is_program(&resolved) {
            return Err(ConnectError::Invalid(format!("{text} is not a program that can be run.")));
        }
        let resolved_text = resolved.display().to_string();
        self.accounts.approve_command(
            &command::hash(std::slice::from_ref(&resolved_text)),
            APPROVAL_SCOPE,
            (self.clock)(),
        )?;
        Ok(ProviderConfig { command: Some(resolved_text), ..ProviderConfig::builtin(ProviderKind::ClaudeCode) })
    }

    /// Take back the approval of a program.
    pub fn revoke_executable(&self, path: &str) -> Result<(), ConnectError> {
        Ok(self.accounts.revoke_command(&command::hash(&[path.to_string()]))?)
    }
}
