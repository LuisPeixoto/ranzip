//! What the operating system lets a child process touch, enforced by the system and not by the program (ADR-0050, ADR-0094).
//!
//! - **macOS:** a Seatbelt profile run through `sandbox-exec`.
//! - **Linux:** Landlock for files and a seccomp filter for sockets, applied in the child before the program starts.
//! - **Windows:** only the Job Object's limits ([`crate::job`]). Files and the network are **not** confined, and the interface says so.
//!
//! The process gets a folder of its own as its home, so a package manager keeps its cache there. It can read the system and the
//! language toolchains it runs on, the folders a person gave it, and nothing else of the person's; it can write only in its own folder
//! and the folders given for writing. Credential folders and Ranzip's data are refused even when a wider folder would include them.
//! Local services reached over Unix sockets (the keyring, the Docker socket, the SSH agent) are refused too.
//!
//! Local MCP servers (`ranzip-mcp`) and the commands of a piece of work run through this one module.

use std::path::{Path, PathBuf};

use tokio::process::Command;

/// Why a process could not be confined. The sentence says what to do about it.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
#[error("{0}")]
pub struct ConfineError(pub String);

/// Folders under a home that hold credentials. Never readable by a confined server.
const CREDENTIALS: &[&str] = &[
    ".ssh",
    ".aws",
    ".gnupg",
    ".kube",
    ".docker",
    ".azure",
    ".config/gcloud",
    ".config/gh",
    ".netrc",
    ".git-credentials",
    ".npmrc",
    ".pypirc",
    "Library/Keychains",
    "Library/Cookies",
    ".local/share/keyrings",
    "AppData/Roaming/GitHub CLI",
    "AppData/Roaming/gcloud",
    "AppData/Roaming/Microsoft/Credentials",
    "AppData/Local/Microsoft/Credentials",
];

/// Folders under a home where language toolchains live. A server written for Node or Python cannot start without reading them.
#[cfg(any(target_os = "macos", target_os = "linux"))]
const TOOLCHAINS: &[&str] = &[
    ".nvm",
    ".volta",
    ".fnm",
    ".asdf",
    ".pyenv",
    ".rbenv",
    ".bun",
    ".deno",
    ".npm-global",
    ".local/bin",
    ".local/share/uv",
    ".local/share/mise",
    ".local/share/fnm",
    ".cargo/bin",
    "Library/pnpm",
    "n",
];

/// Where the compilers a build runs live, readable by the commands of a piece of work and never writable.
const BUILD_TOOLCHAINS: &[&str] = &[".rustup"];

/// What this operating system enforces of a [`Native`], so nothing is promised that is not done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Enforced {
    /// Files outside what is allowed cannot be read or written.
    pub files: bool,
    /// With the network off, connections cannot be opened.
    pub network: bool,
    /// Credential folders and Ranzip's data cannot be read, and local services over Unix sockets cannot be reached.
    pub credentials: bool,
    /// What the server starts ends with it.
    pub processes: bool,
    /// A process can be given one port of the loopback and nothing else of the network.
    pub loopback: bool,
}

/// What native confinement enforces on this computer.
///
/// The answer comes from trying the confinement once, not from the operating system's name: a Linux kernel without Landlock, a macOS
/// whose `sandbox-exec` is gone or that is already inside a sandbox, and Windows all answer "nothing is kept", and a command there
/// is never run on the strength of "it can only touch its copy".
pub fn enforced() -> Enforced {
    static PROBE: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    enforced_with(*PROBE.get_or_init(probe))
}

/// What confinement enforces when the probe found it `available`. Split from [`enforced`] so a test can ask about a system that
/// cannot confine without being on one.
pub fn enforced_with(available: bool) -> Enforced {
    Enforced {
        files: available,
        network: available,
        credentials: available,
        processes: true,
        loopback: available && cfg!(target_os = "macos"),
    }
}

/// Whether this system really confines a process: it starts one under the same kind of rules a command gets and sees it run.
fn probe() -> bool {
    #[cfg(target_os = "macos")]
    {
        let launcher = Path::new("/usr/bin/sandbox-exec");
        launcher.is_file()
            && std::process::Command::new(launcher)
                .args(["-p", "(version 1)(allow default)(deny network*)", "/usr/bin/true"])
                .stdin(std::process::Stdio::null())
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .is_ok_and(|status| status.success())
    }
    #[cfg(target_os = "linux")]
    {
        platform::kernel_can_confine()
    }
    #[cfg(not(any(target_os = "macos", target_os = "linux")))]
    {
        false
    }
}

fn real(path: &Path) -> PathBuf {
    std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

/// `path` with the links on its way followed, also when what it names does not exist yet.
fn resolved(path: &Path) -> PathBuf {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Ok(found) = std::fs::canonicalize(at) {
            return rest.iter().rev().fold(found, |path, name| path.join(name));
        }
        match (at.parent(), at.file_name()) {
            (Some(parent), Some(name)) => {
                rest.push(name);
                at = parent;
            }
            _ => return path.to_path_buf(),
        }
    }
}

/// Where local services listen: the SSH agent, the session's keyring, Docker. A native sandbox refuses their sockets, but a container
/// connects to any socket it is given, so it is never given a folder that holds one.
fn service_places() -> Vec<PathBuf> {
    ["SSH_AUTH_SOCK", "XDG_RUNTIME_DIR"]
        .iter()
        .filter_map(std::env::var_os)
        .map(PathBuf::from)
        .filter(|path| path.is_absolute())
        .chain(["/run/user", "/run/docker.sock", "/var/run/docker.sock"].map(PathBuf::from))
        .collect()
}

fn user_home() -> Option<PathBuf> {
    std::env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// Why a process cannot be given the loopback where the system cannot keep it to one port.
#[cfg(not(target_os = "macos"))]
fn no_loopback() -> ConfineError {
    ConfineError(
        "this system cannot give a program one port of the loopback and nothing else of the network, so the program was not started."
            .into(),
    )
}

/// What a confined process may touch.
#[derive(Clone, Debug)]
pub struct Native {
    /// Its own folder: its home, temporary files and package caches.
    pub own_dir: PathBuf,
    /// Folders given by a person, and whether it may write in them.
    pub folders: Vec<(PathBuf, bool)>,
    /// Whether it may open network connections.
    pub network: bool,
    /// Refused whatever else allows them: credential folders and Ranzip's data.
    pub private: Vec<PathBuf>,
    /// Where a person's files live. Not readable except for what is allowed above (macOS; Linux refuses everything not listed).
    pub user_data: Vec<PathBuf>,
    /// The person's home, where toolchains are looked for.
    pub home: Option<PathBuf>,
    /// Folders Ranzip itself made for this process (a copy of a repository to work in, its caches), and whether it may write in them.
    /// Unlike `folders` they stay allowed even inside a refused folder: the copy lives in Ranzip's own data folder.
    pub own: Vec<(PathBuf, bool)>,
    /// Places inside the folders above that stay read-only (the `.git` folder of a copy): what a process wrote there would run, outside
    /// any sandbox, the next time a person's git or editor opened the folder. Enforced where the system can say it (macOS); elsewhere
    /// the caller has to look after the process (see `exec_tool`).
    pub sealed: Vec<PathBuf>,
    /// The one port on this computer's loopback the process may listen on, and be reached on, when the network is otherwise off
    /// (ADR-0108): a web application a browser of the same work visits. Nothing else: not another port, not another address, not the
    /// network. Only where [`Enforced::loopback`] says the system keeps to it.
    pub loopback: Option<u16>,
    /// The process is a browser of Ranzip's own, started by Ranzip and driven only by it: it keeps the same files and network, and is let
    /// use the system services a browser needs to run (a browser does not start without them) and make its own sockets in its own
    /// folder. Never set for a program an agent names.
    pub browser: bool,
}

impl Native {
    /// The confinement of a process that may touch `folders`, with the credential folders of the person and `data_home` (Ranzip's
    /// data folder) always refused.
    pub fn new(own_dir: PathBuf, folders: Vec<(PathBuf, bool)>, network: bool, data_home: Option<&Path>) -> Native {
        let home = user_home().map(|h| real(&h));
        let mut private: Vec<PathBuf> = home.iter().flat_map(|h| CREDENTIALS.iter().map(move |c| h.join(c))).collect();
        private.extend(data_home.map(real));
        let mut user_data: Vec<PathBuf> = home.clone().into_iter().collect();
        if cfg!(target_os = "macos") {
            user_data.extend(["/Users", "/Volumes"].map(PathBuf::from));
        }
        let folders = folders.into_iter().map(|(path, write)| (real(&path), write)).collect();
        Native {
            own_dir,
            folders,
            network,
            private,
            user_data,
            home,
            own: Vec::new(),
            sealed: Vec::new(),
            loopback: None,
            browser: false,
        }
    }

    /// Let the process listen on `port` of the loopback, and be reached there, and nothing else of the network. Where the system cannot
    /// keep to that, [`command`](Native::command) refuses, so a process is never started with more than it was given.
    pub fn with_loopback(mut self, port: u16) -> Native {
        self.network = false;
        self.loopback = Some(port);
        self
    }

    /// Mark the process as a browser of Ranzip's own (see [`browser`](Native::browser)).
    pub fn for_browser(mut self) -> Native {
        self.browser = true;
        self
    }

    /// Add folders Ranzip made for this process, and whether it may write in them (see [`own`](Native::own)).
    ///
    /// They are allowed after the refusal of the private folders, so each one is checked first: it must exist, be an absolute path
    /// without `..`, and neither be nor contain a private folder or the person's home. A writable folder does not make a read-only one
    /// inside it read-only again.
    pub fn with_own_folders(
        mut self,
        folders: impl IntoIterator<Item = (PathBuf, bool)>,
    ) -> Result<Native, ConfineError> {
        for (path, write) in folders {
            let refuse =
                |why: &str| ConfineError(format!("“{}” cannot be a folder of its own: {why}.", path.display()));
            if !path.is_absolute() || path.components().any(|c| matches!(c, std::path::Component::ParentDir)) {
                return Err(refuse("it must be an absolute path without “..”"));
            }
            if path.to_string_lossy().contains(['\n', '\0']) {
                return Err(refuse("its name has a line break"));
            }
            let path = std::fs::canonicalize(&path).map_err(|_| refuse("it does not exist"))?;
            if self.private_places().iter().chain(&self.home).any(|refused| refused.starts_with(&path)) {
                return Err(refuse("it is, or holds, a folder that is never shared"));
            }
            self.own.push((path, write));
        }
        Ok(self)
    }

    /// The private places by their names and by where their links lead: `~/.ssh` kept among a person's dotfiles is as private there.
    fn private_places(&self) -> Vec<PathBuf> {
        let mut places = self.private.clone();
        // A place linked to a device (`~/.netrc` thrown into `/dev/null`) is not followed: refusing the device would break the program.
        let followed = self.private.iter().map(|path| resolved(path));
        places.extend(followed.filter(|path| !path.starts_with("/dev") && !self.private.contains(path)));
        places
    }

    /// Refuse a folder a person gave that is, holds or sits in a credential folder or Ranzip's data, for Linux, where Landlock only
    /// ever adds to what is allowed. macOS does not need it: its profile refuses the private places after it allows the folders.
    pub fn refuse_exposed(&self) -> Result<(), ConfineError> {
        self.refuse_folders_holding(&self.private_places())
    }

    /// The same for a container, which is given whole folders on every system, and the folders where local services listen.
    pub fn refuse_mounts(&self) -> Result<(), ConfineError> {
        let mut places = self.private_places();
        places.extend(service_places().into_iter().flat_map(|path| [resolved(&path), path]));
        self.refuse_folders_holding(&places)
    }

    fn refuse_folders_holding(&self, places: &[PathBuf]) -> Result<(), ConfineError> {
        let opens = |folder: &Path| places.iter().any(|p| p.starts_with(folder) || folder.starts_with(p));
        match self.folders.iter().find(|(folder, _)| opens(folder)) {
            Some((folder, _)) => Err(ConfineError(format!(
                "“{}” holds, or is inside, a folder of credentials, of Ranzip's data or of a local service, and this sandbox cannot keep that part closed. Give the server a narrower folder.",
                folder.display()
            ))),
            None => Ok(()),
        }
    }

    /// Keep these places read-only although they are inside a folder the process may write in. They must be inside one.
    #[must_use]
    pub fn with_sealed(mut self, places: impl IntoIterator<Item = PathBuf>) -> Native {
        self.sealed.extend(places.into_iter().filter(|p| p.exists()).map(|p| real(&p)));
        self
    }

    /// Let the process read the folders a build needs to find its compilers (Rust's toolchains), which a server does not need.
    #[must_use]
    pub fn with_build_toolchains(mut self) -> Native {
        let found: Vec<(PathBuf, bool)> = self
            .home
            .iter()
            .flat_map(|h| BUILD_TOOLCHAINS.iter().map(move |t| h.join(t)))
            .filter(|p| p.exists())
            .map(|p| (real(&p), false))
            .collect();
        self.folders.extend(found);
        self
    }

    /// The variables that put the process's home, temporary files and caches in its own folder. Variables a person gave it are set
    /// after these and win.
    pub fn environment(&self) -> Vec<(&'static str, PathBuf)> {
        if !enforced().files {
            return Vec::new();
        }
        let own = &self.own_dir;
        vec![
            ("HOME", own.clone()),
            ("TMPDIR", own.join("tmp")),
            ("XDG_CACHE_HOME", own.join("cache")),
            ("XDG_CONFIG_HOME", own.join("config")),
            ("XDG_DATA_HOME", own.join("data")),
            ("npm_config_cache", own.join("cache/npm")),
            ("UV_CACHE_DIR", own.join("cache/uv")),
        ]
    }

    /// Make the folders [`environment`](Self::environment) names.
    pub fn prepare(&mut self) -> Result<(), ConfineError> {
        let cannot = |e: std::io::Error| ConfineError(format!("the server's own folder could not be made: {e}"));
        for part in ["tmp", "cache", "config", "data"] {
            std::fs::create_dir_all(self.own_dir.join(part)).map_err(cannot)?;
        }
        self.own_dir = std::fs::canonicalize(&self.own_dir).map_err(cannot)?;
        Ok(())
    }

    /// The toolchain folders of the person that exist, and the folders the program itself sits in.
    #[cfg(any(target_os = "macos", target_os = "linux"))]
    fn toolchains(&self, program: &Path) -> Vec<PathBuf> {
        let mut found: Vec<PathBuf> =
            self.home.iter().flat_map(|h| TOOLCHAINS.iter().map(move |t| h.join(t))).filter(|p| p.exists()).collect();
        for path in [program.to_path_buf(), real(program)] {
            match path.parent() {
                // A program that sits right in a home or at the top of the disk gets only itself, not everything beside it.
                Some(parent) if parent.parent().is_some() && !self.user_data.iter().any(|u| u == parent) => {
                    found.push(parent.to_path_buf());
                }
                _ => found.push(path.clone()),
            }
        }
        // Whatever sits beside the program may be read, but never a folder that holds credentials or Ranzip's data.
        let private = self.private_places();
        found.retain(|f| !private.iter().any(|refused| refused.starts_with(f) || f.starts_with(refused)));
        found
    }

    /// The command that runs `program` confined. `program` is the file that was found for the name a person wrote.
    pub fn command(&self, program: &Path, args: &[String]) -> Result<Command, ConfineError> {
        platform::command(self, program, args)
    }
}

/// The file a command name stands for: itself when it has a folder in it, else the first match on `PATH`.
pub fn find_program(name: &str, cwd: Option<&Path>) -> Option<PathBuf> {
    let path = Path::new(name);
    if path.components().count() > 1 {
        let full = match cwd {
            Some(cwd) if path.is_relative() => cwd.join(path),
            _ => path.to_path_buf(),
        };
        return full.is_file().then_some(full);
    }
    std::env::split_paths(&std::env::var_os("PATH")?).map(|dir| dir.join(name)).find(|p| p.is_file())
}

#[cfg(target_os = "macos")]
mod platform {
    use super::*;

    /// A path as a Seatbelt string. Paths with a quote or a newline were refused when they were chosen; they are escaped all the same.
    fn quoted(path: &Path) -> String {
        format!("\"{}\"", path.to_string_lossy().replace('\\', "\\\\").replace('"', "\\\"").replace('\n', ""))
    }

    /// The folders a browser makes in the system's temporary folder for the lock on its profile: Chrome, Chromium and Edge name theirs.
    const BROWSER_LOCKS: &str =
        r"^/private/var/folders/[^/]+/[^/]+/T/(com\.google\.Chrome|org\.chromium\.Chromium|com\.microsoft\.Edge)[^/]*";

    fn subpaths(paths: &[PathBuf]) -> String {
        paths.iter().map(|p| format!(" (subpath {})", quoted(p))).collect()
    }

    /// The profile. Later rules win over earlier ones, which is what lets a refusal inside an allowed folder, and the server's own
    /// folder inside Ranzip's refused data folder, both hold.
    pub(super) fn profile(c: &Native, program: &Path) -> String {
        let writable: Vec<PathBuf> = std::iter::once(c.own_dir.clone())
            .chain(c.folders.iter().chain(&c.own).filter(|(_, write)| *write).map(|(p, _)| p.clone()))
            .collect();
        let readable: Vec<PathBuf> = c
            .toolchains(program)
            .into_iter()
            .chain(c.folders.iter().chain(&c.own).map(|(p, _)| p.clone()))
            .chain(std::iter::once(c.own_dir.clone()))
            .collect();
        let mut p = String::from("(version 1)\n(allow default)\n");
        // Asking another program to act is a way out: LaunchServices, AppleScript, launchd, the keychain and the pasteboard are all
        // services reached by name, so none is reachable except the few a program needs to resolve names, users and certificates.
        // Nor may it signal anything outside itself: ending Ranzip or a person's programs is not what a build is for.
        p.push_str("(deny signal)\n(allow signal (target same-sandbox))\n");
        p.push_str("(deny appleevent-send)\n(deny lsopen)\n");
        // A browser asks the system for fonts, the display, the preferences and more by name, and does not start without them; it is a
        // program of Ranzip's own that no agent names, driven only by Ranzip, so it keeps what the profile closes for the rest (other
        // programs, the files, the network) and not the list of names.
        if !c.browser {
            p.push_str("(deny mach-lookup)\n");
        }
        p.push_str("(allow mach-lookup");
        for service in [
            "com.apple.system.opendirectoryd.libinfo",
            "com.apple.system.notification_center",
            "com.apple.system.logger",
            "com.apple.logd",
            "com.apple.trustd.agent",
            "com.apple.SystemConfiguration.configd",
            "com.apple.dnssd.service",
        ] {
            p.push_str(&format!(" (global-name \"{service}\")"));
        }
        p.push_str(")\n");
        p.push_str("(deny file-write*)\n");
        p.push_str(&format!(
            "(allow file-write*{} (literal \"/dev/null\") (literal \"/dev/zero\") (literal \"/dev/tty\") (literal \"/dev/dtracehelper\"))\n",
            subpaths(&writable)
        ));
        if !c.user_data.is_empty() {
            p.push_str(&format!("(deny file-read-data{})\n", subpaths(&c.user_data)));
        }
        p.push_str(&format!("(allow file-read-data{})\n", subpaths(&readable)));
        // A rule for one operation (`file-read-data`) wins over a later rule for the family (`file-read*`), so a refusal has to name the
        // very operation that was allowed above, or a folder a person gave would open the credentials inside it.
        if !c.private.is_empty() {
            p.push_str(&format!("(deny file-read-data file-read* file-write*{})\n", subpaths(&c.private_places())));
        }
        // What Ranzip made for the process (its own folder, the copy of a repository it works in) comes back last, inside the refused
        // data folder where it sits: a read-only one is readable, a writable one is writable too.
        let own_writable: Vec<PathBuf> = std::iter::once(c.own_dir.clone())
            .chain(c.own.iter().filter(|(_, w)| *w).map(|(p, _)| p.clone()))
            .collect();
        p.push_str(&format!("(allow file-read-data file-read* file-write*{})\n", subpaths(&own_writable)));
        let own_read_only: Vec<PathBuf> = c.own.iter().filter(|(_, w)| !*w).map(|(p, _)| p.clone()).collect();
        if !own_read_only.is_empty() {
            p.push_str(&format!("(allow file-read-data file-read*{})\n", subpaths(&own_read_only)));
        }
        // What is sealed is read-only whatever allowed writing around it: the last word.
        if !c.sealed.is_empty() {
            p.push_str(&format!("(deny file-write*{})\n", subpaths(&c.sealed)));
        }
        // Resolving a path asks about every folder on the way to it, and some of those are refused above (the server's own folder sits in
        // Ranzip's data folder). Only that those folders exist can be asked, never what is in them.
        let mut way: Vec<PathBuf> = Vec::new();
        for path in std::iter::once(&c.own_dir).chain(c.folders.iter().chain(&c.own).map(|(p, _)| p)) {
            for ancestor in path.ancestors().skip(1) {
                if !way.iter().any(|p| p == ancestor) {
                    way.push(ancestor.to_path_buf());
                }
            }
        }
        p.push_str("(allow file-read-metadata");
        for folder in &way {
            p.push_str(&format!(" (literal {})", quoted(folder)));
        }
        p.push_str(")\n");
        if c.network {
            // The internet, but no local service behind a Unix socket (the SSH agent, the Docker socket), except the name resolver.
            p.push_str("(deny network-outbound (remote unix-socket))\n");
            p.push_str(
                "(allow network-outbound (remote unix-socket (path-literal \"/private/var/run/mDNSResponder\")))\n",
            );
        } else {
            p.push_str("(deny network*)\n");
            // A browser makes its own sockets in its own folder (the lock that keeps a second browser out of its profile). Not to connect
            // to: only to make.
            if c.browser {
                p.push_str(&format!(
                    "(allow network-bind network-inbound (local unix-socket (subpath {})))\n",
                    quoted(&c.own_dir)
                ));
                // Chrome puts that lock's socket in the system's temporary folder, not in the one it is given (it asks the system, not
                // `TMPDIR`), in a folder of its own name. Only folders of that name, and what is inside them.
                p.push_str(&format!("(allow file-write* (regex #\"{BROWSER_LOCKS}(/.*)?$\"))\n"));
                p.push_str(&format!(
                    "(allow network-bind network-inbound (local unix-socket (path-regex #\"{BROWSER_LOCKS}/.*$\")))\n"
                ));
            }
            // One port of the loopback, to listen on and to reach, and nothing else: the filter names the address as well as the port, so
            // another port, `0.0.0.0` and every other address stay refused.
            if let Some(port) = c.loopback {
                p.push_str(&format!("(allow network-bind (local ip \"localhost:{port}\"))\n"));
                p.push_str(&format!("(allow network-inbound (local ip \"localhost:{port}\"))\n"));
                p.push_str(&format!("(allow network-outbound (remote ip \"localhost:{port}\"))\n"));
            }
        }
        p
    }

    pub(super) fn command(c: &Native, program: &Path, args: &[String]) -> Result<Command, ConfineError> {
        let launcher = Path::new("/usr/bin/sandbox-exec");
        if !launcher.is_file() {
            return Err(ConfineError(
                "this macOS has no sandbox-exec, so Ranzip cannot confine the server. Turn its sandbox off if you trust it.".into(),
            ));
        }
        let mut command = Command::new(launcher);
        command.arg("-p").arg(profile(c, program)).arg(program).args(args);
        Ok(command)
    }
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::BTreeMap;

    use landlock::{
        ABI, Access, AccessFs, CompatLevel, Compatible, Ruleset, RulesetAttr, RulesetCreated, RulesetCreatedAttr,
        RulesetStatus, path_beneath_rules,
    };
    use seccompiler::{
        BpfProgram, SeccompAction, SeccompCmpArgLen, SeccompCmpOp, SeccompCondition, SeccompFilter, SeccompRule,
        TargetArch,
    };

    use super::*;

    /// What every program needs to run, none of it a person's files.
    const SYSTEM: &[&str] = &[
        "/usr", "/bin", "/sbin", "/lib", "/lib32", "/lib64", "/libx32", "/etc", "/opt", "/proc", "/sys", "/dev",
        "/run", "/nix", "/snap",
    ];

    /// Whether the kernel enforces Landlock at all (the first version is enough for the ruleset a command gets).
    pub(super) fn kernel_can_confine() -> bool {
        Ruleset::default()
            .set_compatibility(CompatLevel::HardRequirement)
            .handle_access(AccessFs::from_all(ABI::V1))
            .and_then(|ruleset| ruleset.create())
            .is_ok()
    }

    fn unsupported(what: &str) -> ConfineError {
        ConfineError(format!("this Linux cannot confine the server ({what}). Turn its sandbox off if you trust it."))
    }

    /// Landlock refuses everything not listed. Credential folders are safe because nothing above them is listed: only the system,
    /// the toolchains, the server's folder and the folders a person chose, none of which may hold one ([`Native::refuse_exposed`]).
    fn ruleset(c: &Native, program: &Path) -> Result<RulesetCreated, ConfineError> {
        let abi = ABI::V3;
        let all = AccessFs::from_all(abi);
        let read = AccessFs::from_read(abi);
        // Without the first version of Landlock there is no confinement at all, and Ranzip does not pretend otherwise.
        Ruleset::default()
            .set_compatibility(CompatLevel::HardRequirement)
            .handle_access(AccessFs::from_all(ABI::V1))
            .map_err(|_| unsupported("the kernel has no Landlock"))?;
        let readable: Vec<PathBuf> = SYSTEM
            .iter()
            .map(PathBuf::from)
            .chain(c.toolchains(program))
            .chain(c.folders.iter().chain(&c.own).filter(|(_, write)| !*write).map(|(p, _)| p.clone()))
            .collect();
        let writable: Vec<PathBuf> = std::iter::once(c.own_dir.clone())
            .chain(c.folders.iter().chain(&c.own).filter(|(_, write)| *write).map(|(p, _)| p.clone()))
            .chain(["/dev/null", "/dev/zero", "/dev/shm", "/dev/tty"].map(PathBuf::from))
            .collect();
        let fail = |e: landlock::RulesetError| unsupported(&e.to_string());
        Ruleset::default()
            .set_compatibility(CompatLevel::BestEffort)
            .handle_access(all)
            .map_err(fail)?
            .create()
            .map_err(fail)?
            .add_rules(path_beneath_rules(&readable, read))
            .map_err(fail)?
            .add_rules(path_beneath_rules(&writable, all))
            .map_err(fail)
    }

    /// Refuse the sockets that are not allowed: Unix sockets always (the keyring over D-Bus, the Docker socket, the SSH agent), internet
    /// sockets when the network is off, and io_uring, which can open sockets without the `socket` call.
    fn filter(network: bool) -> Result<BpfProgram, ConfineError> {
        let fail = |e: seccompiler::BackendError| unsupported(&e.to_string());
        let family = |domain: i32| -> Result<SeccompRule, ConfineError> {
            let condition =
                SeccompCondition::new(0, SeccompCmpArgLen::Dword, SeccompCmpOp::Eq, domain as u64).map_err(fail)?;
            SeccompRule::new(vec![condition]).map_err(fail)
        };
        let mut sockets = vec![family(libc::AF_UNIX)?];
        if !network {
            for domain in [libc::AF_INET, libc::AF_INET6, libc::AF_PACKET] {
                sockets.push(family(domain)?);
            }
        }
        let mut rules: BTreeMap<i64, Vec<SeccompRule>> = BTreeMap::new();
        rules.insert(libc::SYS_socket, sockets);
        rules.insert(libc::SYS_io_uring_setup, Vec::new());
        let arch = TargetArch::try_from(std::env::consts::ARCH).map_err(|_| unsupported("this processor"))?;
        let filter = SeccompFilter::new(rules, SeccompAction::Allow, SeccompAction::Errno(libc::EPERM as u32), arch)
            .map_err(fail)?;
        filter.try_into().map_err(fail)
    }

    pub(super) fn command(c: &Native, program: &Path, args: &[String]) -> Result<Command, ConfineError> {
        c.refuse_exposed()?;
        if c.loopback.is_some() {
            return Err(no_loopback());
        }
        let mut rules = Some(ruleset(c, program)?);
        let sockets = filter(c.network)?;
        let mut command = Command::new(program);
        command.args(args);
        // SAFETY: the closure runs in the child between fork and exec. It only makes the system calls that confine the process, with
        // everything they need built before the fork.
        unsafe {
            command.pre_exec(move || {
                if let Some(rules) = rules.take() {
                    let status = rules.restrict_self().map_err(|_| std::io::Error::from_raw_os_error(libc::EPERM))?;
                    if status.ruleset == RulesetStatus::NotEnforced {
                        return Err(std::io::Error::from_raw_os_error(libc::ENOSYS));
                    }
                }
                seccompiler::apply_filter(&sockets).map_err(|_| std::io::Error::from_raw_os_error(libc::EPERM))
            });
        }
        Ok(command)
    }
}

#[cfg(not(any(target_os = "macos", target_os = "linux")))]
mod platform {
    use super::*;

    /// Nothing to wrap: the Job Object of the process tree carries the limits ([`crate::job`]).
    pub(super) fn command(c: &Native, program: &Path, args: &[String]) -> Result<Command, ConfineError> {
        if c.loopback.is_some() {
            return Err(no_loopback());
        }
        let mut command = Command::new(program);
        command.args(args);
        Ok(command)
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::*;

    #[test]
    fn the_profile_refuses_what_it_must_after_what_it_allows() {
        let c = Native {
            own_dir: "/Users/ana/Library/ranzip/mcp/1".into(),
            folders: vec![("/Users/ana/notes".into(), false), ("/Users/ana/out \"x\"".into(), true)],
            network: false,
            private: vec!["/Users/ana/.ssh".into(), "/Users/ana/Library/ranzip".into()],
            user_data: vec!["/Users".into()],
            home: Some("/Users/ana".into()),
            own: vec![
                ("/Users/ana/Library/ranzip/work/7/tree".into(), true),
                ("/Users/ana/Library/ranzip/work/7/refs".into(), false),
            ],
            sealed: vec!["/Users/ana/Library/ranzip/work/7/tree/.git".into()],
            loopback: None,
            browser: false,
        };
        let p = platform::profile(&c, Path::new("/usr/local/bin/node"));
        let at = |needle: &str| p.find(needle).unwrap_or_else(|| panic!("{needle} is not in:\n{p}"));
        assert!(at("(deny mach-lookup)") < at("(allow mach-lookup"));
        assert!(at("(deny file-write*)") < at("(allow file-write*"));
        assert!(at("(deny file-read-data") < at("(allow file-read-data"));
        assert!(
            at("(deny file-read-data file-read* file-write*") < at("(allow file-read-data file-read* file-write*"),
            "the server's own folder wins last"
        );
        assert!(p.contains("(deny network*)") && p.contains("/Users/ana/out \\\"x\\\""), "{p}");
        // What Ranzip made comes back after the refusal of its data folder, writable or read only as it was asked.
        let last_write =
            p.rfind("(allow file-read-data file-read* file-write*").expect("the own folders are allowed last");
        assert!(at("(deny file-read-data file-read* file-write*") < last_write, "{p}");
        assert!(p[last_write..].contains("/Users/ana/Library/ranzip/work/7/tree"), "{p}");
        let read_only = p.rfind("(allow file-read-data file-read* (subpath").expect("a read only own folder");
        assert!(
            read_only > at("(deny file-read-data file-read* file-write*") && p[read_only..].contains("work/7/refs"),
            "{p}"
        );
        assert!(!p[read_only..].lines().next().unwrap().contains("work/7/tree"), "{p}");
        // What is sealed is denied last, so nothing allowed before it opens it; and signals stay inside the sandbox.
        let sealed = p
            .rfind("(deny file-write* (subpath \"/Users/ana/Library/ranzip/work/7/tree/.git\")")
            .expect("the git folder is sealed");
        assert!(sealed > last_write && sealed > read_only, "{p}");
        assert!(at("(deny signal)") < at("(allow signal (target same-sandbox))"), "{p}");
        assert!(!p.contains("localhost"), "without a port given the loopback is as closed as the rest: {p}");
        let with_port = platform::profile(&c.clone().with_loopback(4173), Path::new("/usr/local/bin/node"));
        assert!(with_port.contains("(deny network*)"), "{with_port}");
        for rule in [
            "(allow network-bind (local ip \"localhost:4173\"))",
            "(allow network-inbound (local ip \"localhost:4173\"))",
            "(allow network-outbound (remote ip \"localhost:4173\"))",
        ] {
            assert!(with_port.find("(deny network*)").unwrap() < with_port.find(rule).expect(rule), "{rule}");
        }
        assert_eq!(with_port.matches("localhost").count(), 3, "one port, three rules, nothing wider: {with_port}");
        assert!(!with_port.contains("(allow network*") && !with_port.contains("0.0.0.0"));
        // A browser keeps the closed network, the closed files and the one port, and is let use the system's services and make its own sockets.
        let browser = platform::profile(&c.clone().with_loopback(4173).for_browser(), Path::new("/usr/local/bin/node"));
        assert!(!browser.contains("(deny mach-lookup)") && p.contains("(deny mach-lookup)"), "only a browser is let");
        assert!(browser.contains("(deny network*)") && browser.contains("localhost:4173"));
        assert!(browser.contains(
            "(allow network-bind network-inbound (local unix-socket (subpath \"/Users/ana/Library/ranzip/mcp/1\")))"
        ));
        assert!(!p.contains("unix-socket (subpath"), "a program an agent names makes no sockets of its own");
        // The lock's folder is the only place outside its own folder that a browser may write, and only under a name that is its own.
        assert!(
            browser.contains("(allow file-write* (regex #\"^/private/var/folders/")
                && browser.contains("com\\.google\\.Chrome")
        );
        assert!(
            !p.contains("var/folders") && !with_port.contains("var/folders"),
            "no other program is let write there"
        );
        let with_network = platform::profile(&Native { network: true, ..c }, Path::new("/usr/local/bin/node"));
        assert!(
            !with_network.contains("(deny network*)")
                && with_network.contains("(deny network-outbound (remote unix-socket))")
        );
    }
}

#[cfg(test)]
mod own_folders {
    use super::*;

    /// A data folder with a copy inside it, and a person's home above the lot.
    fn native() -> (tempfile::TempDir, Native, PathBuf) {
        let root = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(root.path()).unwrap();
        let data = base.join("data");
        let copy = data.join("work/1/tree");
        std::fs::create_dir_all(&copy).unwrap();
        let mut native = Native::new(data.join("server"), Vec::new(), false, Some(&data));
        native.home = Some(base.clone());
        native.private.push(base.join(".ssh"));
        (root, native, copy)
    }

    #[test]
    fn a_folder_inside_the_data_folder_is_accepted_and_what_would_reopen_a_refused_one_is_not() {
        let (root, native, copy) = native();
        let base = std::fs::canonicalize(root.path()).unwrap();
        let ok = native.clone().with_own_folders([(copy.clone(), true)]).unwrap();
        assert_eq!(ok.own, vec![(copy.clone(), true)]);
        for (path, why) in [
            (base.join("data"), "the data folder itself"),
            (base.clone(), "the home, which holds the data folder and the credentials"),
            (base.join(".ssh"), "a credential folder"),
            (PathBuf::from("data/work"), "a relative path"),
            (copy.join("../../.."), "a path with .."),
            (base.join("data/work/2"), "a folder that does not exist"),
        ] {
            assert!(native.clone().with_own_folders([(path.clone(), true)]).is_err(), "{why}: {}", path.display());
        }
    }
    #[test]
    fn a_folder_that_would_open_a_private_place_is_refused_where_it_cannot_be_closed_again() {
        let (root, mut native, _) = native();
        let base = std::fs::canonicalize(root.path()).unwrap();
        for folder in ["project", "data-notes", "vault/ssh"] {
            std::fs::create_dir_all(base.join(folder)).unwrap();
        }
        // A folder beside the private ones is fine, and so is one whose name only starts like one.
        native.folders = vec![(base.join("project"), true), (base.join("data-notes"), false)];
        assert!(native.refuse_exposed().is_ok());
        for (folder, why) in [
            (base.clone(), "the home, which holds the keys and the data"),
            (base.parent().unwrap().to_path_buf(), "a folder above the home"),
            (base.join(".ssh"), "a credential folder"),
            (base.join(".ssh/deeper"), "a folder inside one"),
            (base.join("data/work"), "a folder inside Ranzip's data"),
        ] {
            native.folders = vec![(base.join("project"), true), (folder.clone(), false)];
            let refused = native.refuse_exposed().expect_err(why);
            assert!(refused.0.contains(&folder.display().to_string()), "{why}: {}", refused.0);
        }
    }

    #[cfg(unix)]
    #[test]
    fn a_private_place_that_is_a_link_is_private_where_it_leads_too() {
        let (root, mut native, _) = native();
        let base = std::fs::canonicalize(root.path()).unwrap();
        std::fs::create_dir_all(base.join("vault/ssh")).unwrap();
        std::os::unix::fs::symlink(base.join("vault/ssh"), base.join(".ssh")).unwrap();
        native.folders = vec![(base.join("vault"), false)];
        assert!(native.refuse_exposed().is_err());
    }
    #[cfg(unix)]
    #[test]
    fn a_private_place_that_does_not_exist_yet_is_followed_through_the_links_above_it() {
        let (root, mut native, _) = native();
        let base = std::fs::canonicalize(root.path()).unwrap();
        std::fs::create_dir_all(base.join("dotfiles/config")).unwrap();
        std::os::unix::fs::symlink(base.join("dotfiles/config"), base.join(".config")).unwrap();
        native.private.push(base.join(".config/gcloud"));
        native.folders = vec![(base.join("dotfiles"), true)];
        assert!(native.refuse_exposed().is_err());
    }

    #[test]
    fn a_container_is_not_given_the_folder_of_a_local_service() {
        let (_root, mut native, _) = native();
        native.folders = vec![(PathBuf::from("/run/user/1000"), false)];
        assert!(native.refuse_mounts().is_err());
        // The native sandbox of Linux refuses their sockets instead.
        assert!(native.refuse_exposed().is_ok());
    }
}

#[cfg(test)]
mod probe_tests {
    use super::*;

    #[test]
    fn a_system_that_cannot_confine_promises_nothing_about_files_or_the_network() {
        let none = enforced_with(false);
        assert!(!none.files && !none.network && !none.credentials && !none.loopback, "{none:?}");
        let all = enforced_with(true);
        assert!(all.files && all.network && all.credentials, "{all:?}");
    }

    #[test]
    fn the_probe_answers_the_same_every_time_and_never_promises_on_windows() {
        assert_eq!(enforced(), enforced());
        if cfg!(windows) {
            assert!(!enforced().files, "Windows has a job object only");
        }
    }
}
