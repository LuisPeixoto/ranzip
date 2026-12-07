//! Running a program in a container (ADR-0050, ADR-0064), for what the WebAssembly sandbox cannot run, such as a Python wheel
//! with native code: Docker, else Podman. No network, nothing writable but a small `/tmp`, no capabilities, every folder mounted
//! read-only, as the person's own user, and the container is removed whatever happens.

use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::Command;
use tokio_util::sync::CancellationToken;

use crate::runner::{Limits, Outcome, SandboxError, StopReason};

/// Python 3.12 on Debian (glibc), pinned by digest; reviewed with each release.
pub const PYTHON_IMAGE: &str = "python@sha256:5b5fe805d367f8f5a359ded6ab2652b7f9a206453ee6ee789c0045ba6ec15016";

/// The longest an image may take to arrive the first time.
const PULL_TIME: Duration = Duration::from_secs(600);

fn fail(message: impl std::fmt::Display) -> SandboxError {
    SandboxError::Failed(message.to_string())
}

/// Docker, else Podman, when one is on `PATH`.
pub fn container_runtime() -> Option<PathBuf> {
    let find = |name: &str| {
        let file = if cfg!(windows) { format!("{name}.exe") } else { name.to_string() };
        std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(&file)).find(|p| p.is_file())
    };
    find("docker").or_else(|| find("podman"))
}

async fn output_of(runtime: &Path, args: &[&str], time: Duration) -> Result<std::process::Output, SandboxError> {
    let mut command = Command::new(runtime);
    command.args(args).stdin(Stdio::null()).kill_on_drop(true);
    tokio::time::timeout(time, command.output())
        .await
        .map_err(|_| fail("The container program did not answer in time."))?
        .map_err(|e| fail(format!("The container program could not be run: {e}")))
}

/// The processor the containers run on: `x86_64` or `aarch64`.
pub async fn container_arch(runtime: &Path) -> Result<&'static str, SandboxError> {
    let out = output_of(runtime, &["version", "--format", "{{.Server.Arch}}"], Duration::from_secs(30)).await?;
    match String::from_utf8_lossy(&out.stdout).trim() {
        "amd64" | "x86_64" => Ok("x86_64"),
        "arm64" | "aarch64" => Ok("aarch64"),
        _ if !out.status.success() => Err(fail(format!(
            "The container program is not ready: {}",
            String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>()
        ))),
        other => Err(fail(format!("Containers on {other} are not supported."))),
    }
}

/// Whether `image` is here.
pub async fn image_present(runtime: &Path, image: &str) -> Result<bool, SandboxError> {
    Ok(output_of(runtime, &["image", "inspect", image], Duration::from_secs(60)).await?.status.success())
}

/// Fetch `image` unless it is here already. Done outside a program's time limit.
pub async fn ensure_image(runtime: &Path, image: &str) -> Result<(), SandboxError> {
    if image_present(runtime, image).await? {
        return Ok(());
    }
    let out = output_of(runtime, &["pull", "--quiet", image], PULL_TIME).await?;
    if out.status.success() {
        Ok(())
    } else {
        Err(fail(format!(
            "The container image could not be fetched: {}",
            String::from_utf8_lossy(&out.stderr).trim().chars().take(300).collect::<String>()
        )))
    }
}

/// What to run in a container.
#[derive(Clone, Debug)]
pub struct ContainerRun {
    /// The image, pinned by digest.
    pub image: String,
    /// The program and its arguments, as written (no shell).
    pub command: Vec<String>,
    /// Folders to show read-only, each at a path inside.
    pub mounts: Vec<(PathBuf, String)>,
    /// Variables of the program.
    pub env: Vec<(String, String)>,
    /// Text for its standard input.
    pub stdin: Option<String>,
}

/// The user and group to run as: whoever owns `folder`, so what is mounted can be read.
#[cfg(unix)]
fn owner(folder: &Path) -> Option<String> {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(folder).ok().map(|m| format!("{}:{}", m.uid(), m.gid()))
}

#[cfg(not(unix))]
fn owner(_folder: &Path) -> Option<String> {
    None
}

/// The arguments after the container program.
fn arguments(runtime: &Path, name: &str, run: &ContainerRun, limits: &Limits) -> Vec<String> {
    let memory = limits.memory_bytes.max(512 * 1024 * 1024);
    let mut out: Vec<String> = [
        "run",
        "--rm",
        "-i",
        "--init",
        "--network",
        "none",
        "--read-only",
        "--cap-drop",
        "ALL",
        "--security-opt",
        "no-new-privileges",
        "--pids-limit",
        "128",
        "--cpus",
        "1",
        "--tmpfs",
        "/tmp:rw,size=64m",
        "-w",
        "/tmp",
    ]
    .map(str::to_string)
    .to_vec();
    out.extend(["--name".into(), name.to_string(), "--memory".into(), format!("{}m", memory / 1024 / 1024)]);
    // Files stay readable by the program; Podman maps the user by itself.
    if runtime.file_stem().is_some_and(|n| n == "docker")
        && let Some(user) = run.mounts.first().and_then(|(host, _)| owner(host))
    {
        out.extend(["--user".into(), user]);
    }
    for (host, inside) in &run.mounts {
        let host = host.display().to_string();
        let host = host.strip_prefix(r"\\?\").unwrap_or(&host);
        out.extend(["-v".into(), format!("{host}:{inside}:ro")]);
    }
    for (key, value) in &run.env {
        out.extend(["-e".into(), format!("{key}={value}")]);
    }
    out.push(run.image.clone());
    out.extend(run.command.iter().cloned());
    out
}

fn container_name() -> String {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    format!("ranzip-run-{}-{nanos:x}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed))
}

/// Read a stream up to `limit` bytes; `Err` carries what fit when there was more.
async fn bounded(mut from: impl AsyncRead + Unpin, limit: usize) -> Result<Vec<u8>, Vec<u8>> {
    let mut out = Vec::new();
    let mut buffer = [0u8; 8 * 1024];
    loop {
        match from.read(&mut buffer).await {
            Ok(0) | Err(_) => return Ok(out),
            Ok(n) => {
                let room = limit.saturating_sub(out.len());
                out.extend_from_slice(&buffer[..n.min(room)]);
                if n > room {
                    return Err(out);
                }
            }
        }
    }
}

/// Run a program in a new container, within `limits` of time, memory and output.
pub async fn run_container(
    runtime: &Path,
    mut run: ContainerRun,
    limits: Limits,
    cancel: &CancellationToken,
) -> Result<Outcome, SandboxError> {
    // A container program that runs in a virtual machine sees real folders only: through a link (macOS's `/var`) it would show
    // an empty one.
    for (host, _) in &mut run.mounts {
        *host = std::fs::canonicalize(&host)
            .map_err(|e| fail(format!("A folder for the container could not be found: {e}")))?;
    }
    let name = container_name();
    let started = Instant::now();
    let mut command = Command::new(runtime);
    command
        .args(arguments(runtime, &name, &run, &limits))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true);
    let mut child = command.spawn().map_err(|e| fail(format!("The container program could not be run: {e}")))?;
    if let Some(mut stdin) = child.stdin.take() {
        let input = run.stdin.clone().unwrap_or_default();
        tokio::spawn(async move {
            let _ = stdin.write_all(input.as_bytes()).await;
        });
    }
    let stdout = child.stdout.take().ok_or_else(|| fail("no output"))?;
    let stderr = child.stderr.take().ok_or_else(|| fail("no error output"))?;
    let out = tokio::spawn(bounded(stdout, limits.output_bytes));
    let err = tokio::spawn(bounded(stderr, limits.output_bytes));
    let mut stopped = None;
    let status = tokio::select! {
        status = child.wait() => Some(status.map_err(fail)?),
        _ = tokio::time::sleep(limits.time) => { stopped = Some(StopReason::Time); None }
        _ = cancel.cancelled() => { stopped = Some(StopReason::Cancelled); None }
    };
    if status.is_none() {
        // Removing the container ends the program; ending the client alone would leave it running.
        let _ = output_of(runtime, &["rm", "-f", &name], Duration::from_secs(30)).await;
        let _ = child.kill().await;
    }
    let text = |read: Result<Vec<u8>, Vec<u8>>, stopped: &mut Option<StopReason>| {
        let bytes = read.unwrap_or_else(|cut| {
            stopped.get_or_insert(StopReason::Output);
            cut
        });
        String::from_utf8_lossy(&bytes).into_owned()
    };
    let stdout = text(out.await.map_err(fail)?, &mut stopped);
    let stderr = text(err.await.map_err(fail)?, &mut stopped);
    let exit_code = status.and_then(|s| s.code()).unwrap_or(-1);
    // 125 to 127 are the container program's own failures: say them as such.
    if (125..=127).contains(&exit_code) && stdout.is_empty() {
        return Err(fail(format!("The container could not run the program: {}", stderr.trim())));
    }
    Ok(Outcome { stdout, stderr, exit_code, stopped, elapsed: started.elapsed() })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_container_has_no_network_no_capabilities_and_only_reads_its_folders() {
        let run = ContainerRun {
            image: PYTHON_IMAGE.into(),
            command: vec!["python".into(), "/skill/x.py".into(), "--a b".into()],
            mounts: vec![(PathBuf::from("/data/skill"), "/skill".into())],
            env: vec![("PYTHONPATH".into(), "/packages/python".into())],
            stdin: None,
        };
        let args = arguments(Path::new("podman"), "n", &run, &Limits::default());
        let line = args.join(" ");
        for wanted in
            ["--network none", "--read-only", "--cap-drop ALL", "no-new-privileges", "-v /data/skill:/skill:ro", "--rm"]
        {
            assert!(line.contains(wanted), "{wanted}: {line}");
        }
        assert_eq!(&args[args.len() - 3..], ["python", "/skill/x.py", "--a b"], "arguments are passed as they are");
        assert!(!line.contains("--user"), "podman maps the user itself");
        assert!(PYTHON_IMAGE.split_once("@sha256:").is_some_and(|(_, d)| d.len() == 64), "pinned by digest");
    }
}
