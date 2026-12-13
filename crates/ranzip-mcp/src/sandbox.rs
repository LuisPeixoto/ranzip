//! The sandbox of a local (stdio) MCP server (ADR-0050): what it may read, write and reach, enforced by the operating system or by a
//! container.
//!
//! The operating system's part (Seatbelt, Landlock and seccomp, the Job Object) lives in [`ranzip_sandbox::confine`] and is shared with the
//! commands a piece of work runs; this module adds what only a server needs: where it runs (natively or in a container) and the
//! container's arguments.

use std::path::{Path, PathBuf};

use ranzip_core::{SandboxMode, ServerSandbox};
use ranzip_sandbox::confine::Native;
use tokio::process::Command;

use crate::error::McpError;

pub use ranzip_sandbox::confine::{Enforced, enforced, find_program};

impl From<ranzip_sandbox::confine::ConfineError> for McpError {
    fn from(e: ranzip_sandbox::confine::ConfineError) -> Self {
        McpError::Spawn(e.0)
    }
}

/// The images a container runs servers in, pinned by digest and reviewed with each release (read from the registries on 2026-11-28).
pub const NODE_IMAGE: &str = "node:22-alpine@sha256:1314fb30ec37592d5845e5a160d522c0e680972aa534549940b8d73bde88481a";
/// Python with `uv` and `uvx`.
pub const UV_IMAGE: &str =
    "ghcr.io/astral-sh/uv:python3.12-alpine@sha256:b6bb7deef90d036429b6e38719c5e77b82d09f799e5d6e6f9a5ce1f8aebdbe2e";

/// Where the server's own folder is inside a container.
const CONTAINER_HOME: &str = "/home/server";

/// The program a command stands for inside a container and the image that has it, or `None` for a command containers do not run.
pub fn container_launcher(command: &str) -> Option<(String, &'static str)> {
    let name = command.rsplit(['/', '\\']).next().unwrap_or(command).to_ascii_lowercase();
    let name = name.strip_suffix(".cmd").or_else(|| name.strip_suffix(".exe")).unwrap_or(&name).to_string();
    let image = match name.as_str() {
        "npx" | "node" => NODE_IMAGE,
        "uvx" | "uv" | "python" | "python3" => UV_IMAGE,
        _ => return None,
    };
    Some((name, image))
}

pub use ranzip_sandbox::container::container_runtime;

/// How a server runs in a container.
#[derive(Clone, Debug)]
pub struct ContainerPlan {
    /// The container program.
    pub runtime: PathBuf,
    /// The program inside the container.
    pub program: String,
    /// The image it runs in, by digest.
    pub image: &'static str,
    /// The name of the container, so it can be removed when the server stops.
    pub name: String,
}

/// A name no other start of a server uses.
fn container_name() -> String {
    use std::sync::atomic::{AtomicU64, Ordering};
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("ranzip-mcp-{}-{}-{:x}", std::process::id(), COUNT.fetch_add(1, Ordering::Relaxed), nanos as u64)
}

/// What a confined server may touch, and where it runs.
#[derive(Clone, Debug)]
pub struct Confinement {
    /// What the operating system enforces.
    pub native: Native,
    /// Run it in a container instead of with the operating system's own restrictions.
    pub container: Option<ContainerPlan>,
}

impl Confinement {
    /// The confinement `sandbox` asks for the server started with `command`, or `None` when it is not confined. `data_home` is
    /// Ranzip's data folder. A container needs a container program and a launcher it knows; without them the server is refused, never
    /// started unconfined.
    pub fn of(
        sandbox: &ServerSandbox,
        command: &str,
        server_dir: PathBuf,
        data_home: Option<&Path>,
    ) -> Result<Option<Confinement>, McpError> {
        let container = match sandbox.mode {
            SandboxMode::Off => return Ok(None),
            SandboxMode::Native => None,
            SandboxMode::Container => {
                let (program, image) = container_launcher(command).ok_or_else(|| {
                    McpError::Spawn(format!(
                        "a container runs servers started with npx, node, uvx, uv or python; “{command}” needs the native sandbox or none"
                    ))
                })?;
                let runtime = container_runtime().ok_or_else(|| {
                    McpError::Spawn(
                        "the server is set to run in a container, and neither docker nor podman was found. Install one, or choose another sandbox."
                            .into(),
                    )
                })?;
                Some(ContainerPlan { runtime, program, image, name: container_name() })
            }
        };
        let folders = sandbox.folders.iter().map(|f| (PathBuf::from(&f.path), f.write)).collect();
        let native = Native::new(server_dir, folders, sandbox.network, data_home);
        Ok(Some(Confinement { native, container }))
    }

    /// The variables that put the server's home, temporary files and caches in its own folder. Variables a person gave the server are set
    /// after these and win.
    pub fn environment(&self) -> Vec<(&'static str, PathBuf)> {
        // The container program keeps the environment it needs; the server's own variables are set inside the container.
        if self.container.is_some() { Vec::new() } else { self.native.environment() }
    }

    /// Make the folders [`environment`](Self::environment) names.
    pub fn prepare(&mut self) -> Result<(), McpError> {
        Ok(self.native.prepare()?)
    }

    /// The server's own folder.
    pub fn server_dir(&self) -> &Path {
        &self.native.own_dir
    }

    /// The command that runs `program` confined. `program` is the file that was found for the name a person wrote (unused in a
    /// container, which has its own). `forward` names the variables a container has to hand to the server; their values stay in the
    /// environment of the command and are never written on its command line.
    pub fn command(&self, program: &Path, args: &[String], forward: &[String]) -> Result<Command, McpError> {
        match &self.container {
            Some(plan) => {
                // A container is given whole folders, so one that holds a private place cannot be mounted.
                self.native.refuse_mounts()?;
                let mut command = Command::new(&plan.runtime);
                command.args(self.container_arguments(plan, args, forward));
                Ok(command)
            }
            None => Ok(self.native.command(program, args)?),
        }
    }

    /// The arguments after the container program.
    fn container_arguments(&self, plan: &ContainerPlan, args: &[String], forward: &[String]) -> Vec<String> {
        let text = |p: &Path| p.display().to_string();
        let mut out: Vec<String> = [
            "run",
            "--rm",
            "-i",
            "--init",
            "--read-only",
            "--cap-drop",
            "ALL",
            "--security-opt",
            "no-new-privileges",
            "--pids-limit",
            "256",
            "--memory",
            "2g",
            "--tmpfs",
            "/tmp:rw,exec,size=512m",
        ]
        .map(str::to_string)
        .to_vec();
        out.extend(["--name".into(), plan.name.clone()]);
        out.extend(["--network".into(), if self.native.network { "bridge" } else { "none" }.into()]);
        // Files the server writes in a given folder stay the person's own.
        #[cfg(unix)]
        if plan.runtime.file_name().is_some_and(|n| n == "docker") {
            // SAFETY: both calls only read the ids of this process.
            let (user, group) = unsafe { (libc::getuid(), libc::getgid()) };
            out.extend(["--user".into(), format!("{user}:{group}")]);
        }
        out.extend(["-v".into(), format!("{}:{CONTAINER_HOME}", text(&self.native.own_dir))]);
        out.extend(["-w".into(), CONTAINER_HOME.into()]);
        // A folder keeps its path inside, so the arguments that name it still mean it. A Windows path cannot be a path inside, so there
        // the folder is mounted elsewhere and the arguments naming it are changed to match.
        let inside: Vec<(String, String, bool)> = self
            .native
            .folders
            .iter()
            .enumerate()
            .map(|(i, (path, write))| {
                let host = text(path);
                let host = host.strip_prefix(r"\\?\").unwrap_or(&host).to_string();
                let target = if cfg!(windows) { format!("/folders/{i}") } else { host.clone() };
                (host, target, *write)
            })
            .collect();
        for (host, target, write) in &inside {
            out.extend(["-v".into(), format!("{host}:{target}{}", if *write { "" } else { ":ro" })]);
        }
        for (name, value) in [
            ("HOME", CONTAINER_HOME.to_string()),
            ("npm_config_cache", format!("{CONTAINER_HOME}/cache/npm")),
            ("UV_CACHE_DIR", format!("{CONTAINER_HOME}/cache/uv")),
            ("XDG_CACHE_HOME", format!("{CONTAINER_HOME}/cache")),
        ] {
            out.extend(["-e".into(), format!("{name}={value}")]);
        }
        for name in forward {
            out.extend(["-e".into(), name.clone()]);
        }
        out.push(plan.image.to_string());
        out.push(plan.program.clone());
        out.extend(args.iter().map(|arg| {
            inside.iter().find(|(host, _, _)| host == arg).map_or_else(|| arg.clone(), |(_, target, _)| target.clone())
        }));
        out
    }

    /// The command that removes the container, when there is one: ending the container program does not end the container.
    pub fn cleanup(&self) -> Option<(PathBuf, Vec<String>)> {
        self.container.as_ref().map(|plan| (plan.runtime.clone(), vec!["rm".into(), "-f".into(), plan.name.clone()]))
    }
}
#[cfg(test)]
mod tests {
    use ranzip_core::SandboxFolder;

    use super::*;

    fn sandbox(mode: SandboxMode) -> ServerSandbox {
        ServerSandbox {
            mode,
            network: false,
            folders: vec![SandboxFolder { path: std::env::temp_dir().display().to_string(), write: true }],
        }
    }

    #[test]
    fn only_a_native_sandbox_confines_and_credentials_and_the_data_folder_are_always_refused() {
        let own = std::env::temp_dir().join("ranzip-sandbox-test");
        assert!(Confinement::of(&sandbox(SandboxMode::Off), "node", own.clone(), None).unwrap().is_none());
        let data = std::env::temp_dir().join("ranzip-data");
        let confined = Confinement::of(&sandbox(SandboxMode::Native), "node", own, Some(&data)).unwrap().unwrap();
        assert!(confined.native.private.iter().any(|p| p.ends_with("ranzip-data")), "{:?}", confined.native.private);
        if std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).is_some() {
            assert!(confined.native.private.iter().any(|p| p.ends_with(".ssh")), "{:?}", confined.native.private);
        }
        assert!(confined.native.folders.len() == 1 && confined.native.folders[0].1 && !confined.native.network);
    }

    #[test]
    fn a_container_is_read_only_without_capabilities_and_gets_only_what_was_given() {
        assert_eq!(container_launcher("npx").map(|(p, i)| (p, i == NODE_IMAGE)), Some(("npx".into(), true)));
        assert_eq!(container_launcher("C:\\x\\UVX.EXE").map(|(p, i)| (p, i == UV_IMAGE)), Some(("uvx".into(), true)));
        assert!(container_launcher("./my-server").is_none() && container_launcher("sh").is_none());
        for image in [NODE_IMAGE, UV_IMAGE] {
            let (_, digest) = image.split_once("@sha256:").expect("pinned by digest");
            assert!(digest.len() == 64 && digest.bytes().all(|b| b.is_ascii_hexdigit()), "{image}");
        }
        let given = if cfg!(windows) { r"C:\data" } else { "/data/given" };
        let plan = ContainerPlan {
            runtime: "/usr/bin/docker".into(),
            program: "npx".into(),
            image: NODE_IMAGE,
            name: "ranzip-mcp-1".into(),
        };
        let c = Confinement {
            native: Native {
                own_dir: "/ranzip/mcp/1".into(),
                folders: vec![(given.into(), false)],
                network: false,
                private: vec![],
                user_data: vec![],
                home: None,
                own: Vec::new(),
                sealed: Vec::new(),
                loopback: None,
                browser: false,
            },
            container: Some(plan.clone()),
        };
        let args =
            c.container_arguments(&plan, &["-y".into(), "pkg@1.0.0".into(), given.into()], &["API_TOKEN".into()]);
        let line = args.join(" ");
        for must in [
            "run --rm -i --init --read-only --cap-drop ALL --security-opt no-new-privileges",
            "--network none",
            "--name ranzip-mcp-1",
            "-v /ranzip/mcp/1:/home/server",
            "-e API_TOKEN",
        ] {
            assert!(line.contains(must), "{must} in {line}");
        }
        // The folder is mounted read-only, the image is the pinned one and the argument naming the folder points inside.
        let inside = if cfg!(windows) { "/folders/0" } else { given };
        assert!(args.contains(&format!("{given}:{inside}:ro")), "{line}");
        assert_eq!(&args[args.len() - 5..], [NODE_IMAGE, "npx", "-y", "pkg@1.0.0", inside], "{line}");
        assert!(!line.contains("API_TOKEN="), "a value is never written on the command line");
        assert_eq!(
            c.cleanup(),
            Some((PathBuf::from("/usr/bin/docker"), vec!["rm".into(), "-f".into(), "ranzip-mcp-1".into()]))
        );
    }
}
