//! Run one command under a [`Native`] confinement and say what it did.
//!
//! The command starts with an empty environment (a few variables the system needs, and the ones [`Native::environment`] puts in its own
//! folder), no input, and its own process group, so a time limit ends it and everything it started. What it prints is read up to a limit
//! and the rest is thrown away, so a program that never stops printing cannot fill the memory.

use std::ffi::OsString;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Command;

use crate::confine::{ConfineError, Native, find_program};

/// Variables the system needs for a program to start, and nothing else of ours.
const PASSED_THROUGH: &[&str] =
    &["PATH", "LANG", "LC_ALL", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "PATHEXT", "COMSPEC", "TEMP", "TMP"];

/// How long a process and what it started get to leave after they are asked to, before they are made to.
pub const TERMINATE_GRACE: Duration = Duration::from_secs(2);

/// How long the last words of a process are waited for once it is gone.
const DRAIN: Duration = Duration::from_millis(1500);

/// What to run.
#[derive(Clone, Debug)]
pub struct CommandSpec {
    /// A program name (looked for on the `PATH`) or a path to one.
    pub program: String,
    /// Its arguments. They are never given to a shell.
    pub args: Vec<String>,
    /// Where it runs.
    pub cwd: PathBuf,
    /// Variables set after the ones the system needs and the confinement's own, so they win.
    pub env: Vec<(String, OsString)>,
    /// How long it may run before it is ended.
    pub timeout: Duration,
    /// How much of each of its two outputs is kept, in bytes.
    pub max_output: usize,
    /// Run it even where this system cannot confine files and the network (Windows). Without it, a command is refused there.
    pub allow_unconfined: bool,
}

/// What a command did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CommandOutcome {
    /// Its exit code, or `None` when it did not exit by itself (it was ended, or a signal ended it).
    pub exit: Option<i32>,
    /// What it printed, cut at the limit.
    pub stdout: String,
    /// What it printed as errors, cut at the limit.
    pub stderr: String,
    /// Some of the output was thrown away.
    pub truncated: bool,
    /// It ran past its time and was ended.
    pub timed_out: bool,
    /// The system kept it to its folders and off the network. False where it cannot (Windows), and then only a limit on how many
    /// processes it may start was applied.
    pub confined: bool,
}

/// Send `signal` to the process group of `pid`. A command leads its own group, so this reaches what it started too, and it can still be
/// done after the leader has gone: a group lives as long as one process is in it.
#[cfg(unix)]
fn signal_group(pid: u32, signal: libc::c_int) {
    // SAFETY: `kill` takes plain integers and has no memory effects; a negative pid addresses a process group.
    unsafe {
        libc::kill(-(pid as i32), signal);
    }
}

/// End the process group of `pid` now.
#[cfg(unix)]
pub fn kill_group(pid: u32) {
    signal_group(pid, libc::SIGKILL);
}

/// Ask the process group of `pid` to end, so what it holds can be saved.
#[cfg(unix)]
pub fn terminate_group(pid: u32) {
    signal_group(pid, libc::SIGTERM);
}

/// Ends the process group of a command when dropped, so a command whose caller gave up (the future was dropped) does not leave what it
/// started running. Disarmed once the group has been ended on purpose.
#[cfg(unix)]
struct GroupGuard(Option<u32>);

#[cfg(unix)]
impl Drop for GroupGuard {
    fn drop(&mut self) {
        if let Some(pid) = self.0 {
            kill_group(pid);
        }
    }
}

/// Read `from` to the end, keeping the first `cap` bytes. Returns what was kept and whether more came.
async fn keep<R: AsyncRead + Unpin>(mut from: R, cap: usize) -> (Vec<u8>, bool) {
    let mut kept = Vec::new();
    let mut more = false;
    let mut chunk = [0u8; 8192];
    loop {
        match from.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                let room = cap.saturating_sub(kept.len());
                kept.extend_from_slice(&chunk[..n.min(room)]);
                more |= n > room;
            }
        }
    }
    (kept, more)
}

/// What a reading task kept, as text, and whether anything was thrown away.
async fn text(task: Option<tokio::task::JoinHandle<(Vec<u8>, bool)>>) -> (String, bool) {
    match task {
        Some(mut task) => match tokio::time::timeout(DRAIN, &mut task).await {
            Ok(Ok((bytes, more))) => (String::from_utf8_lossy(&bytes).into_owned(), more),
            _ => {
                // A pipe held open by something that got away: stop reading it.
                task.abort();
                (String::new(), true)
            }
        },
        None => (String::new(), false),
    }
}

impl Native {
    /// The confined command for a program: found before it is confined (the sandbox must know where it sits to let it be read), with
    /// an empty environment but for what the system needs and what the confinement and the caller add, no input, both outputs piped, its
    /// own process group, and ended when dropped.
    pub(crate) fn base_command(
        &self,
        name: &str,
        args: &[String],
        cwd: &std::path::Path,
        env: &[(String, OsString)],
    ) -> Result<Command, ConfineError> {
        let program = find_program(name, Some(cwd))
            .ok_or_else(|| ConfineError(format!("“{name}” was not found on the PATH.")))?;
        let mut command: Command = self.command(&program, args)?;
        command
            .env_clear()
            .current_dir(cwd)
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        for name in PASSED_THROUGH {
            if let Some(value) = std::env::var_os(name) {
                command.env(name, value);
            }
        }
        for (name, value) in self.environment() {
            command.env(name, value);
        }
        for (name, value) in env {
            command.env(name, value);
        }
        #[cfg(unix)]
        command.process_group(0);
        #[cfg(windows)]
        command.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
        Ok(command)
    }

    /// Run `spec` confined and wait for it to end. [`prepare`](Native::prepare) has been called, so its own folders exist.
    ///
    /// A program that is not found is an error; a program that runs and fails is a [`CommandOutcome`] with its exit code.
    pub async fn run(&self, spec: CommandSpec) -> Result<CommandOutcome, ConfineError> {
        let confined = crate::confine::enforced().files;
        if !confined && !spec.allow_unconfined {
            return Err(ConfineError(
                "this system cannot keep a command to its folders and off the network, so it was not run.".into(),
            ));
        }
        let mut command = self.base_command(&spec.program, &spec.args, &spec.cwd, &spec.env)?;
        let mut child =
            command.spawn().map_err(|e| ConfineError(format!("{} could not be started: {e}", spec.program)))?;
        let pid = child.id();
        #[cfg(unix)]
        let mut guard = GroupGuard(pid);
        // Closing the job ends what is in it, so it also ends the command if the caller gives up.
        #[cfg(windows)]
        let job = match (child.raw_handle(), crate::job::Job::new(true)) {
            (Some(handle), Ok(job)) if job.add(handle).is_ok() => job,
            _ => {
                let _ = child.start_kill();
                return Err(ConfineError("the command could not be put in a job, so it was ended.".into()));
            }
        };
        let cap = spec.max_output;
        let out = child.stdout.take().map(|pipe| tokio::spawn(keep(pipe, cap)));
        let err = child.stderr.take().map(|pipe| tokio::spawn(keep(pipe, cap)));

        let mut timed_out = false;
        let status = match tokio::time::timeout(spec.timeout, child.wait()).await {
            Ok(status) => status.ok(),
            Err(_) => {
                timed_out = true;
                // Ask first, so what runs can save what it holds; then make it.
                #[cfg(unix)]
                if let Some(pid) = pid {
                    terminate_group(pid);
                    if tokio::time::timeout(TERMINATE_GRACE, child.wait()).await.is_err() {
                        kill_group(pid);
                    }
                }
                #[cfg(windows)]
                job.terminate();
                let _ = child.start_kill();
                tokio::time::timeout(TERMINATE_GRACE * 3, child.wait()).await.ok().and_then(Result::ok)
            }
        };
        // A command that left by itself may have left what it started behind. Whatever is still there goes with it.
        #[cfg(unix)]
        {
            if let Some(pid) = pid {
                kill_group(pid);
            }
            guard.0 = None;
        }
        #[cfg(windows)]
        job.terminate();
        #[cfg(not(unix))]
        let _ = pid;

        let (stdout, cut_out) = text(out).await;
        let (stderr, cut_err) = text(err).await;
        Ok(CommandOutcome {
            exit: status.and_then(|s| s.code()),
            stdout,
            stderr,
            truncated: cut_out | cut_err,
            timed_out,
            confined,
        })
    }
}

#[cfg(all(test, unix))]
mod tests {
    use std::time::Instant;

    use super::*;

    /// A data folder (refused to the command), a copy of a repository inside it that the command works in, and a place beside it.
    struct World {
        _root: tempfile::TempDir,
        data: PathBuf,
        tree: PathBuf,
        native: Native,
    }

    fn world() -> World {
        let root = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(root.path()).unwrap();
        let data = base.join("data");
        let tree = data.join("work/1/tree");
        std::fs::create_dir_all(&tree).unwrap();
        std::fs::write(data.join("secret.txt"), "the data folder").unwrap();
        let mut native = Native::new(data.join("server"), Vec::new(), false, Some(&data))
            .with_own_folders([(tree.clone(), true)])
            .unwrap();
        native.prepare().unwrap();
        World { _root: root, data, tree, native }
    }

    fn spec(world: &World, program: &str, args: &[&str]) -> CommandSpec {
        CommandSpec {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: world.tree.clone(),
            env: Vec::new(),
            timeout: Duration::from_secs(20),
            max_output: 64 * 1024,
            allow_unconfined: false,
        }
    }

    #[tokio::test]
    async fn a_command_writes_in_its_own_folder_inside_the_refused_data_folder_and_nowhere_else() {
        let w = world();
        let wrote = w.native.run(spec(&w, "/bin/sh", &["-c", "echo ok > made.txt"])).await.unwrap();
        assert_eq!(wrote.exit, Some(0), "{wrote:?}");
        assert_eq!(std::fs::read_to_string(w.tree.join("made.txt")).unwrap().trim(), "ok");
        let beside = w.data.join("beside.txt");
        let refused =
            w.native.run(spec(&w, "/bin/sh", &["-c", &format!("echo no > '{}'", beside.display())])).await.unwrap();
        assert_ne!(refused.exit, Some(0), "{refused:?}");
        assert!(!beside.exists(), "a command wrote in Ranzip's data folder");
    }

    #[tokio::test]
    async fn a_command_cannot_read_what_is_in_the_data_folder() {
        let w = world();
        let secret = w.data.join("secret.txt").display().to_string();
        let read = w.native.run(spec(&w, "/bin/cat", &[&secret])).await.unwrap();
        assert_ne!(read.exit, Some(0), "{read:?}");
        assert!(!read.stdout.contains("the data folder"), "{read:?}");
    }

    #[tokio::test]
    async fn the_network_is_off() {
        let Some(curl) = find_program("curl", None) else { return };
        let w = world();
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        listener.set_nonblocking(true).unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        let tried =
            w.native.run(spec(&w, &curl.display().to_string(), &["--silent", "--max-time", "3", &url])).await.unwrap();
        assert_ne!(tried.exit, Some(0), "{tried:?}");
        assert!(listener.accept().is_err(), "the command reached the listener");
    }

    #[tokio::test]
    async fn it_starts_with_an_empty_environment_and_a_home_of_its_own() {
        let w = world();
        let seen = w.native.run(spec(&w, "/usr/bin/env", &[])).await.unwrap();
        assert_eq!(seen.exit, Some(0), "{seen:?}");
        // Cargo sets variables like this one for the tests; a command must not inherit them.
        assert!(!seen.stdout.contains("CARGO_MANIFEST_DIR"), "{}", seen.stdout);
        assert!(seen.stdout.contains(&format!("HOME={}", w.native.own_dir.display())), "{}", seen.stdout);
        let mut with = spec(&w, "/usr/bin/env", &[]);
        with.env.push(("RANZIP_TEST_VALUE".into(), "kept".into()));
        assert!(w.native.run(with).await.unwrap().stdout.contains("RANZIP_TEST_VALUE=kept"));
    }

    #[tokio::test]
    async fn the_exit_code_comes_back_and_a_missing_program_is_an_error() {
        let w = world();
        assert_eq!(w.native.run(spec(&w, "/bin/sh", &["-c", "exit 3"])).await.unwrap().exit, Some(3));
        let missing = w.native.run(spec(&w, "no-such-program-ranzip", &[])).await.unwrap_err();
        assert!(missing.0.contains("no-such-program-ranzip"), "{missing}");
    }

    #[tokio::test]
    async fn a_command_past_its_time_is_ended_with_what_it_started() {
        let w = world();
        let mut slow = spec(&w, "/bin/sh", &["-c", "sleep 30 & wait"]);
        slow.timeout = Duration::from_millis(400);
        let started = Instant::now();
        let outcome = w.native.run(slow).await.unwrap();
        assert!(outcome.timed_out && outcome.exit != Some(0), "{outcome:?}");
        assert!(started.elapsed() < Duration::from_secs(15), "it was not ended: {:?}", started.elapsed());
    }

    #[tokio::test]
    async fn what_a_command_prints_is_cut_at_the_limit() {
        let w = world();
        let mut loud = spec(&w, "/bin/sh", &["-c", "head -c 200000 /dev/zero | tr '\\0' a"]);
        loud.max_output = 1000;
        let outcome = w.native.run(loud).await.unwrap();
        assert_eq!(outcome.exit, Some(0), "{outcome:?}");
        assert_eq!(outcome.stdout.len(), 1000);
        assert!(outcome.truncated);
    }
}

#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_command_runs_and_says_what_it_printed() {
        let mut native = Native::new(std::env::temp_dir().join("ranzip-exec-test"), Vec::new(), false, None);
        native.prepare().unwrap();
        let spec = CommandSpec {
            program: "cmd.exe".into(),
            args: vec!["/C".into(), "echo hello".into()],
            cwd: std::env::temp_dir(),
            env: Vec::new(),
            timeout: Duration::from_secs(20),
            max_output: 4096,
            allow_unconfined: true,
        };
        let outcome = native.run(spec).await.unwrap();
        assert_eq!(outcome.exit, Some(0), "{outcome:?}");
        assert!(outcome.stdout.contains("hello"), "{outcome:?}");
    }
}
