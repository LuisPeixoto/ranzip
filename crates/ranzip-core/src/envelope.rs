//! The envelope of a piece of work (ADR-0093): what a person approves once, so the agents doing the work do not ask at every step.
//!
//! An envelope is a set of limits (money, time, rounds, agents, disk), the agents that may take part, what they may reach (a folder of
//! files, a branch, projects, other agents), the commands they may run and the hosts they may read. Inside it, work goes on without
//! asking; outside it, it asks, as before. It is only data and pure checks: the policy that uses it, and the commands it names, are in
//! the crates that enforce them.
//!
//! What an envelope can never hold is as important as what it holds. It names no way out of the computer (pushing, pull requests,
//! messages, webhooks, databases, MCP servers, HTTP writes), no shell, no program that runs a command it is given as text, and no
//! way to widen itself. A person widens an envelope by approving a new one.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::access::compile_entry;
use crate::agent::AgentSlug;
use crate::approval::canonical_hash;
use crate::permission::{Grants, network_grant};

/// The most money an envelope may allow, in millionths of the currency unit (a thousand units).
pub const MAX_COST_MICROS: u64 = 1_000_000_000;
/// The longest an envelope may allow a piece of work to run, in minutes (a week).
pub const MAX_ACTIVE_MINUTES: u32 = 7 * 24 * 60;
/// The most rounds an envelope may allow.
pub const MAX_ROUNDS: u32 = 100;
/// The most agents an envelope may name, and the most that may work at once (the delegation limit of a tree).
pub const MAX_AGENTS: usize = 32;
/// The most access entries.
pub const MAX_ACCESS: usize = 64;
/// The most command rules.
pub const MAX_COMMANDS: usize = 64;
/// The most words in one command rule.
pub const MAX_RULE_WORDS: usize = 16;
/// The longest word of a command, in characters.
pub const MAX_WORD: usize = 200;
/// The most words in a command line that is checked.
pub const MAX_LINE_WORDS: usize = 256;
/// The most hosts.
pub const MAX_HOSTS: usize = 32;
/// The smallest disk an envelope may allow, in megabytes.
pub const MIN_DISK_MB: u32 = 64;
/// The largest disk an envelope may allow, in megabytes.
pub const MAX_DISK_MB: u32 = 100_000;

/// The tool that runs a command in the copy of a repository. Its arguments are `{"program": "cargo", "args": ["test"]}`.
pub const EXEC_TOOL: &str = "exec.run";
/// The tool that prepares the dependencies of a build with the network on. It reaches outside the computer, so it always asks.
pub const FETCH_TOOL: &str = "exec.fetch";
/// The tool that adds named packages to a project and installs them, with the network on and no install scripts (ADR-0100). It is the one
/// tool that reaches the network and that an envelope may lift, and only for an ecosystem the person approved with the work.
pub const INSTALL_TOOL: &str = "exec.install";
/// The access entry that lets a work install npm packages without asking each time. Nothing else lifts [`INSTALL_TOOL`].
pub const INSTALL_NPM_ACCESS: &str = "exec:install:npm";

/// The access entry that lets a work run its application and use it in a browser that reaches nothing but that application (ADR-0108).
pub const BROWSER_ACCESS: &str = "exec:browser";
/// The tool that starts the application of a work, in the sandbox of every command, with one port of the loopback.
pub const APP_START_TOOL: &str = "app.start";
/// The tools of the application and the browser. All of them need [`BROWSER_ACCESS`] among the access of the work, and an envelope lifts
/// them only in the contained mode, where the sandbox is what holds the work in.
pub const BROWSER_TOOLS: &[&str] =
    &[APP_START_TOOL, "app.logs", "app.stop", "browser.open", "browser.act", "browser.look", "browser.close"];

/// The access entry that makes an agent a reviewer of the work: it may read the diff Ranzip prepared and give a verdict on it (ADR-0110).
pub const REVIEW_ACCESS: &str = "review:code";
/// The tools of a reviewer. They change nothing in the copy: the diff is read, and the verdict is kept by Ranzip with the name of the
/// agent as its own record of the run gives it, and refused when that agent wrote any of the work.
pub const REVIEW_TOOLS: &[&str] = &["review.diff", "review.verdict"];

/// The tools an envelope may let run without asking a person, when the call is otherwise inside it. A tool that is not here asks as it
/// always did, so a tool added later is held until someone decides it belongs. A pattern ending in `*` is a prefix.
pub const LIFTED_BY_ENVELOPE: &[&str] = &[
    "workspace.write",
    "workspace.edit",
    EXEC_TOOL,
    INSTALL_TOOL,
    "git.branch",
    "git.commit",
    "code.run",
    "code.run_in_workspace",
    "tasks.create",
    "tasks.update",
    "tasks.comment",
    "scratch.write",
    "notes.put",
    "skill.run",
    "work.progress",
    "work.ask",
    "work.deliver",
    "work.lesson",
    "work.organise",
    "work.problem",
    "work.prove",
    "work.prove_screen",
    "review.diff",
    "review.verdict",
    APP_START_TOOL,
    "app.logs",
    "app.stop",
    "browser.open",
    "browser.act",
    "browser.look",
    "browser.close",
];

/// The tools that reach the network and that an envelope may nevertheless lift, when [`Envelope::covers_call`] says the very call is
/// inside it. Every other tool that reaches outside asks, whatever the envelope says.
pub const LIFTED_OPEN_WORLD: &[&str] = &[INSTALL_TOOL];

/// The tools an envelope never lets run without asking, whatever the tool says about itself: everything that sends something out of the
/// computer or changes what lives elsewhere, a person's own say, and the way to reach the network. A pattern ending in `*` is a prefix.
/// This is a second line: such tools are also marked as reaching outside, or as only a person may approve them, and the envelope's own
/// access cannot name them.
pub const NEVER_UNATTENDED: &[&str] = &[
    "git.push",
    FETCH_TOOL,
    "http.request",
    "webhook.send",
    "db.execute",
    "github.*",
    "gitlab.*",
    "jira.*",
    "slack.*",
    "discord.*",
    "mcp.*",
    "memory.remember",
    "tasks.move",
];

/// The command line a call to [`EXEC_TOOL`] carries: the program and then its arguments, or `None` when the arguments are not that.
pub fn command_line(arguments: &Value) -> Option<Vec<String>> {
    let object = arguments.as_object()?;
    if object.keys().any(|k| !matches!(k.as_str(), "program" | "args" | "cwd" | "timeout_seconds" | "max_output_bytes"))
    {
        return None;
    }
    let program = object.get("program")?.as_str()?.to_string();
    let rest = match object.get("args") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            items.iter().map(|v| v.as_str().map(str::to_string)).collect::<Option<Vec<_>>>()?
        }
        Some(_) => return None,
    };
    Some(std::iter::once(program).chain(rest).collect())
}

/// The most packages one call of [`INSTALL_TOOL`] names.
pub const MAX_INSTALL_PACKAGES: usize = 32;

/// What a call of [`INSTALL_TOOL`] asks for, checked: the packages are named by the registry's own names and plain versions, so nothing
/// that points somewhere else (an address, a path, a git repository, another name) gets through.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InstallRequest {
    /// The package manager. Only `npm` for now.
    pub kind: String,
    /// The packages as `name` or `name@version`, in the order given.
    pub packages: Vec<String>,
    /// Whether they are development dependencies.
    pub dev: bool,
    /// The folder of the project in the workspace, relative to its top.
    pub cwd: String,
}

/// A package name as the npm registry has it: lowercase, with an optional `@scope/`.
fn npm_name(name: &str) -> bool {
    fn part(text: &str) -> bool {
        let mut chars = text.chars();
        chars.next().is_some_and(|c| c.is_ascii_lowercase() || c.is_ascii_digit())
            && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
    }
    if name.len() > 214 {
        return false;
    }
    match name.strip_prefix('@') {
        Some(scoped) => scoped.split_once('/').is_some_and(|(scope, rest)| part(scope) && part(rest)),
        None => part(name),
    }
}

/// A version, range or tag as plain characters: `1.2.3`, `^1.2`, `~2`, `>=1 <3`, `latest`. Never a place.
fn npm_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version
            .chars()
            .next()
            .is_some_and(|c| c.is_ascii_alphanumeric() || matches!(c, '^' | '~' | '>' | '<' | '=' | '*'))
        && version.chars().all(|c| {
            c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '-' | '^' | '~' | '>' | '<' | '=' | '|' | ' ' | '*')
        })
}

/// One package as `name` or `name@version`, or why it is refused.
fn npm_package(spec: &str) -> Result<(), String> {
    let (name, version) = match spec.strip_prefix('@') {
        Some(rest) => match rest.split_once('@') {
            Some((scoped, version)) => (format!("@{scoped}"), Some(version)),
            None => (spec.to_string(), None),
        },
        None => match spec.split_once('@') {
            Some((name, version)) => (name.to_string(), Some(version)),
            None => (spec.to_string(), None),
        },
    };
    if !npm_name(&name) {
        return Err(format!(
            "“{spec}” is not the name of a package from the registry (an address, a path, a git repository or another name is refused)"
        ));
    }
    if let Some(version) = version
        && !npm_version(version)
    {
        return Err(format!("“{spec}” does not have a plain version or range after the @"));
    }
    Ok(())
}

/// Read and check the arguments of a call of [`INSTALL_TOOL`].
pub fn install_request(arguments: &Value) -> Result<InstallRequest, String> {
    let object = arguments.as_object().ok_or("the arguments are not an object")?;
    if let Some(unknown) = object.keys().find(|k| !matches!(k.as_str(), "kind" | "packages" | "dev" | "cwd")) {
        return Err(format!("`{unknown}` is not something exec.install takes"));
    }
    let kind = object.get("kind").and_then(Value::as_str).unwrap_or_default();
    if kind != "npm" {
        return Err("`kind` is npm: that is the only package manager exec.install knows".into());
    }
    let packages = match object.get("packages") {
        None | Some(Value::Null) => Vec::new(),
        Some(Value::Array(items)) => {
            if items.len() > MAX_INSTALL_PACKAGES {
                return Err(format!("name at most {MAX_INSTALL_PACKAGES} packages in a call"));
            }
            let mut list = Vec::with_capacity(items.len());
            for item in items {
                let spec = item.as_str().ok_or("`packages` is a list of text")?;
                npm_package(spec)?;
                list.push(spec.to_string());
            }
            list
        }
        Some(_) => return Err("`packages` is a list of text".into()),
    };
    let dev = match object.get("dev") {
        None | Some(Value::Null) => false,
        Some(Value::Bool(b)) => *b,
        Some(_) => return Err("`dev` is true or false".into()),
    };
    let cwd = match object.get("cwd") {
        None | Some(Value::Null) => ".".to_string(),
        Some(Value::String(s)) if s.len() <= 512 && !s.contains('\0') => s.clone(),
        Some(_) => return Err("`cwd` is text".into()),
    };
    Ok(InstallRequest { kind: kind.to_string(), packages, dev, cwd })
}

/// The families of access an envelope may hold. Everything that reaches outside the computer, or that a command could use to write
/// elsewhere, is left out on purpose: `git-push`, `chat`, `db`, `jira`, `mcp` and `http` (hosts have their own list), and `repo` only
/// to read. `exec:fetch` is held for the right to ask: a person still answers every time, and no envelope lifts it.
pub(crate) const FAMILIES: &[&str] =
    &["read", "write", "git", "agent", "project", "task", "org", "code", "repo", "exec", "review"];

/// Programs no command rule may name: shells and what runs another program it is given as text, ways to reach other computers or other
/// programs of the system, and the tools that have their own, stricter, place (git).
const DENIED_PROGRAMS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "dash",
    "ksh",
    "csh",
    "tcsh",
    "ash",
    "busybox",
    "cmd",
    "powershell",
    "pwsh",
    "env",
    "xargs",
    "nohup",
    "sudo",
    "su",
    "doas",
    "eval",
    "exec",
    "timeout",
    "nice",
    "watch",
    "script",
    "awk",
    "gawk",
    "mawk",
    "nawk",
    "git",
    "ssh",
    "scp",
    "sftp",
    "rsync",
    "nc",
    "ncat",
    "netcat",
    "curl",
    "wget",
    "telnet",
    "ftp",
    "docker",
    "podman",
    "kubectl",
    "osascript",
    "open",
    "xdg-open",
    "launchctl",
    "systemctl",
    "crontab",
    "at",
    "npx",
    "bunx",
    "pnpx",
    "uvx",
    "gh",
    "glab",
    "aws",
    "gcloud",
    "az",
    "terraform",
    "time",
    "command",
    "stdbuf",
    "setsid",
    "flock",
    "unshare",
    "chroot",
    "parallel",
    "find",
    "sed",
    "gdb",
    "lldb",
    "strace",
    "ltrace",
    "wscript",
    "cscript",
    "mshta",
    "rundll32",
    "regsvr32",
    "certutil",
    "msiexec",
    "start",
    "bitsadmin",
    "schtasks",
    "wmic",
    "reg",
];

/// Programs that run the text they are given when asked to: they may be named, but never with a flag that carries code. A name is
/// compared without its version (`python3.12` is `python`, `node18` is `node`).
const INTERPRETERS: &[&str] = &[
    "node", "nodejs", "deno", "bun", "python", "pythonw", "py", "pypy", "ruby", "perl", "php", "lua", "luajit",
    "rscript", "julia", "tclsh", "java", "groovy", "ts-node", "tsx",
];

/// Package managers and build tools whose first word chooses what they do: a rule names that word as well, so `cargo` alone cannot be
/// allowed, and the words that fetch, install, publish or run what was fetched are never allowed.
const SUBCOMMAND_TOOLS: &[&str] =
    &["npm", "pnpm", "yarn", "cargo", "pip", "pip3", "go", "uv", "poetry", "gradle", "mvn"];

/// What a package manager does with the network or with what it fetched, which an envelope never allows: the commands that prepare
/// dependencies go through [`FETCH_TOOL`], with a person's yes.
const NETWORK_SUBCOMMANDS: &[&str] = &[
    "install",
    "i",
    "add",
    "publish",
    "exec",
    "x",
    "dlx",
    "login",
    "logout",
    "adduser",
    "token",
    "owner",
    "update",
    "upgrade",
    "uninstall",
    "fetch",
    "get",
    "ci",
    "create",
    "init",
    "yank",
    "search",
    "download",
    "sync",
    "lock",
];

/// Whether `host` names one site on the internet: a name with at least two labels, never a pattern with a `*`, an address, `localhost`
/// or a name only a local network knows.
fn public_host(host: &str) -> bool {
    let name = host.to_ascii_lowercase();
    let local = name == "localhost"
        || [".localhost", ".local", ".internal", ".lan", ".home", ".corp", ".intranet"]
            .iter()
            .any(|s| name.ends_with(s));
    name.split('.').count() >= 2
        && !name.contains('*')
        && !local
        && name.parse::<std::net::IpAddr>().is_err()
        && !name.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The kind of outgoing action an outbox entry names, as an allowance lists them ([`crate::OUTBOX_KINDS`]); `None` when the entry is
/// not one the outbox can hold. An entry is written like an access entry of the same thing:
/// `git-push:origin/feat/*`, `repo:github:owner/repo:write`, `chat:slack:#releases:write`, `http:hooks.example.com`, `mcp:firefly`.
pub fn outbox_kind(entry: &str) -> Option<&'static str> {
    let mut parts = entry.split(':');
    match (parts.next()?, parts.next()?) {
        ("git-push", _) => Some("git-push"),
        ("repo", "github") => Some("github"),
        ("repo", "gitlab") => Some("gitlab"),
        ("jira", _) => Some("jira"),
        ("chat", "slack") => Some("slack"),
        ("chat", "discord") => Some("discord"),
        ("mcp", _) => Some("mcp"),
        ("http", _) => Some("http"),
        ("db", _) => Some("db"),
        _ => None,
    }
}

/// Whether an access entry may be asked for from the agents above, or given by a crew: only a family of the copy
/// ([`FAMILIES`]), never one that reaches outside it and never a forge's write.
pub fn access_may_be_requested(entry: &str) -> bool {
    let family = entry.split(':').next().unwrap_or_default();
    FAMILIES.contains(&family) && !(family == "repo" && entry.ends_with(":write")) && !entry.starts_with("exec:fetch")
}

/// Whether an envelope can lift the approval of this tool ([`LIFTED_BY_ENVELOPE`]): a tool of the copy, as opposed to one that
/// reaches outside it.
pub fn lifted_by_envelope(tool_id: &str) -> bool {
    LIFTED_BY_ENVELOPE.iter().any(|pattern| match pattern.strip_suffix('*') {
        Some(prefix) => tool_id.starts_with(prefix),
        None => *pattern == tool_id,
    })
}

/// Whether the tool is one that never runs unattended, whatever the envelope or the permission mode says ([`NEVER_UNATTENDED`]).
pub fn never_unattended(tool_id: &str) -> bool {
    NEVER_UNATTENDED.iter().any(|pattern| match pattern.strip_suffix('*') {
        Some(prefix) => tool_id.starts_with(prefix),
        None => *pattern == tool_id,
    })
}

/// Why the default policy holds a call for a person when nothing but the tool itself asks: the two sentences, written once so that
/// the policy that says one and the coordinator that decides what it may approve (ADR-0102) read the same words. Any other reason to
/// ask (an explicit rule, an agent's own list of what it always asks about, a worker's level) is not one of these.
pub fn default_hold_reasons(tool_id: &str) -> [String; 2] {
    [format!("{tool_id} asks for approval on every call."), format!("{tool_id} can change or remove data.")]
}

/// What a person approved for a piece of work.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Envelope {
    /// The most money the work may cost, in millionths of the currency unit.
    pub max_cost_micros: u64,
    /// The most time the agents may spend working, in minutes.
    pub max_active_minutes: u32,
    /// The most rounds (one run of the coordinator each).
    pub max_rounds: u32,
    /// The most agents working at the same time.
    pub max_agents: u32,
    /// The agents that may take part, by name.
    pub agents: Vec<String>,
    /// What they may reach, as the access entries of an agent: `read:src/*`, `write:src/*`, `git:feat/*:write`, `project:ENG`, …
    pub access: Vec<String>,
    /// The commands they may run, each as the start of a command line: `["cargo", "test"]` allows `cargo test --lib`. Only the modes
    /// that read the text of a command use it; a contained work runs any command inside the copy, so a plan may leave it out.
    #[serde(default)]
    pub commands: Vec<Vec<String>>,
    /// The hosts they may read pages from.
    #[serde(default)]
    pub hosts: Vec<String>,
    /// The most disk the copy of the repository and what a build makes may use, in megabytes.
    pub disk_mb: u32,
    /// What happens to a call the envelope does not allow on its own (ADR-0102). Chosen by the person who approves the work.
    ///
    /// Left out of the record when it is the default, so the hash an earlier envelope was approved with does not change.
    #[serde(default, skip_serializing_if = "PermissionMode::is_default")]
    pub permissions: PermissionMode,
    /// What each agent of the crew may reach in this work, by the agent's name: access entries, each inside the envelope's own
    /// `access` (ADR-0103). The assistant sets them when it builds the crew. An agent the crew names gets exactly that; with no crew
    /// at all every member gets what the work was granted; an agent the crew does not name keeps its own access, narrowed by its
    /// parent, and what else it needs it asks its superiors for.
    ///
    /// Left out of the record when empty, so the hash an earlier envelope was approved with does not change.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub crew: BTreeMap<String, Vec<String>>,
    /// What may wait in the outbox for the person instead of leaving the computer (ADR-0103), as entries such as `git-push:origin/main`
    /// or `chat:slack:#releases:write`. Empty (and left out of the record) when nothing may.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub outbox: Vec<String>,
}

/// What happens, inside a piece of work, to a call that would need somebody's yes (ADR-0102). The person chooses it once, with the
/// envelope; whatever the mode, nothing goes past the envelope's grants, its money and time, the copy of the repository and the
/// operating system's confinement.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionMode {
    /// Every such call waits for a person.
    Manual,
    /// The agent at the top of the work (its coordinator) approves it, refuses it, or hands it to a person. It may approve only calls
    /// that stay inside the copy of the repository; a tool that reaches outside, or one only a person may approve, goes to a person.
    #[default]
    Automatic,
    /// Nobody is asked: every agent of the work may use everything the envelope grants, without approvals. A tool only a person may
    /// approve is refused, since nobody is asked.
    Bypass,
    /// The boundary is where an agent acts, not what it types (ADR-0103): inside the copy of the repository and the operating system's
    /// sandbox with the network off, any command runs; what leaves the computer waits in the outbox for the person; what the tool
    /// cannot keep inside (a system that cannot confine) still asks. No question is put to the coordinator, and none to a person for
    /// a call that stays inside.
    Contained,
}

impl PermissionMode {
    /// Whether this is the mode an envelope has when none was chosen.
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }

    /// The word for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Manual => "manual",
            Self::Automatic => "automatic",
            Self::Bypass => "bypass",
            Self::Contained => "contained",
        }
    }
}

impl std::str::FromStr for PermissionMode {
    type Err = String;
    fn from_str(text: &str) -> std::result::Result<Self, String> {
        match text.trim().to_ascii_lowercase().as_str() {
            "manual" => Ok(Self::Manual),
            "automatic" | "auto" => Ok(Self::Automatic),
            "bypass" | "ignore" => Ok(Self::Bypass),
            "contained" | "contain" => Ok(Self::Contained),
            other => Err(format!("“{other}” is not a permission mode: manual, automatic, bypass or contained.")),
        }
    }
}

/// The name of a program as it is compared: lowercase, without a folder and without `.exe`, `.cmd` or `.bat`.
fn program_name(program: &str) -> String {
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
    for suffix in [".exe", ".cmd", ".bat"] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            return stripped.to_string();
        }
    }
    name
}

/// The name of an interpreter without its version: `python3.12` is `python`.
fn base_name(name: &str) -> &str {
    name.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.')
}

fn is_interpreter(name: &str) -> bool {
    INTERPRETERS.contains(&name) || INTERPRETERS.contains(&base_name(name))
}

/// A program named as a person would type it: letters, digits and `. _ + -`, with no trailing dot (Windows ignores one).
fn plain_program(program: &str) -> bool {
    !program.is_empty()
        && !program.ends_with('.')
        && program.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '+' | '-'))
}

/// A word of a command: no control characters, not too long.
fn plain_word(word: &str) -> bool {
    !word.is_empty() && word.chars().count() <= MAX_WORD && !word.chars().any(char::is_control)
}

/// Whether one flag asks an interpreter to run code it is given on the command line, or to load code from somewhere else
/// (`-c`, `-e`, `-p`, `-pe`, `-M`, `--eval`, `--print`, `--require`, `--import`, `--loader`).
fn flag_carries_code(arg: &str) -> bool {
    if let Some(long) = arg.strip_prefix("--") {
        let name = long.split('=').next().unwrap_or(long);
        return matches!(
            name,
            "eval"
                | "print"
                | "exec"
                | "command"
                | "execute"
                | "require"
                | "import"
                | "loader"
                | "experimental-loader"
                | "run"
        );
    }
    arg.strip_prefix('-').is_some_and(|short| {
        short.chars().any(|c| matches!(c, 'c' | 'e' | 'E' | 'p' | 'x' | 'r' | 'M' | 'B' | 'R' | 'F'))
    })
}

/// Whether the arguments of an interpreter carry code: a flag that does, or a subcommand that evaluates (`deno eval`, `bun x`), looked
/// for in what comes before the first word that is not a flag (after it, the words belong to the script that runs). The module a
/// `-m` runs ends the flags too, as `python -m timeit` would take its code from what follows.
fn interpreter_carries_code(name: &str, args: &[String]) -> bool {
    let mut previous_runs_module = false;
    for arg in args {
        if arg == "--" {
            return false;
        }
        if !arg.starts_with('-') {
            let subcommand = matches!(base_name(name), "deno" | "bun")
                && matches!(arg.as_str(), "eval" | "repl" | "x" | "create" | "install" | "add" | "upgrade" | "run");
            let module = previous_runs_module
                && matches!(
                    arg.as_str(),
                    "timeit"
                        | "code"
                        | "pdb"
                        | "runpy"
                        | "cProfile"
                        | "profile"
                        | "trace"
                        | "pydoc"
                        | "idlelib"
                        | "pip"
                        | "ensurepip"
                        | "venv"
                );
            return subcommand || module;
        }
        previous_runs_module = arg == "-m";
        if flag_carries_code(arg) {
            return true;
        }
    }
    false
}

/// Why this program, with these arguments, is not allowed, when it is not.
fn refuses_program(name: &str, args: &[String]) -> Option<String> {
    if DENIED_PROGRAMS.contains(&name) {
        return Some(format!(
            "“{name}” cannot be allowed to run on its own: it runs, reaches or changes what it is given (to check that a script is well formed without running it, `code.check` is the tool)"
        ));
    }
    if is_interpreter(name) && interpreter_carries_code(name, args) {
        return Some(format!(
            "“{name}” would run code written in the command; allow a script or a test command instead (to check that a script is well formed without running it, `code.check` is the tool)"
        ));
    }
    if SUBCOMMAND_TOOLS.contains(&name) {
        let Some(first) = args.first() else {
            return Some(format!("“{name}” needs the command it runs, such as “{name} test”"));
        };
        if NETWORK_SUBCOMMANDS.contains(&first.as_str()) {
            return Some(format!(
                "“{name} {first}” fetches or publishes; preparing dependencies is a separate step that asks a person"
            ));
        }
        if args.iter().any(|a| {
            a.starts_with("--config") || a.starts_with("-Z") || a == "--registry" || a.starts_with("--registry=")
        }) {
            return Some(format!("“{name}” would be told to change its own settings"));
        }
    }
    None
}

impl Envelope {
    /// Whether this envelope can be approved, and if not, the first reason, as a sentence for the person.
    pub fn validate(&self) -> Result<(), String> {
        if self.max_cost_micros == 0 || self.max_cost_micros > MAX_COST_MICROS {
            return Err("the envelope needs a cost limit above zero and not above a thousand units of money".into());
        }
        if self.max_active_minutes == 0 || self.max_active_minutes > MAX_ACTIVE_MINUTES {
            return Err("the envelope needs a time limit above zero and not above a week".into());
        }
        if self.max_rounds == 0 || self.max_rounds > MAX_ROUNDS {
            return Err(format!("the envelope needs between 1 and {MAX_ROUNDS} rounds"));
        }
        if self.max_agents == 0 || self.max_agents as usize > MAX_AGENTS {
            return Err(format!("the envelope needs between 1 and {MAX_AGENTS} agents working at once"));
        }
        if !(MIN_DISK_MB..=MAX_DISK_MB).contains(&self.disk_mb) {
            return Err(format!("the envelope needs a disk limit between {MIN_DISK_MB} and {MAX_DISK_MB} megabytes"));
        }
        if self.agents.is_empty() || self.agents.len() > MAX_AGENTS {
            return Err(format!("the envelope names between 1 and {MAX_AGENTS} agents"));
        }
        for agent in &self.agents {
            AgentSlug::new(agent).map_err(|_| format!("“{agent}” is not the name of an agent"))?;
        }
        if self.access.len() > MAX_ACCESS {
            return Err(format!("the envelope has more than {MAX_ACCESS} access entries"));
        }
        for entry in &self.access {
            let family = entry.split(':').next().unwrap_or_default();
            if !FAMILIES.contains(&family) {
                return Err(format!(
                    "“{entry}” reaches outside the work, so an envelope cannot hold it: it would still ask each time"
                ));
            }
            if family == "repo" && entry.ends_with(":write") {
                return Err(format!("“{entry}” writes to a forge, which an envelope cannot allow"));
            }
            compile_entry(entry)?;
            if family == "agent" {
                let slug = entry.strip_prefix("agent:").unwrap_or_default();
                if !self.agents.iter().any(|a| a == slug) {
                    return Err(format!("“{entry}” asks an agent the envelope does not name"));
                }
            }
        }
        self.validate_crew()?;
        self.validate_outbox()?;
        if self.commands.len() > MAX_COMMANDS {
            return Err(format!("the envelope has more than {MAX_COMMANDS} commands"));
        }
        for rule in &self.commands {
            Self::check_rule(rule)?;
        }
        if self.hosts.len() > MAX_HOSTS {
            return Err(format!("the envelope has more than {MAX_HOSTS} hosts"));
        }
        for host in &self.hosts {
            network_grant(host)?;
            if !public_host(host) {
                return Err(format!("“{host}” is not a public host: name the site in full, such as docs.rs"));
            }
        }
        Ok(())
    }

    /// What may wait in the outbox is of a kind the outbox holds and valid as access; a work that is not contained has no use for it,
    /// and an outbox that nothing in the work can ever reach would only mislead the person who approves it.
    fn validate_outbox(&self) -> Result<(), String> {
        if self.outbox.is_empty() {
            return Ok(());
        }
        if self.permissions != PermissionMode::Contained {
            return Err("an outbox belongs to a work that runs contained: the other modes ask a person instead".into());
        }
        if self.outbox.len() > MAX_ACCESS {
            return Err(format!("the outbox has more than {MAX_ACCESS} entries"));
        }
        for entry in &self.outbox {
            if outbox_kind(entry).is_none() {
                return Err(format!(
                    "“{entry}” is not something the outbox holds: git-push:REMOTE/BRANCH, repo:github:OWNER/REPO:write, chat:slack:#CHANNEL:write, http:HOST, mcp:SERVER, jira:KEY:write, db:NAME:write"
                ));
            }
            if entry.contains('*') && !entry.starts_with("git-push:") && !entry.starts_with("mcp:") {
                return Err(format!("“{entry}” uses *, which only git-push (branches) may: name the target"));
            }
            compile_entry(entry)?;
        }
        Ok(())
    }

    /// What the outbox names, as grants, and nothing more. The runs of the work do **not** hold these: they are what the policy adds
    /// to a run's own grants to decide that a call may wait in the outbox, and what the call is checked against again when a person
    /// sends it.
    pub fn outbox_grants(&self) -> Result<Grants, String> {
        let mut grants = Grants::none();
        for entry in &self.outbox {
            for permission in compile_entry(entry)? {
                grants = grants.with(permission);
            }
        }
        Ok(grants)
    }

    /// The right to use the tools the outbox names, which is all the runs of the work hold of it: they can ask for such a tool, and what
    /// they ask for waits.
    pub fn outbox_tools(&self) -> Grants {
        let mut grants = Grants::none();
        if let Ok(all) = self.outbox_grants() {
            for permission in all.iter().filter(|p| p.action == crate::permission::Action::UseTool) {
                grants = grants.with(permission.clone());
            }
        }
        grants
    }

    /// Each member of the crew is an agent of the envelope, with entries that are valid access and that the envelope's own access
    /// already covers: a crew can only share out what the person approved, never add to it.
    fn validate_crew(&self) -> Result<(), String> {
        if self.crew.len() > MAX_AGENTS {
            return Err(format!("the crew names more than {MAX_AGENTS} agents"));
        }
        let ceiling = self.grants()?;
        for (agent, entries) in &self.crew {
            if !self.allows_agent(agent) {
                return Err(format!("the crew gives access to “{agent}”, which the envelope does not name"));
            }
            if entries.len() > MAX_ACCESS {
                return Err(format!("“{agent}” has more than {MAX_ACCESS} access entries in the crew"));
            }
            for entry in entries {
                let family = entry.split(':').next().unwrap_or_default();
                if !FAMILIES.contains(&family) {
                    return Err(format!("“{entry}” reaches outside the work, so a crew cannot give it to “{agent}”"));
                }
                if family == "repo" && entry.ends_with(":write") {
                    return Err(format!("“{entry}” writes to a forge, which a crew cannot give"));
                }
                let wanted = compile_entry(entry)?;
                let missing = ceiling.missing(&wanted);
                if let Some(hit) = missing.first() {
                    return Err(format!(
                        "“{entry}” for “{agent}” is more than the envelope grants ({hit}): a crew only shares out what was approved"
                    ));
                }
            }
        }
        Ok(())
    }

    fn check_rule(rule: &[String]) -> Result<(), String> {
        let shown = rule.join(" ");
        let Some(program) = rule.first() else {
            return Err("a command of the envelope is empty".into());
        };
        if rule.len() > MAX_RULE_WORDS || !rule.iter().all(|w| plain_word(w)) {
            return Err(format!("“{shown}” is not a command the envelope can hold"));
        }
        if program.contains(['/', '\\']) {
            return Err(format!("“{shown}” names a program by its place; name it by its name, such as cargo or npm"));
        }
        if !plain_program(program) {
            return Err(format!("“{program}” is not the name of a program"));
        }
        match refuses_program(&program_name(program), &rule[1..]) {
            Some(why) => Err(why),
            None => Ok(()),
        }
    }

    /// The same envelope in one order and without repeats, so two that mean the same thing are equal and hash the same.
    #[must_use]
    pub fn normalized(&self) -> Envelope {
        let sorted = |list: &[String]| list.iter().cloned().collect::<BTreeSet<_>>().into_iter().collect::<Vec<_>>();
        let commands: BTreeSet<Vec<String>> = self.commands.iter().cloned().collect();
        Envelope {
            agents: sorted(&self.agents),
            access: sorted(&self.access),
            commands: commands.into_iter().collect(),
            hosts: sorted(&self.hosts.iter().map(|h| h.to_ascii_lowercase()).collect::<Vec<_>>()),
            crew: self.crew.iter().map(|(agent, entries)| (agent.clone(), sorted(entries))).collect(),
            outbox: sorted(&self.outbox),
            ..self.clone()
        }
    }

    /// The hash of the normalized envelope: what an approval is bound to.
    pub fn hash(&self) -> String {
        canonical_hash(&json!({"envelope": self.normalized()}))
    }

    /// Whether the agent with this name may take part.
    pub fn allows_agent(&self, slug: &str) -> bool {
        self.agents.iter().any(|a| a == slug)
    }

    /// Whether the envelope allows this command line (the program and its arguments, as they would be run, with no shell).
    ///
    /// The program must be named by its name (not a path), a rule must start the line, and an interpreter is never given code on the
    /// command line, whatever the rule says: a rule may allow `node`, but not `node -e …`.
    pub fn allows_command(&self, argv: &[String]) -> bool {
        let Some(program) = argv.first() else { return false };
        if !plain_program(program) || !argv.iter().all(|w| plain_word(w)) || argv.len() > MAX_LINE_WORDS {
            return false;
        }
        if refuses_program(&program_name(program), &argv[1..]).is_some() {
            return false;
        }
        self.commands.iter().any(|rule| !rule.is_empty() && argv.starts_with(rule))
    }

    /// Whether the envelope lets this very call run without asking a person: only a tool in [`LIFTED_BY_ENVELOPE`], never one in
    /// [`NEVER_UNATTENDED`], and a command only when [`allows_command`](Self::allows_command) says so. What the work may reach is bounded
    /// by the grants that [`grants`](Self::grants) gives it, and the policy keeps every other reason to ask.
    ///
    /// `exec.run` also reads `cwd`, `timeout_seconds` and `max_output_bytes`, which this does not judge: the tool itself keeps the folder
    /// inside the copy of the repository (no `..`, no links), clamps the limits and never looks for the program in the folder it runs in.
    pub fn covers_call(&self, tool_id: &str, arguments: &Value) -> bool {
        let never = never_unattended(tool_id);
        if never || !lifted_by_envelope(tool_id) {
            return false;
        }
        if tool_id == EXEC_TOOL {
            // Contained: the copy and the sandbox are the boundary, so the text of the command decides nothing (ADR-0103). The tool
            // still takes a program and its arguments, never a shell string, and is person-only where nothing confines it.
            if self.permissions == PermissionMode::Contained {
                return command_line(arguments).is_some();
            }
            return command_line(arguments).is_some_and(|argv| self.allows_command(&argv));
        }
        if tool_id == INSTALL_TOOL {
            return self.access.iter().any(|a| a == INSTALL_NPM_ACCESS) && install_request(arguments).is_ok();
        }
        if REVIEW_TOOLS.contains(&tool_id) {
            return self.access.iter().any(|a| a == REVIEW_ACCESS);
        }
        if BROWSER_TOOLS.contains(&tool_id) {
            // The application and the browser are held in by the sandbox and by one port of the loopback: only where that is what holds
            // the work in, and only when the work was approved with the right.
            if self.permissions != PermissionMode::Contained || !self.access.iter().any(|a| a == BROWSER_ACCESS) {
                return false;
            }
            if tool_id == APP_START_TOOL {
                let mut asked = arguments.clone();
                if let Some(object) = asked.as_object_mut() {
                    object.remove("ready_seconds");
                }
                return command_line(&asked).is_some();
            }
        }
        true
    }

    /// What the envelope's crew gives one agent, as grants; `None` when the crew does not name it.
    pub fn crew_grants(&self, agent: &str) -> Option<Result<Grants, String>> {
        let entries = self.crew.get(agent)?;
        let mut grants = Grants::none();
        for entry in entries {
            match compile_entry(entry) {
                Ok(permissions) => permissions.into_iter().for_each(|p| grants = grants.clone().with(p)),
                Err(e) => return Some(Err(e)),
            }
        }
        Some(Ok(grants))
    }

    /// The grants the work gets: its access, the right to ask each of its agents and to reach its hosts. Never more than that.
    pub fn grants(&self) -> Result<Grants, String> {
        let mut grants = Grants::none();
        let entries = self.access.iter().cloned().chain(self.agents.iter().map(|a| format!("agent:{a}")));
        for entry in entries {
            for permission in compile_entry(&entry)? {
                grants = grants.with(permission);
            }
        }
        for host in &self.hosts {
            grants = grants.with(network_grant(host)?);
        }
        Ok(grants)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_mode_is_part_of_what_a_person_approves_and_the_default_leaves_the_old_hash_alone() {
        let old = r#"{"max_cost_micros":1,"max_active_minutes":1,"max_rounds":1,"max_agents":1,"agents":[],"access":[],"commands":[],"hosts":[],"disk_mb":1}"#;
        let base: Envelope = serde_json::from_str(old).unwrap();
        // Written back, an envelope with the default mode has no new field: what was approved before still hashes the same.
        assert!(!serde_json::to_string(&base).unwrap().contains("permissions"));
        let manual = Envelope { permissions: PermissionMode::Manual, ..base.clone() };
        let bypass = Envelope { permissions: PermissionMode::Bypass, ..base.clone() };
        assert_ne!(base.hash(), manual.hash(), "changing the mode is a change of what was approved");
        assert_ne!(manual.hash(), bypass.hash());
        assert!(serde_json::to_string(&bypass).unwrap().contains(r#""permissions":"bypass""#));
    }

    #[test]
    fn an_outbox_belongs_to_a_contained_work_names_what_the_outbox_holds_and_gives_the_runs_only_the_right_to_use_the_tools()
     {
        let base = Envelope {
            max_cost_micros: 1,
            max_active_minutes: 1,
            max_rounds: 1,
            max_agents: 1,
            disk_mb: 1024,
            agents: vec!["coder".into()],
            access: vec!["read:*".into()],
            permissions: PermissionMode::Contained,
            ..Default::default()
        };
        let with =
            |entries: &[&str]| Envelope { outbox: entries.iter().map(|e| e.to_string()).collect(), ..base.clone() };
        for good in [
            "git-push:origin/feat/*",
            "repo:github:acme/api:write",
            "chat:slack:#releases:write",
            "http:hooks.example.com",
            "mcp:firefly",
        ] {
            assert!(with(&[good]).validate().is_ok(), "{good}: {:?}", with(&[good]).validate());
            assert!(outbox_kind(good).is_some(), "{good}");
        }
        for bad in [
            "read:*",
            "write:src/*",
            "exec:fetch",
            "agent:coder",
            "slack:#x",
            "http:*.example.com",
            "repo:github:acme/*:write",
            "nonsense",
        ] {
            assert!(with(&[bad]).validate().is_err(), "{bad} is not something the outbox holds");
        }
        // The other modes ask a person, so an outbox there would only mislead.
        let manual = Envelope { permissions: PermissionMode::Manual, ..with(&["git-push:origin/feat/*"]) };
        assert!(manual.validate().unwrap_err().contains("contained"));
        // It is part of what a person approves, and an empty one leaves the old hash alone.
        assert_ne!(with(&["git-push:origin/feat/*"]).hash(), base.hash());
        assert!(!serde_json::to_string(&base).unwrap().contains("outbox"));
        // The runs hold the right to use the tool and nothing of where it may go; the envelope keeps that.
        let pushing = with(&["git-push:origin/feat/*"]);
        assert!(pushing.outbox_tools().allows(&crate::permission::Permission::use_tool("git.push")));
        assert!(
            !pushing.outbox_tools().allows(&crate::permission::Permission::new(
                crate::permission::Action::Write,
                "git-push:origin/feat/a"
            ))
        );
        assert!(
            pushing.outbox_grants().unwrap().allows(&crate::permission::Permission::new(
                crate::permission::Action::Write,
                "git-push:origin/feat/a"
            ))
        );
        assert!(
            !pushing.grants().unwrap().allows(&crate::permission::Permission::use_tool("git.push")),
            "the work's own grants never hold it"
        );
    }

    #[test]
    fn contained_covers_any_command_but_only_the_tools_of_the_copy_and_never_changes_the_old_modes() {
        let base =
            Envelope { max_cost_micros: 1, max_active_minutes: 1, max_rounds: 1, max_agents: 1, ..Default::default() };
        let contained = Envelope { permissions: PermissionMode::Contained, ..base.clone() };
        for (program, args) in
            [("sh", vec!["-c", "ls | wc -l"]), ("node", vec!["-e", "1"]), ("find", vec!["."]), ("ls", vec![])]
        {
            let call = json!({"program": program, "args": args});
            assert!(contained.covers_call(EXEC_TOOL, &call), "{program}");
            assert!(!base.covers_call(EXEC_TOOL, &call), "the other modes still read the text: {program}");
        }
        // Not a command at all.
        for call in [json!({}), json!({"program": 3}), json!({"program": "ls", "args": "x"})] {
            assert!(!contained.covers_call(EXEC_TOOL, &call), "{call}");
        }
        // The tools that leave the computer are never covered, in any mode.
        for id in ["git.push", "exec.fetch", "http.request", "slack.send_message", "mcp.x.y", "db.execute"] {
            assert!(!contained.covers_call(id, &json!({})), "{id}");
        }
        assert!(
            lifted_by_envelope("workspace.edit")
                && lifted_by_envelope("work.deliver")
                && !lifted_by_envelope("git.push")
        );
        assert_eq!("contained".parse::<PermissionMode>(), Ok(PermissionMode::Contained));
        assert_eq!(PermissionMode::Contained.as_str(), "contained");
        assert_ne!(base.hash(), contained.hash(), "the mode is part of what a person approves");
    }

    #[test]
    fn a_crew_can_only_share_out_what_the_envelope_grants_among_the_agents_it_names() {
        let mut env = Envelope {
            max_cost_micros: 1,
            max_active_minutes: 1,
            max_rounds: 1,
            max_agents: 2,
            agents: vec!["coder".into(), "reviewer".into()],
            access: vec!["read:*".into(), "write:src/*".into(), "exec:workspace".into()],
            disk_mb: 64,
            ..Envelope::default()
        };
        let plain_hash = env.hash();
        assert!(!serde_json::to_string(&env).unwrap().contains("crew"), "no crew, no new field, the old hash holds");
        env.crew.insert("coder".into(), vec!["write:src/lib.rs".into(), "exec:workspace".into()]);
        env.crew.insert("reviewer".into(), vec!["read:src/*".into()]);
        assert!(env.validate().is_ok(), "{:?}", env.validate());
        assert_ne!(plain_hash, env.hash(), "the crew is part of what a person approves");
        for (agent, entry, why) in [
            ("stranger", "read:*", "an agent the envelope does not name"),
            ("coder", "write:docs/*", "more than the envelope grants"),
            ("coder", "write:*", "wider than the envelope's own pattern"),
            ("coder", "git-push:origin/main", "reaches outside the work"),
            ("coder", "slack:#x", "a family that is not access"),
            ("coder", "exec:fetch", "the way to the network, which the envelope never granted"),
            ("coder", "repo:o/r:write", "writes to a forge"),
        ] {
            let mut bad = env.clone();
            bad.crew.insert(agent.into(), vec![entry.into()]);
            assert!(bad.validate().is_err(), "{why}: {agent} {entry}");
        }
        // Two crews that mean the same thing are equal and hash the same.
        let mut again = env.clone();
        again
            .crew
            .insert("coder".into(), vec!["exec:workspace".into(), "write:src/lib.rs".into(), "exec:workspace".into()]);
        assert_eq!(env.hash(), again.hash());
        assert!(env.crew_grants("coder").unwrap().unwrap().allows(&Permission::use_tool("exec.run")));
        assert!(env.crew_grants("nobody").is_none());
    }

    use super::*;
    use crate::permission::{Action, Permission};

    fn good() -> Envelope {
        Envelope {
            max_cost_micros: 5_000_000,
            max_active_minutes: 120,
            max_rounds: 8,
            max_agents: 4,
            agents: vec!["coder".into(), "reviewer".into()],
            access: vec!["read:*".into(), "write:src/*".into(), "git:ranzip/*:write".into()],
            commands: vec![vec!["cargo".into(), "test".into()], vec!["npm".into(), "test".into()], vec!["node".into()]],
            hosts: vec!["docs.rs".into()],
            disk_mb: 4096,
            permissions: Default::default(),
            crew: Default::default(),
            outbox: Default::default(),
        }
    }

    fn argv(line: &str) -> Vec<String> {
        line.split(' ').map(str::to_string).collect()
    }

    fn words(rule: &[&str]) -> Vec<String> {
        rule.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn a_reasonable_envelope_is_valid_and_each_limit_has_a_floor_and_a_ceiling() {
        assert_eq!(good().validate(), Ok(()));
        let cases: [(&str, Envelope); 8] = [
            ("no money", Envelope { max_cost_micros: 0, ..good() }),
            ("too much money", Envelope { max_cost_micros: MAX_COST_MICROS + 1, ..good() }),
            ("no time", Envelope { max_active_minutes: 0, ..good() }),
            ("more than a week", Envelope { max_active_minutes: MAX_ACTIVE_MINUTES + 1, ..good() }),
            ("no rounds", Envelope { max_rounds: 0, ..good() }),
            ("no agents at once", Envelope { max_agents: 0, ..good() }),
            ("too many at once", Envelope { max_agents: MAX_AGENTS as u32 + 1, ..good() }),
            ("a tiny disk", Envelope { disk_mb: 8, ..good() }),
        ];
        for (why, envelope) in cases {
            assert!(envelope.validate().is_err(), "{why}");
        }
        assert!(Envelope { agents: vec![], ..good() }.validate().is_err(), "an envelope with nobody in it");
        assert!(Envelope { agents: vec!["Not A Slug".into()], ..good() }.validate().is_err());
        assert!(Envelope::default().validate().is_err());
    }

    #[test]
    fn nothing_that_reaches_outside_the_computer_can_be_in_an_envelope() {
        for entry in [
            "git-push:origin/main",
            "chat:slack:#alerts:write",
            "chat:discord:123456789012345678",
            "db:prod",
            "db:prod:write",
            "jira:ENG:write",
            "mcp:github",
            "http:api.example.com",
            "repo:acme/api:write",
            "write:../outside",
            "nonsense",
        ] {
            let envelope = Envelope { access: vec![entry.into()], ..good() };
            assert!(envelope.validate().is_err(), "{entry} must be refused");
        }
        for entry in [
            "read:src/*",
            "write:docs/*",
            "git:main",
            "git:feat/*:write",
            "project:ENG:write",
            "task:ENG-1",
            "org:team",
            "code:python",
            "repo:acme/api",
            "agent:coder",
            "exec:workspace",
            "exec:fetch",
        ] {
            let envelope = Envelope { access: vec![entry.into()], ..good() };
            assert_eq!(envelope.validate(), Ok(()), "{entry}");
        }
    }

    #[test]
    fn a_command_rule_names_a_program_and_never_a_shell_or_a_way_to_run_text() {
        for rule in [
            vec!["sh", "-c", "make"],
            vec!["bash"],
            vec!["/usr/bin/cargo", "test"],
            vec!["..\\cargo.exe"],
            vec!["cmd.exe", "/C"],
            vec!["env", "cargo"],
            vec!["xargs"],
            vec!["git", "push"],
            vec!["curl", "http://x"],
            vec!["npx", "tool"],
            vec!["awk", "BEGIN{system(\"id\")}"],
            vec!["node", "-e", "1"],
            vec!["python3", "-c", "1"],
            vec!["perl", "-pe", "1"],
            vec!["ruby", "--eval", "1"],
            vec!["cargo", "te\nst"],
            vec![],
        ] {
            let envelope = Envelope { commands: vec![words(&rule)], ..good() };
            assert!(envelope.validate().is_err(), "{rule:?} must be refused");
        }
        for rule in [
            vec!["cargo", "test"],
            vec!["cargo", "clippy", "--", "-D", "warnings"],
            vec!["npm", "run", "test"],
            vec!["node", "--test"],
            vec!["python3", "-m", "pytest"],
            vec!["make", "check"],
        ] {
            let envelope = Envelope { commands: vec![words(&rule)], ..good() };
            assert_eq!(envelope.validate(), Ok(()), "{rule:?}");
        }
    }

    #[test]
    fn the_programs_and_flags_that_run_text_are_found_whatever_their_spelling() {
        for rule in [
            vec!["python3.12", "-c", "1"],
            vec!["node18", "-e", "1"],
            vec!["pypy3", "-c", "1"],
            vec!["Rscript", "-e", "1"],
            vec!["deno", "eval", "1"],
            vec!["bun", "x", "tool"],
            vec!["python3", "-m", "timeit", "1"],
            vec!["node", "--require", "evil.js"],
            vec!["node", "--import=evil.mjs"],
            vec!["perl", "-MO=Deparse"],
            vec!["php", "-r", "1"],
            vec!["gh", "pr", "create"],
            vec!["aws", "s3", "ls"],
            vec!["find", ".", "-exec", "x"],
            vec!["sed", "-i", "s/a/b/", "f"],
            vec!["cargo"],
            vec!["npm"],
            vec!["npm", "install"],
            vec!["cargo", "install", "x"],
            vec!["cargo", "run", "--config", "x=1"],
            vec!["cargo", "test", "-Zunstable-options"],
            vec!["pip", "download", "x"],
            vec!["wscript", "x.js"],
            vec!["cmd.exe."],
        ] {
            let envelope = Envelope { commands: vec![words(&rule)], ..good() };
            assert!(envelope.validate().is_err(), "{rule:?} must be refused");
        }
        // A flag that means something else, and words that belong to the script, are not mistaken for code.
        let envelope = Envelope {
            commands: vec![words(&["python3"]), words(&["node"]), words(&["pytest"]), words(&["cargo", "test"])],
            ..good()
        };
        assert_eq!(envelope.validate(), Ok(()));
        for line in [
            "python3 tools/run.py -p 80",
            "python3 -m pytest -x",
            "node --test",
            "node build.js --print",
            "pytest -x -p no:cacheprovider",
            "cargo test -- --nocapture",
        ] {
            assert!(envelope.allows_command(&argv(line)), "{line}");
        }
        for line in [
            "python3 -c 1",
            "python3.11 -c 1",
            "node -e 1",
            "node --require x tests.js",
            "python3 -m timeit x",
            "cargo test --config a=b",
            "cargo test -Zbuild-std",
        ] {
            assert!(!envelope.allows_command(&argv(line)), "{line}");
        }
    }

    #[test]
    fn an_envelope_cannot_ask_an_agent_it_does_not_name_or_reach_a_host_that_is_not_a_site() {
        for entry in ["agent:*", "agent:writer"] {
            assert!(Envelope { access: vec![entry.into()], ..good() }.validate().is_err(), "{entry}");
        }
        assert_eq!(Envelope { access: vec!["agent:coder".into()], ..good() }.validate(), Ok(()));
        for host in [
            "*",
            "localhost",
            "127.0.0.1",
            "10.0.0.5",
            "169.254.169.254",
            "service.internal",
            "printer.local",
            "[::1]",
            "a",
            "*.com.*",
        ] {
            assert!(Envelope { hosts: vec![host.into()], ..good() }.validate().is_err(), "{host}");
        }
        for host in ["docs.rs", "crates.io", "api.example.org"] {
            assert_eq!(Envelope { hosts: vec![host.into()], ..good() }.validate(), Ok(()), "{host}");
        }
    }

    #[test]
    fn a_command_line_is_allowed_only_when_a_rule_starts_it() {
        let envelope = good();
        for line in ["cargo test", "cargo test --lib -- --nocapture", "npm test", "node script.js"] {
            assert!(envelope.allows_command(&argv(line)), "{line}");
        }
        for line in [
            "cargo",
            "cargo build",
            "cargo publish",
            "npm install",
            "/usr/bin/cargo test",
            "./cargo test",
            "sh -c cargo",
            "git status",
            "node -e process.exit()",
            "node -pe 1",
            "node --eval=1",
            "rm -rf src",
            "",
        ] {
            let words: Vec<String> = line.split_whitespace().map(str::to_string).collect();
            assert!(!envelope.allows_command(&words), "{line:?} must not be allowed");
        }
        assert!(!envelope.allows_command(&words(&["cargo", "test", "a\nb"])), "a control character in a word");
        for program in ["cargo.", "cargo ", "cаrgo", "car\u{200b}go"] {
            assert!(!envelope.allows_command(&words(&[program, "test"])), "{program:?}: not a program name as typed");
        }
        assert!(!Envelope::default().allows_command(&argv("cargo test")), "nothing is allowed by default");
    }

    #[test]
    fn a_rule_that_allows_an_interpreter_never_lets_it_run_code_from_the_command_line() {
        let envelope = Envelope { commands: vec![vec!["python3".into()]], ..good() };
        assert!(envelope.allows_command(&argv("python3 tools/check.py")));
        assert!(envelope.allows_command(&argv("python3 -m pytest")));
        assert!(!envelope.allows_command(&argv("python3 -c print(1)")));
        assert!(!envelope.allows_command(&argv("python3 -Sc 1")));
    }

    #[test]
    fn two_envelopes_that_mean_the_same_thing_have_the_same_hash_and_any_change_changes_it() {
        let a = good();
        let b = Envelope {
            agents: vec!["reviewer".into(), "coder".into(), "coder".into()],
            access: vec!["git:ranzip/*:write".into(), "write:src/*".into(), "read:*".into()],
            commands: vec![vec!["node".into()], vec!["npm".into(), "test".into()], vec!["cargo".into(), "test".into()]],
            hosts: vec!["DOCS.RS".into()],
            ..good()
        };
        assert_eq!(a.hash(), b.hash());
        assert_eq!(a.hash().len(), 64);
        for changed in [
            Envelope { max_cost_micros: a.max_cost_micros + 1, ..good() },
            Envelope { max_rounds: a.max_rounds + 1, ..good() },
            Envelope { agents: vec!["coder".into()], ..good() },
            Envelope { access: vec!["read:*".into()], ..good() },
            Envelope { commands: vec![], ..good() },
            Envelope { disk_mb: a.disk_mb + 1, ..good() },
        ] {
            assert_ne!(a.hash(), changed.hash());
        }
    }

    #[test]
    fn the_grants_are_the_access_the_agents_and_the_hosts_and_nothing_more() {
        let grants = good().grants().unwrap();
        assert!(grants.allows(&Permission::new(Action::Write, "git:ranzip/x")));
        assert!(grants.allows(&Permission::new(Action::Execute, "agent:coder")));
        assert!(grants.allows(&Permission::new(Action::Network, "http:docs.rs")));
        assert!(!grants.allows(&Permission::new(Action::Execute, "agent:writer")), "only the agents it names");
        assert!(
            !grants.allows(&Permission::new(Action::Write, "git-push:origin/ranzip/x")),
            "committing is not pushing"
        );
        assert!(!grants.allows(&Permission::new(Action::Write, "git:main")));
        assert!(!grants.allows(&Permission::new(Action::Network, "http:evil.example")));
        assert!(good().allows_agent("coder") && !good().allows_agent("writer"));
    }

    #[test]
    fn an_envelope_round_trips_and_refuses_a_field_it_does_not_know() {
        let text = serde_json::to_string(&good()).unwrap();
        assert_eq!(serde_json::from_str::<Envelope>(&text).unwrap(), good());
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        value["allow_everything"] = json!(true);
        assert!(serde_json::from_value::<Envelope>(value).is_err());
    }

    #[test]
    fn a_call_is_covered_unless_it_reaches_out_or_is_a_command_the_envelope_does_not_name() {
        let envelope = good();
        assert!(envelope.covers_call("workspace.write", &json!({"path": "src/a.rs"})));
        assert!(!envelope.covers_call("something.new", &json!({})), "a tool nobody listed asks until someone decides");
        assert!(!envelope.covers_call("files.write", &json!({})), "only the tools of a piece of work are listed");
        assert!(envelope.covers_call(EXEC_TOOL, &json!({"program": "cargo", "args": ["test", "--lib"]})));
        assert!(!envelope.covers_call(EXEC_TOOL, &json!({"program": "cargo", "args": ["publish"]})));
        assert!(
            !envelope.covers_call(EXEC_TOOL, &json!({"program": "cargo", "args": ["test"], "extra": 1})),
            "an argument it does not know"
        );
        assert!(!envelope.covers_call(EXEC_TOOL, &json!({"args": ["test"]})));
        for tool in [
            "git.push",
            FETCH_TOOL,
            "github.create_issue",
            "gitlab.comment",
            "slack.send_message",
            "mcp.x.y",
            "db.execute",
            "memory.remember",
            "tasks.move",
        ] {
            assert!(!envelope.covers_call(tool, &json!({})), "{tool}");
        }
    }

    #[test]
    fn the_command_line_of_a_call_is_read_only_from_the_arguments_it_expects() {
        assert_eq!(command_line(&json!({"program": "cargo", "args": ["test", "-q"]})), Some(argv("cargo test -q")));
        assert_eq!(command_line(&json!({"program": "make"})), Some(argv("make")));
        assert_eq!(
            command_line(&json!({"program": "make", "args": null, "cwd": "sub", "timeout_seconds": 60})),
            Some(argv("make"))
        );
        for bad in [
            json!(null),
            json!([]),
            json!({"args": []}),
            json!({"program": 1}),
            json!({"program": "x", "args": [1]}),
            json!({"program": "x", "args": "y"}),
            json!({"program": "x", "shell": true}),
        ] {
            assert_eq!(command_line(&bad), None, "{bad}");
        }
    }

    #[test]
    fn an_install_names_packages_of_the_registry_and_never_a_place() {
        let ok = |v: Value| install_request(&v).unwrap_or_else(|e| panic!("{v}: {e}"));
        let got = ok(
            json!({"kind": "npm", "packages": ["express", "express@4.19.2", "@types/node@^20", "left-pad@>=1 <2", "x@latest"], "dev": true, "cwd": "api"}),
        );
        assert_eq!((got.packages.len(), got.dev, got.cwd.as_str()), (5, true, "api"));
        assert_eq!(ok(json!({"kind": "npm"})).cwd, ".");
        for bad in [
            json!({"kind": "npm", "packages": ["git+https://example.com/x.git"]}),
            json!({"kind": "npm", "packages": ["x@git+ssh://example.com/x.git"]}),
            json!({"kind": "npm", "packages": ["https://example.com/x.tgz"]}),
            json!({"kind": "npm", "packages": ["x@https://example.com/x.tgz"]}),
            json!({"kind": "npm", "packages": ["file:../x"]}),
            json!({"kind": "npm", "packages": ["x@file:../x"]}),
            json!({"kind": "npm", "packages": ["link:../x"]}),
            json!({"kind": "npm", "packages": ["npm:other@1"]}),
            json!({"kind": "npm", "packages": ["x@npm:other@1"]}),
            json!({"kind": "npm", "packages": ["github:user/repo"]}),
            json!({"kind": "npm", "packages": ["user/repo"]}),
            json!({"kind": "npm", "packages": ["../x"]}),
            json!({"kind": "npm", "packages": ["/abs/path"]}),
            json!({"kind": "npm", "packages": ["-g"]}),
            json!({"kind": "npm", "packages": ["--registry=https://example.com"]}),
            json!({"kind": "npm", "packages": ["x y"]}),
            json!({"kind": "npm", "packages": ["Express"]}),
            json!({"kind": "npm", "packages": [""]}),
            json!({"kind": "npm", "packages": ["x@"]}),
            json!({"kind": "npm", "packages": [7]}),
            json!({"kind": "npm", "packages": "express"}),
            json!({"kind": "npm", "packages": ["x"], "dev": "yes"}),
            json!({"kind": "npm", "registry": "https://example.com"}),
            json!({"kind": "pnpm"}),
            json!({"kind": "cargo"}),
            json!({}),
            json!("npm"),
            json!({"kind": "npm", "cwd": 3}),
        ] {
            assert!(install_request(&bad).is_err(), "{bad} must be refused");
        }
        let many: Vec<String> = (0..=MAX_INSTALL_PACKAGES).map(|i| format!("pkg{i}")).collect();
        assert!(install_request(&json!({"kind": "npm", "packages": many})).is_err());
    }

    #[test]
    fn an_install_is_lifted_only_by_the_envelope_that_holds_the_right_and_the_fetch_never_is() {
        let with = Envelope { access: vec!["read:*".into(), INSTALL_NPM_ACCESS.into()], ..good() };
        assert_eq!(with.validate(), Ok(()));
        let call = json!({"kind": "npm", "packages": ["express@^4"]});
        assert!(with.covers_call(INSTALL_TOOL, &call));
        assert!(!good().covers_call(INSTALL_TOOL, &call), "an envelope without the right does not lift it");
        assert!(
            !with.covers_call(INSTALL_TOOL, &json!({"kind": "npm", "packages": ["git+https://example.com/x.git"]}))
        );
        assert!(!with.covers_call(INSTALL_TOOL, &json!({"kind": "pnpm"})));
        assert!(!with.covers_call(FETCH_TOOL, &json!({"kind": "npm"})), "the fetch step always asks");
        assert!(LIFTED_OPEN_WORLD.contains(&INSTALL_TOOL) && !LIFTED_OPEN_WORLD.contains(&FETCH_TOOL));
        assert!(!NEVER_UNATTENDED.contains(&INSTALL_TOOL));
        // The right is part of the envelope a person approves, so it changes the hash.
        assert_ne!(with.hash(), Envelope { access: vec!["read:*".into()], ..good() }.hash());
        let granted = with.grants().unwrap();
        assert!(granted.allows(&crate::permission::Permission::use_tool(INSTALL_TOOL)));
        assert!(!good().grants().unwrap().allows(&crate::permission::Permission::use_tool(INSTALL_TOOL)));
    }

    #[test]
    fn the_application_and_the_browser_are_lifted_only_where_the_sandbox_holds_the_work_in_and_the_right_was_approved()
    {
        let contained = Envelope {
            access: vec!["read:*".into(), BROWSER_ACCESS.into()],
            permissions: PermissionMode::Contained,
            ..good()
        };
        assert_eq!(contained.validate(), Ok(()));
        let start = json!({"program": "node", "args": ["server.js"], "ready_seconds": 20});
        assert!(contained.covers_call(APP_START_TOOL, &start));
        for tool in BROWSER_TOOLS {
            let call = if *tool == APP_START_TOOL { start.clone() } else { json!({"path": "/"}) };
            assert!(contained.covers_call(tool, &call), "{tool}");
            assert!(lifted_by_envelope(tool) && !never_unattended(tool), "{tool}");
            // Each of them is refused for a work that was not approved with the right, and where nothing but a person's say holds it in.
            assert!(
                !Envelope { permissions: PermissionMode::Contained, ..good() }.covers_call(tool, &json!({})),
                "{tool}"
            );
            for mode in [PermissionMode::Manual, PermissionMode::Bypass] {
                assert!(!Envelope { permissions: mode, ..contained.clone() }.covers_call(tool, &json!({})), "{tool}");
            }
        }
        // What starts is a program and its arguments, never a shell string or anything else.
        assert!(!contained.covers_call(APP_START_TOOL, &json!({"command": "node server.js"})));
        assert!(!contained.covers_call(APP_START_TOOL, &json!({"program": "node", "listen": "0.0.0.0"})));
        assert!(!contained.covers_call(APP_START_TOOL, &json!({"program": 3})));
        // The right changes what a person approves.
        assert_ne!(contained.hash(), Envelope { access: vec!["read:*".into()], ..contained.clone() }.hash());
        let granted = contained.grants().unwrap();
        for tool in BROWSER_TOOLS {
            assert!(granted.allows(&crate::permission::Permission::use_tool(tool)), "{tool}");
        }
        assert!(
            granted.allows(&crate::permission::Permission::new(crate::permission::Action::Execute, BROWSER_ACCESS))
        );
        assert!(
            !granted.allows(&crate::permission::Permission::use_tool(EXEC_TOOL)),
            "the browser is not a way to run commands"
        );
    }
}
