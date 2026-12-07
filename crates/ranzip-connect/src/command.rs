//! A key printed by a command the person wrote (ADR-0074).
//!
//! This runs code, so it is bound tightly: the exact arguments are approved one command at a time (the approval is the hash
//! of the argument list, so changing one character asks again); it is never read from a file inside a project (there is no
//! place in `providers.toml` for it); it runs without a shell, with a minimal environment, no input, a timeout and a cap on
//! its output; only the first line of what it prints is used, and that line never reaches a log, an event or an error.

use std::io::Read;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use ranzip_core::Secret;
use ranzip_providers::secrets::{SecretError, validate_value};
use sha2::{Digest, Sha256};

/// The most arguments a command may have.
pub const MAX_ARGS: usize = 16;
/// The longest argument, in characters.
pub const MAX_ARG_CHARS: usize = 512;

/// What bounds a run.
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// How long the command may take.
    pub timeout: Duration,
    /// The most it may print, in bytes.
    pub max_output: usize,
    /// How long a key it printed is kept in memory before it is asked for again.
    pub keep: Duration,
}

impl Default for Limits {
    fn default() -> Self {
        Self { timeout: Duration::from_secs(10), max_output: 4096, keep: Duration::from_secs(300) }
    }
}

/// Check a command line: what can be wrong without running it.
pub fn validate(argv: &[String]) -> Result<(), String> {
    if argv.is_empty() || argv[0].trim().is_empty() {
        return Err("Write the command that prints the key, such as: op read op://vault/anthropic/key".into());
    }
    if argv.len() > MAX_ARGS {
        return Err(format!("A command may have at most {MAX_ARGS} arguments."));
    }
    if argv.iter().any(|a| a.chars().count() > MAX_ARG_CHARS || a.contains('\0')) {
        return Err(format!("An argument is longer than {MAX_ARG_CHARS} characters or holds a NUL."));
    }
    Ok(())
}

/// The hash an approval is bound to: the argument list, exactly.
pub fn hash(argv: &[String]) -> String {
    let mut sha = Sha256::new();
    for arg in argv {
        // The length first, so ["a b"] and ["a", "b"] differ.
        sha.update((arg.len() as u64).to_le_bytes());
        sha.update(arg.as_bytes());
    }
    sha.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// The command line as a person reads it, for the approval.
pub fn display(argv: &[String]) -> String {
    argv.iter()
        .map(|a| if a.is_empty() || a.contains(char::is_whitespace) { format!("{a:?}") } else { a.clone() })
        .collect::<Vec<_>>()
        .join(" ")
}

fn minimal_environment(command: &mut Command) {
    command.env_clear();
    for name in ["PATH", "HOME", "USER", "LOGNAME", "LANG", "TMPDIR", "SYSTEMROOT", "USERPROFILE", "APPDATA"] {
        if let Ok(value) = std::env::var(name) {
            command.env(name, value);
        }
    }
}

/// Run an approved command and read its key. Blocking: call it from a blocking thread.
pub fn run_line(argv: &[String], limits: &Limits) -> Result<String, SecretError> {
    validate(argv).map_err(SecretError::Invalid)?;
    let mut command = Command::new(&argv[0]);
    command.args(&argv[1..]).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    minimal_environment(&mut command);
    let mut child = command.spawn().map_err(|e| {
        // The program's name is the person's own; nothing secret is in it.
        SecretError::Failed(format!("The command {:?} could not be started: {}.", argv[0], e.kind()))
    })?;
    let mut stdout = child.stdout.take().ok_or_else(|| SecretError::Failed("The command has no output.".into()))?;
    let (send, receive) = mpsc::channel();
    let cap = limits.max_output;
    std::thread::spawn(move || {
        let mut out = Vec::new();
        let mut chunk = [0u8; 1024];
        loop {
            match stdout.read(&mut chunk) {
                Ok(0) => break,
                Ok(n) => {
                    out.extend_from_slice(&chunk[..n]);
                    if out.len() > cap {
                        break;
                    }
                }
                Err(_) => break,
            }
        }
        let _ = send.send(out);
    });
    let outcome = receive.recv_timeout(limits.timeout);
    // Whatever happened, the command does not outlive the call.
    let _ = child.kill();
    let _ = child.wait();
    let out = match outcome {
        Ok(out) => out,
        Err(_) => {
            return Err(SecretError::Failed(format!(
                "The command {:?} did not print a key within {} seconds.",
                argv[0],
                limits.timeout.as_secs().max(1)
            )));
        }
    };
    if out.len() > cap {
        return Err(SecretError::Failed(format!(
            "The command {:?} printed more than {cap} bytes; a key is shorter than that.",
            argv[0]
        )));
    }
    let text = String::from_utf8(out)
        .map_err(|_| SecretError::Failed(format!("The command {:?} printed something that is not text.", argv[0])))?;
    let line = text.lines().map(str::trim).find(|l| !l.is_empty()).unwrap_or_default();
    if line.is_empty() {
        return Err(SecretError::Failed(format!("The command {:?} printed no key.", argv[0])));
    }
    Ok(line.to_string())
}

/// Run an approved command and read its key.
pub fn run(argv: &[String], limits: &Limits) -> Result<Secret, SecretError> {
    let line = run_line(argv, limits)?;
    // A key with spaces or control characters is not a key: say so without printing it.
    validate_value(&line)
        .map_err(|_| SecretError::Failed(format!("The first line the command {:?} printed is not a key.", argv[0])))?;
    Ok(Secret::new(line))
}
