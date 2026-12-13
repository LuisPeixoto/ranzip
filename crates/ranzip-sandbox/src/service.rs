//! A program that keeps running inside the confinement while agents use it (ADR-0108): the web application a work builds, started so a
//! browser of the same work can visit it.
//!
//! It is confined like every command (its folders, no network) and given one thing more: one port of the loopback, chosen by Ranzip,
//! to listen on. It leads its own process group, so stopping it, or dropping the handle, ends what it started too. Its output is kept
//! in a small ring, so an agent can read why it did not start without the output ever growing without bound.

use std::collections::VecDeque;
use std::ffi::OsString;
use std::net::{Ipv4Addr, SocketAddr};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use parking_lot::Mutex;
use tokio::io::{AsyncRead, AsyncReadExt};
use tokio::process::Child;

use crate::confine::{ConfineError, Native};
use crate::exec::TERMINATE_GRACE;
#[cfg(unix)]
use crate::exec::{kill_group, terminate_group};

/// The most output kept from a service, in bytes: the end of it, which is where the reason it stopped is.
pub const LOG_BYTES: usize = 64 * 1024;
/// How often the port is asked whether the program listens yet.
const POLL: Duration = Duration::from_millis(100);

/// What to start.
#[derive(Clone, Debug)]
pub struct ServiceSpec {
    /// A program name or a path to one.
    pub program: String,
    /// Its arguments. Never given to a shell.
    pub args: Vec<String>,
    /// Where it runs.
    pub cwd: PathBuf,
    /// Variables for it, after `PORT` and `HOST`.
    pub env: Vec<(String, OsString)>,
    /// The port of the loopback it may listen on: the one the [`Native`] was given.
    pub port: u16,
    /// How long it has to start listening.
    pub ready_within: Duration,
}

/// The end of what a service printed, bounded in bytes.
#[derive(Default)]
struct Ring {
    lines: VecDeque<String>,
    bytes: usize,
}

impl Ring {
    fn push(&mut self, line: String) {
        self.bytes += line.len() + 1;
        self.lines.push_back(line);
        while self.bytes > LOG_BYTES {
            match self.lines.pop_front() {
                Some(old) => self.bytes -= old.len() + 1,
                None => break,
            }
        }
    }

    fn text(&self) -> String {
        self.lines.iter().cloned().collect::<Vec<_>>().join("\n")
    }
}

/// Read a pipe line by line into the ring until it closes. A line longer than the ring is cut.
async fn follow<R: AsyncRead + Unpin>(mut from: R, ring: Arc<Mutex<Ring>>) {
    let mut pending: Vec<u8> = Vec::new();
    let mut chunk = [0u8; 4096];
    loop {
        match from.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => {
                pending.extend_from_slice(&chunk[..n]);
                while let Some(end) = pending.iter().position(|b| *b == b'\n') {
                    let line: Vec<u8> = pending.drain(..=end).collect();
                    ring.lock().push(String::from_utf8_lossy(&line[..line.len() - 1]).into_owned());
                }
                if pending.len() > LOG_BYTES {
                    let line = std::mem::take(&mut pending);
                    ring.lock().push(String::from_utf8_lossy(&line).into_owned());
                }
            }
        }
    }
    if !pending.is_empty() {
        ring.lock().push(String::from_utf8_lossy(&pending).into_owned());
    }
}

/// A port of the loopback that nothing listens on now. Another process could take it before it is used; the service that is given it then
/// fails to start and says so.
pub fn free_port() -> std::io::Result<u16> {
    Ok(std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?.local_addr()?.port())
}

/// A program running in its confinement. Dropping it ends the program and what it started.
pub struct Service {
    child: Child,
    pid: Option<u32>,
    port: u16,
    ring: Arc<Mutex<Ring>>,
}

impl Service {
    /// Start `spec` confined by `native`, which must have been given exactly the port the spec names, and wait until the program listens
    /// on it. When it ends first, or does not listen in time, it is ended and the error says what it printed.
    pub async fn start(native: &Native, spec: ServiceSpec) -> Result<Service, ConfineError> {
        if native.loopback != Some(spec.port) {
            return Err(ConfineError("a service is started with the one port its confinement was given.".into()));
        }
        let mut env: Vec<(String, OsString)> =
            vec![("PORT".into(), spec.port.to_string().into()), ("HOST".into(), "127.0.0.1".into())];
        env.extend(spec.env.iter().cloned());
        let mut command = native.base_command(&spec.program, &spec.args, &spec.cwd, &env)?;
        let mut child =
            command.spawn().map_err(|e| ConfineError(format!("{} could not be started: {e}", spec.program)))?;
        let ring = Arc::new(Mutex::new(Ring::default()));
        if let Some(pipe) = child.stdout.take() {
            tokio::spawn(follow(pipe, ring.clone()));
        }
        if let Some(pipe) = child.stderr.take() {
            tokio::spawn(follow(pipe, ring.clone()));
        }
        let pid = child.id();
        let mut service = Service { child, pid, port: spec.port, ring };
        let address = SocketAddr::from((Ipv4Addr::LOCALHOST, spec.port));
        let started = tokio::time::Instant::now();
        loop {
            if let Ok(Some(status)) = service.child.try_wait() {
                let said = service.logs();
                return Err(ConfineError(format!(
                    "{} ended ({status}) before it listened on port {}.{}",
                    spec.program,
                    spec.port,
                    if said.is_empty() { String::new() } else { format!(" It printed:\n{said}") }
                )));
            }
            let reached = tokio::time::timeout(POLL * 5, tokio::net::TcpStream::connect(address)).await;
            if matches!(reached, Ok(Ok(_))) {
                return Ok(service);
            }
            if started.elapsed() >= spec.ready_within {
                let said = service.logs();
                service.stop().await;
                return Err(ConfineError(format!(
                    "{} did not listen on port {} within {} seconds (it is given PORT and HOST=127.0.0.1 and must use them).{}",
                    spec.program,
                    spec.port,
                    spec.ready_within.as_secs(),
                    if said.is_empty() { String::new() } else { format!(" It printed:\n{said}") }
                )));
            }
            tokio::time::sleep(POLL).await;
        }
    }

    /// The port it listens on.
    pub fn port(&self) -> u16 {
        self.port
    }

    /// The end of what it printed, at most [`LOG_BYTES`].
    pub fn logs(&self) -> String {
        self.ring.lock().text()
    }

    /// Whether the program is still running.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// End the program and what it started: asked to leave first, then made to.
    pub async fn stop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            terminate_group(pid);
            if tokio::time::timeout(TERMINATE_GRACE, self.child.wait()).await.is_err() {
                kill_group(pid);
            }
            // Whatever the program left behind goes with it.
            kill_group(pid);
        }
        let _ = self.child.start_kill();
        let _ = tokio::time::timeout(TERMINATE_GRACE * 3, self.child.wait()).await;
        self.pid = None;
    }
}

impl Drop for Service {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            kill_group(pid);
        }
        let _ = self.child.start_kill();
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use std::time::Instant;

    use super::*;
    use crate::exec::CommandSpec;

    struct World {
        _root: tempfile::TempDir,
        tree: PathBuf,
        data: PathBuf,
    }

    fn world() -> World {
        let root = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(root.path()).unwrap();
        let data = base.join("data");
        let tree = data.join("work/1/tree");
        std::fs::create_dir_all(&tree).unwrap();
        World { _root: root, tree, data }
    }

    fn native(w: &World, port: Option<u16>) -> Native {
        let mut native = Native::new(w.data.join("server"), Vec::new(), false, Some(&w.data))
            .with_own_folders([(w.tree.clone(), true)])
            .unwrap();
        if let Some(port) = port {
            native = native.with_loopback(port);
        }
        native.prepare().unwrap();
        native
    }

    fn command(w: &World, program: &str, args: &[&str]) -> CommandSpec {
        CommandSpec {
            program: program.into(),
            args: args.iter().map(|a| a.to_string()).collect(),
            cwd: w.tree.clone(),
            env: Vec::new(),
            timeout: Duration::from_secs(20),
            max_output: 64 * 1024,
            allow_unconfined: false,
        }
    }

    /// A program that answers on its port as long as it runs: a loop around `nc`, which takes one connection at a time.
    fn listening_on(w: &World, port: u16) -> ServiceSpec {
        ServiceSpec {
            program: "/bin/sh".into(),
            args: vec!["-c".into(), "while true; do nc -l 127.0.0.1 \"$PORT\" < /dev/null; done".into()],
            cwd: w.tree.clone(),
            env: Vec::new(),
            port,
            ready_within: Duration::from_secs(10),
        }
    }

    fn once(port: u16) -> bool {
        std::net::TcpStream::connect_timeout(&SocketAddr::from((Ipv4Addr::LOCALHOST, port)), Duration::from_millis(500))
            .is_ok()
    }

    /// Whether the host gets through to the port: `nc` takes one connection at a time, so there is a moment between two in which nothing
    /// listens, and a few tries are made.
    fn reaches(port: u16) -> bool {
        (0..30).any(|_| {
            once(port) || {
                std::thread::sleep(Duration::from_millis(100));
                false
            }
        })
    }

    #[tokio::test]
    async fn a_program_listens_on_the_port_it_was_given_and_the_host_reaches_it_until_it_is_stopped() {
        let w = world();
        let port = free_port().unwrap();
        let mut service = Service::start(&native(&w, Some(port)), listening_on(&w, port)).await.unwrap();
        assert!(reaches(port) && service.running());
        let pid = service.pid.unwrap();
        service.stop().await;
        assert!(!service.running());
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(!once(port), "the port still answers after the service was stopped");
        // Nothing of the program's group is left.
        // SAFETY: signal 0 only asks whether the group exists.
        assert_ne!(unsafe { libc::kill(-(pid as i32), 0) }, 0, "the process group is still there");
    }

    #[tokio::test]
    async fn dropping_the_handle_ends_the_program_too() {
        let w = world();
        let port = free_port().unwrap();
        let service = Service::start(&native(&w, Some(port)), listening_on(&w, port)).await.unwrap();
        assert!(reaches(port));
        drop(service);
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!once(port), "a dropped service kept listening");
    }

    #[tokio::test]
    async fn it_cannot_listen_on_another_port_or_on_every_address() {
        let w = world();
        let given = free_port().unwrap();
        let other = free_port().unwrap();
        for (what, args) in [
            ("another port", vec!["-c".to_string(), format!("nc -l 127.0.0.1 {other} < /dev/null")]),
            ("every address", vec!["-c".to_string(), format!("nc -l 0.0.0.0 {given} < /dev/null")]),
            ("the port, without naming an address", vec!["-c".to_string(), format!("nc -l {given} < /dev/null")]),
        ] {
            let refs: Vec<&str> = args.iter().map(String::as_str).collect();
            let outcome = native(&w, Some(given)).run(command(&w, "/bin/sh", &refs)).await.unwrap();
            assert_ne!(outcome.exit, Some(0), "it listened on {what}: {outcome:?}");
            assert!(!once(other) && !once(given), "{what} answers from the host");
        }
        // The control: the same program on the given port, on the loopback, listens (the host reaches it).
        let mut ok = Service::start(&native(&w, Some(given)), listening_on(&w, given)).await.unwrap();
        assert!(reaches(given));
        ok.stop().await;
    }

    #[tokio::test]
    async fn without_a_port_it_cannot_listen_at_all() {
        let w = world();
        let port = free_port().unwrap();
        let outcome = native(&w, None)
            .run(command(&w, "/bin/sh", &["-c", &format!("nc -l 127.0.0.1 {port} < /dev/null")]))
            .await
            .unwrap();
        assert_ne!(outcome.exit, Some(0), "{outcome:?}");
    }

    #[tokio::test]
    async fn it_cannot_connect_to_anything_but_its_own_port() {
        let w = world();
        let given = free_port().unwrap();
        // A service of the host on another port of the same loopback (the database, a dev server, anything a person runs).
        let host = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
        host.set_nonblocking(true).unwrap();
        let other = host.local_addr().unwrap().port();
        let url = format!("http://127.0.0.1:{other}/");
        let tried = native(&w, Some(given))
            .run(command(&w, "/usr/bin/curl", &["--silent", "--max-time", "3", &url]))
            .await
            .unwrap();
        assert_ne!(tried.exit, Some(0), "{tried:?}");
        assert!(host.accept().is_err(), "the program reached another service of the host");
        // Nor the network: the connection is refused at once, it does not wait to time out.
        let started = Instant::now();
        let out = native(&w, Some(given))
            .run(command(&w, "/usr/bin/curl", &["--silent", "--max-time", "5", "http://93.184.216.34/"]))
            .await
            .unwrap();
        assert_ne!(out.exit, Some(0), "{out:?}");
        assert_ne!(out.exit, Some(28), "the connection was attempted and waited for instead of being refused: {out:?}");
        assert!(started.elapsed() < Duration::from_secs(4), "{:?}", started.elapsed());
        // The control: its own port is reachable (a host listener on it takes the connection).
        let own = std::net::TcpListener::bind((Ipv4Addr::LOCALHOST, given)).unwrap();
        own.set_nonblocking(true).unwrap();
        let url = format!("http://127.0.0.1:{given}/");
        let _ = native(&w, Some(given))
            .run(command(&w, "/usr/bin/curl", &["--silent", "--max-time", "2", &url]))
            .await
            .unwrap();
        assert!(own.accept().is_ok(), "the program could not reach its own port");
    }

    #[tokio::test]
    async fn a_program_that_ends_or_never_listens_is_an_error_that_says_what_it_printed() {
        let w = world();
        let port = free_port().unwrap();
        let mut ends = listening_on(&w, port);
        ends.args = vec!["-c".into(), "echo boom: no such module; exit 3".into()];
        let said = Service::start(&native(&w, Some(port)), ends).await.err().unwrap().0;
        assert!(said.contains("boom: no such module") && said.contains("before it listened"), "{said}");
        let mut silent = listening_on(&w, port);
        silent.args = vec!["-c".into(), "echo started; sleep 30".into()];
        silent.ready_within = Duration::from_millis(600);
        let said = Service::start(&native(&w, Some(port)), silent).await.err().unwrap().0;
        assert!(said.contains("did not listen") && said.contains("started"), "{said}");
        // A confinement that was given another port is not a confinement for this service.
        let said =
            Service::start(&native(&w, Some(port.wrapping_add(1))), listening_on(&w, port)).await.err().unwrap().0;
        assert!(said.contains("the one port"), "{said}");
    }

    #[test]
    fn what_a_service_printed_is_kept_to_the_end_and_bounded() {
        let mut ring = Ring::default();
        for n in 0..10_000 {
            ring.push(format!("line {n} {}", "x".repeat(40)));
        }
        assert!(
            ring.bytes <= LOG_BYTES + 100
                && ring.text().ends_with("line 9999 xxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxxx")
        );
        assert!(!ring.text().contains("line 0 "));
    }
}

#[cfg(all(test, not(target_os = "macos")))]
mod tests {
    use super::*;

    #[tokio::test]
    async fn where_the_system_cannot_keep_to_one_port_no_program_is_started() {
        let dir = tempfile::tempdir().unwrap();
        let mut native = Native::new(dir.path().join("own"), Vec::new(), false, None).with_loopback(40_000);
        native.prepare().unwrap();
        let spec = ServiceSpec {
            program: if cfg!(windows) { "cmd.exe".into() } else { "/bin/sh".into() },
            args: Vec::new(),
            cwd: dir.path().to_path_buf(),
            env: Vec::new(),
            port: 40_000,
            ready_within: Duration::from_secs(1),
        };
        let said = Service::start(&native, spec).await.err().unwrap().0;
        assert!(said.contains("one port of the loopback"), "{said}");
    }
}
