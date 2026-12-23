//! `exec.run` and `exec.fetch`: run a command in the copy of a repository a piece of work happens in (ADR-0094).
//!
//! `exec.run` runs one program with its arguments, never through a shell, in the operating system's sandbox ([`crate::confine`]): it
//! can write in the copy and in a folder of its own for caches and build output, read the system and the language toolchains, and
//! nothing else of the person's, and it has no network. Every call asks a person, unless the envelope of the work names the command
//! (ADR-0093). Where the system cannot confine files and the network (Windows) a person must approve each call, and the approval card
//! says so.
//!
//! `exec.fetch` is the step with the network on: it prepares the dependencies of a build with a fixed command (`cargo fetch`,
//! `npm ci --ignore-scripts`, …) so that the commands that follow can work offline. It always asks a person, and no envelope lifts it.
//! `exec.install` is the same for adding npm packages to a new project; a work's envelope may lift it, and only it (ADR-0100).

use std::ffi::OsString;
use std::path::{Component, Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ranzip_core::{Action, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSource, ToolSpec};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use crate::confine::{Native, enforced};
use crate::exec::CommandSpec;

/// The longest a command may run.
pub const MAX_SECONDS: u64 = 600;
/// How long a command runs when `timeout_seconds` is left out.
pub const DEFAULT_SECONDS: u64 = 120;
/// The most of each output returned.
pub const MAX_OUTPUT_BYTES: usize = 64 * 1024;
/// How much of each output is returned when `max_output_bytes` is left out.
pub const DEFAULT_OUTPUT_BYTES: usize = 32 * 1024;
/// The most arguments one command has.
pub const MAX_ARGS: usize = 128;
/// The longest argument.
pub const MAX_ARG_CHARS: usize = 1000;

/// What the tools need to know about where Ranzip keeps its things.
#[derive(Clone, Debug)]
pub struct ExecConfig {
    /// Where a folder of caches and build output is made for each copy.
    pub state_dir: PathBuf,
    /// Ranzip's data folder, which a command can never read.
    pub data_home: PathBuf,
}

impl ExecConfig {
    /// The folder a copy keeps its caches and build output in, so whoever removes the copy removes it too.
    pub fn state_for(&self, root: &Path) -> PathBuf {
        state_of(self, root)
    }
}

/// The most commands that run at the same time, for all copies together.
const MAX_AT_ONCE: usize = 4;

fn gate() -> &'static tokio::sync::Semaphore {
    static GATE: std::sync::OnceLock<tokio::sync::Semaphore> = std::sync::OnceLock::new();
    GATE.get_or_init(|| tokio::sync::Semaphore::new(MAX_AT_ONCE))
}

/// The longest a whole command line may be, in characters: a card shows all of it or the call is not made.
pub const MAX_LINE_CHARS: usize = 600;

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

/// The commands `exec.fetch` may run, by the kind of project: nothing the model writes reaches them.
fn fetch_command(kind: &str) -> Option<&'static [&'static str]> {
    Some(match kind {
        "cargo" => &["cargo", "fetch", "--locked"],
        "npm" => &["npm", "ci", "--ignore-scripts", "--no-audit", "--no-fund"],
        "pnpm" => &["pnpm", "install", "--frozen-lockfile", "--ignore-scripts", "--ignore-pnpmfile"],
        "yarn" => &["yarn", "install", "--frozen-lockfile", "--ignore-scripts"],
        "go" => &["go", "mod", "download"],
        _ => return None,
    })
}

/// Whether a name is `.git` as a file system reads it (without case, and without the dots and spaces Windows drops, or its short name).
fn is_git_name(name: &str) -> bool {
    let trimmed = name.trim_end_matches(['.', ' ']).to_ascii_lowercase();
    trimmed == ".git" || trimmed.starts_with("git~")
}

/// Project files that would make a package manager run something other than what `exec.fetch` says, and the words that say so: the
/// fetch is refused for such a project, and a person can prepare it by hand.
fn risky_project_file(cwd: &Path, kind: &str) -> Option<String> {
    let read = |relative: &str| std::fs::read_to_string(cwd.join(relative)).ok();
    let found = |relative: &str, words: &[&str]| {
        read(relative).filter(|text| words.iter().any(|w| text.contains(w))).map(|_| relative.to_string())
    };
    match kind {
        "pnpm" => std::fs::symlink_metadata(cwd.join(".pnpmfile.cjs"))
            .ok()
            .map(|_| ".pnpmfile.cjs".into())
            .or_else(|| found(".npmrc", &["script-shell", "node-options"])),
        "yarn" => found(".yarnrc.yml", &["yarnPath", "plugins"])
            .or_else(|| found(".yarnrc", &["yarn-path", "yarnPath"]))
            .or_else(|| found(".npmrc", &["script-shell", "node-options"])),
        "npm" => found(".npmrc", &["script-shell", "node-options", "git="]),
        "cargo" => found(".cargo/config.toml", &["credential", "wrapper"])
            .or_else(|| found(".cargo/config", &["credential", "wrapper"])),
        "go" => found("go.work", &["toolchain"]),
        _ => None,
    }
}

/// Files a command left in the folder of caches that a package manager reads as its settings, taken away before the network is used.
fn clear_settings(state: &Path) {
    for relative in [
        ".npmrc",
        ".yarnrc",
        ".yarnrc.yml",
        ".pnpmfile.cjs",
        ".cargo/config",
        ".cargo/config.toml",
        ".config/pnpm/rc",
        "cargo/config",
        "cargo/config.toml",
        "cargo/credentials",
        "cargo/credentials.toml",
    ] {
        let _ = std::fs::remove_file(state.join(relative));
    }
}

/// A folder inside `root` (relative, no `..`, never inside `.git`), after following links.
fn inside(root: &Path, relative: &str) -> Result<PathBuf, ToolError> {
    let path = Path::new(relative);
    let mut clean = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => {
                if is_git_name(&name.to_string_lossy()) {
                    return Err(failed("A command does not run inside a .git folder."));
                }
                clean.push(name);
            }
            Component::CurDir => {}
            _ => return Err(failed("`cwd` is a folder of the workspace, relative to its top, with no `..`.")),
        }
    }
    let real = std::fs::canonicalize(root.join(&clean))
        .map_err(|_| failed(format!("There is no such folder in the workspace: {relative}.")))?;
    if !real.starts_with(root) || !real.is_dir() {
        return Err(failed("`cwd` leads outside the workspace, or is not a folder."));
    }
    if real
        .strip_prefix(root)
        .is_ok_and(|rest| rest.components().any(|c| is_git_name(&c.as_os_str().to_string_lossy())))
    {
        return Err(failed("A command does not run inside a .git folder."));
    }
    Ok(real)
}

/// The folder a copy keeps its caches and build output in: one for each copy, named by a hash of where the copy is.
fn state_of(config: &ExecConfig, root: &Path) -> PathBuf {
    let digest = Sha256::digest(root.to_string_lossy().as_bytes());
    let name: String = digest.iter().take(8).map(|b| format!("{b:02x}")).collect();
    config.state_dir.join(name)
}

/// The confinement of a command in `root`, with the caches in a folder of their own.
fn confinement(config: &ExecConfig, root: &Path, network: bool) -> Result<Native, ToolError> {
    confinement_with(config, state_of(config, root), root, network)
}

/// [`confinement`] with the folder of the caches said, for a program run in a copy made to try the work's system.
fn confinement_with(config: &ExecConfig, state: PathBuf, root: &Path, network: bool) -> Result<Native, ToolError> {
    std::fs::create_dir_all(&state).map_err(|e| failed(format!("The folder for caches could not be made: {e}")))?;
    let mut native = Native::new(state, Vec::new(), network, Some(&config.data_home))
        .with_own_folders([(root.to_path_buf(), true)])
        .map_err(|e| failed(e.0))?
        .with_sealed([root.join(".git")])
        .with_build_toolchains();
    native.prepare().map_err(|e| failed(e.0))?;
    Ok(native)
}

/// The confinement of a command in `root`, for the other tools of this crate that run a program.
pub(crate) fn confinement_of(config: &ExecConfig, root: &Path, network: bool) -> Result<Native, ToolError> {
    confinement(config, root, network)
}

/// What every command is told about where its caches and build output go, so they stay out of the copy (and out of what is committed).
fn environment(native: &Native, offline: bool) -> Vec<(String, OsString)> {
    let own = &native.own_dir;
    let mut env: Vec<(String, OsString)> = vec![
        ("CARGO_HOME".into(), own.join("cargo").into()),
        ("CARGO_TARGET_DIR".into(), own.join("target").into()),
        ("GOPATH".into(), own.join("go").into()),
        ("GOCACHE".into(), own.join("go-build").into()),
        ("NO_UPDATE_NOTIFIER".into(), "1".into()),
        ("CI".into(), "1".into()),
    ];
    if offline {
        env.extend([
            ("CARGO_NET_OFFLINE".to_string(), OsString::from("true")),
            ("npm_config_offline".into(), "true".into()),
            ("GOFLAGS".into(), "-mod=mod".into()),
            ("GOPROXY".into(), "off".into()),
        ]);
    }
    // The compilers are the person's own, read-only; the places they would write stay in the folder of caches.
    if let Some(rustup) = native.home.as_ref().map(|h| h.join(".rustup")).filter(|p| p.exists()) {
        env.push(("RUSTUP_HOME".into(), rustup.into()));
    }
    env
}

/// What a command may have left in the git folder of the copy, taken away: git runs the hooks in it, outside any sandbox, whenever a
/// person's git or editor opens the folder. Where the system cannot keep the folder read-only (everywhere but macOS) this is what is done
/// about it; Ranzip's own git never runs a hook, and refuses a copy whose configuration could run something.
fn sanitize(root: &Path) {
    let hooks = root.join(".git").join("hooks");
    if std::fs::symlink_metadata(&hooks).is_ok() {
        let _ = std::fs::remove_dir_all(&hooks).or_else(|_| std::fs::remove_file(&hooks));
        let _ = std::fs::create_dir(&hooks);
    }
}

fn ran(outcome: &crate::exec::CommandOutcome, ctx: &ToolContext) -> Value {
    json!({
        "exit_code": outcome.exit,
        "timed_out": outcome.timed_out,
        "truncated": outcome.truncated,
        "confined": outcome.confined,
        "stdout": ranzip_core::redact_text(&outcome.stdout),
        "stderr": ranzip_core::redact_text(&outcome.stderr),
        // What a delivery points at as the proof that a command ran and how it ended.
        "call_id": ctx.call_id.0,
    })
}

fn workspace_of(ctx: &ToolContext) -> Result<PathBuf, ToolError> {
    let root =
        ctx.workspace_root.as_ref().ok_or_else(|| failed("No workspace folder is configured for this execution."))?;
    std::fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))
}

/// The arguments of `exec.run`, checked.
struct RunArguments {
    program: String,
    args: Vec<String>,
    cwd: String,
    timeout: Duration,
    max_output: usize,
}

fn run_arguments(args: &Value) -> Result<RunArguments, ToolError> {
    let object = args.as_object().ok_or_else(|| failed("The arguments are not an object."))?;
    if let Some(unknown) = object
        .keys()
        .find(|k| !matches!(k.as_str(), "program" | "args" | "cwd" | "timeout_seconds" | "max_output_bytes"))
    {
        return Err(failed(format!("`{unknown}` is not something exec.run takes.")));
    }
    let words = ranzip_core::command_line(args)
        .ok_or_else(|| failed("`program` is the program, and `args` a list of text."))?;
    let (program, rest) = words.split_first().ok_or_else(|| failed("Name the program to run."))?;
    if program.is_empty()
        || rest.len() > MAX_ARGS
        || words.iter().any(|w| w.chars().count() > MAX_ARG_CHARS || w.contains('\0'))
    {
        return Err(failed(format!(
            "A command has a program and at most {MAX_ARGS} arguments of {MAX_ARG_CHARS} characters."
        )));
    }
    if words.iter().map(|w| show_word(w).chars().count() + 1).sum::<usize>() > MAX_LINE_CHARS {
        return Err(failed(format!(
            "A command line of more than {MAX_LINE_CHARS} characters is not run, because a person could not read all of it before approving. Put the arguments in a file the program reads."
        )));
    }
    let number = |key: &str, low: u64, high: u64, default: u64| -> Result<u64, ToolError> {
        match object.get(key) {
            None | Some(Value::Null) => Ok(default),
            Some(value) => match value.as_u64() {
                Some(n) if (low..=high).contains(&n) => Ok(n),
                _ => Err(failed(format!("`{key}` is a whole number from {low} to {high}."))),
            },
        }
    };
    let cwd = match object.get("cwd") {
        None | Some(Value::Null) => ".".to_string(),
        Some(Value::String(s)) if s.len() <= 512 && !s.contains('\0') => s.clone(),
        Some(_) => return Err(failed("`cwd` is text.")),
    };
    Ok(RunArguments {
        program: program.clone(),
        args: rest.to_vec(),
        cwd,
        timeout: Duration::from_secs(number("timeout_seconds", 1, MAX_SECONDS, DEFAULT_SECONDS)?),
        max_output: number("max_output_bytes", 1024, MAX_OUTPUT_BYTES as u64, DEFAULT_OUTPUT_BYTES as u64)? as usize,
    })
}

fn caution() -> &'static str {
    if enforced().files { "" } else { " This system cannot keep the command to the copy's folder or off the network." }
}

/// A word as a person reads it on a card: as it is when it is plain, else in quotes with every character that is not plain written out,
/// so no word can pass for two or hide a line break, a control or a bidirectional character.
pub fn show_word(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '/' | ':' | '=' | '@' | '+' | ','));
    if plain {
        return word.to_string();
    }
    let mut out = String::from("'");
    for c in word.chars() {
        match c {
            '\'' => out.push_str("'\\''"),
            c if c.is_control()
                || matches!(c, '\u{200b}'..='\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' | '\u{feff}') =>
            {
                out.push_str(&format!("\\u{{{:04x}}}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('\'');
    out
}

/// The command line as the card shows it, in full, and with secrets taken out.
pub fn shown_line(words: &[String]) -> String {
    ranzip_core::redact_text(&words.iter().map(|w| show_word(w)).collect::<Vec<_>>().join(" "))
}

/// The `exec.run` tool.
pub struct RunTool {
    config: ExecConfig,
    spec: ToolSpec,
}

impl RunTool {
    /// A new tool.
    pub fn new(config: ExecConfig) -> Self {
        let schema = json!({
            "type": "object",
            "properties": {
                "program": {"type": "string", "minLength": 1, "maxLength": MAX_ARG_CHARS, "description": "The program, by its name (such as cargo or npm) or a path in the workspace. It is run with no shell."},
                "args": {"type": "array", "maxItems": MAX_ARGS, "items": {"type": "string", "maxLength": MAX_ARG_CHARS}, "description": "Its arguments, one by one"},
                "cwd": {"type": "string", "maxLength": 512, "description": "A folder of the workspace to run in (the top of it if left out)"},
                "timeout_seconds": {"type": "integer", "minimum": 1, "maximum": MAX_SECONDS, "description": "How long it may run (120 if left out)"},
                "max_output_bytes": {"type": "integer", "minimum": 1024, "maximum": MAX_OUTPUT_BYTES, "description": "How much of each output to return (32768 if left out)"}
            },
            "required": ["program"],
            "additionalProperties": false
        });
        let mut spec = ToolSpec::new(
            ranzip_core::EXEC_TOOL,
            "Run a command",
            "Runs one program with its arguments in the workspace, such as `cargo test` or `npm test`, and returns its exit code and what it printed. It cannot reach the network or any file outside the workspace and its own folder for caches. Dependencies are fetched first with exec.fetch.",
            schema,
        );
        spec.source = ToolSource::Sandbox;
        spec.timeout_ms = (MAX_SECONDS + 60) * 1000;
        spec.max_output_bytes = 192 * 1024;
        spec.requires_approval = true;
        // Where the system cannot confine it, only a person who is looking may approve it, and no envelope lifts it.
        let confined = enforced().files;
        spec.approval_by_person_only = !confined;
        spec.annotations =
            ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: !confined };
        spec.required_permissions = vec![Permission::new(Action::Execute, "exec:workspace")];
        Self { config, spec }
    }
}

#[async_trait]
impl Tool for RunTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        let words = ranzip_core::command_line(args)?;
        let folder = match args.get("cwd").and_then(Value::as_str) {
            Some(cwd) if cwd != "." && !cwd.is_empty() => format!(" in {}", show_word(cwd)),
            _ => String::new(),
        };
        Some(format!("Run “{}”{folder} in the workspace.{}", shown_line(&words), caution()))
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let asked = run_arguments(&args)?;
        let root = workspace_of(ctx)?;
        let cwd = inside(&root, &asked.cwd)?;
        // A program named by a place is one in the workspace: what is beside a program outside it would be made readable too.
        if asked.program.contains(['/', '\\']) {
            let place = if Path::new(&asked.program).is_absolute() {
                PathBuf::from(&asked.program)
            } else {
                cwd.join(&asked.program)
            };
            let real = std::fs::canonicalize(&place)
                .map_err(|_| failed(format!("There is no program at {}.", asked.program)))?;
            if !real.starts_with(&root) {
                return Err(failed(
                    "A program given by its place is one in the workspace. Name any other by its name, such as cargo.",
                ));
            }
        }
        let _slot = gate().acquire().await.map_err(|_| failed("Commands cannot be run now."))?;
        let config = self.config.clone();
        let native = tokio::task::spawn_blocking({
            let root = root.clone();
            move || confinement(&config, &root, false)
        })
        .await
        .map_err(|e| failed(format!("The command could not be prepared: {e}")))??;
        let spec = CommandSpec {
            program: asked.program,
            args: asked.args,
            cwd,
            env: environment(&native, true),
            timeout: asked.timeout,
            max_output: asked.max_output,
            allow_unconfined: true,
        };
        let outcome = tokio::select! {
            _ = ctx.cancel.cancelled() => return Err(failed("Cancelled.")),
            outcome = native.run(spec) => outcome.map_err(|e| failed(e.0))?,
        };
        sanitize(&root);
        Ok(ran(&outcome, ctx))
    }
}

/// Everything a long-lived program of a work needs, worked out from the arguments of a call the same way `exec.run` works out a command:
/// the same checks of the program, its arguments and the folder it runs in, the same confinement, plus one port of the loopback.
pub struct AppPlan {
    /// The workspace, with links followed.
    pub root: PathBuf,
    /// The folder the program runs in.
    pub cwd: PathBuf,
    /// The program, as named.
    pub program: String,
    /// Its arguments.
    pub args: Vec<String>,
    /// How long it has to start listening, when the call said.
    pub ready_seconds: Option<u64>,
    /// Its confinement: the copy's folders, no network but `port`.
    pub native: Native,
    /// What it is told about where its caches go.
    pub env: Vec<(String, OsString)>,
}

/// Check a call of `app.start` and make the plan to run the application of the work at `work` in `tree`, a copy made to try it
/// ([`crate::trial`]). The arguments are those of `exec.run` without the limits, and `ready_seconds`. The caches are those of the
/// work, so nothing is built again for having been copied.
pub fn plan_trial(
    config: &ExecConfig,
    work: &Path,
    tree: &Path,
    args: &Value,
    port: u16,
) -> Result<AppPlan, ToolError> {
    let root = std::fs::canonicalize(tree).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let state = state_of(config, work);
    let mut args = args.clone();
    let ready_seconds = match args.as_object_mut().and_then(|o| o.remove("ready_seconds")) {
        None | Some(Value::Null) => None,
        Some(value) => match value.as_u64() {
            Some(n) if (1..=120).contains(&n) => Some(n),
            _ => return Err(failed("`ready_seconds` is a whole number from 1 to 120.")),
        },
    };
    if args.as_object().is_some_and(|o| o.contains_key("timeout_seconds") || o.contains_key("max_output_bytes")) {
        return Err(failed("`app.start` takes `program`, `args`, `cwd` and `ready_seconds`."));
    }
    let asked = run_arguments(&args)?;
    let cwd = inside(&root, &asked.cwd)?;
    if asked.program.contains(['/', '\\']) {
        let place = if Path::new(&asked.program).is_absolute() {
            PathBuf::from(&asked.program)
        } else {
            cwd.join(&asked.program)
        };
        let real =
            std::fs::canonicalize(&place).map_err(|_| failed(format!("There is no program at {}.", asked.program)))?;
        if !real.starts_with(&root) {
            return Err(failed(
                "A program given by its place is one in the workspace. Name any other by its name, such as node.",
            ));
        }
    }
    let native = confinement_with(config, state, &root, false)?.with_loopback(port);
    let env = environment(&native, true);
    Ok(AppPlan { root, cwd, program: asked.program, args: asked.args, ready_seconds, native, env })
}

/// The folder a copy keeps its caches and build output in (see [`ExecConfig::state_for`]).
pub fn exec_state_dir(config: &ExecConfig, root: &Path) -> PathBuf {
    state_of(config, root)
}

/// The `exec.fetch` tool.
pub struct FetchTool {
    config: ExecConfig,
    spec: ToolSpec,
}

impl FetchTool {
    /// A new tool.
    pub fn new(config: ExecConfig) -> Self {
        let schema = json!({
            "type": "object",
            "properties": {
                "kind": {"type": "string", "enum": ["cargo", "npm", "pnpm", "yarn", "go"], "description": "The kind of project: which package manager prepares its dependencies"},
                "cwd": {"type": "string", "maxLength": 512, "description": "The folder of the project in the workspace (the top of it if left out)"}
            },
            "required": ["kind"],
            "additionalProperties": false
        });
        let mut spec = ToolSpec::new(
            ranzip_core::FETCH_TOOL,
            "Fetch dependencies",
            "Downloads the dependencies of the project with its package manager (cargo fetch, npm ci without install scripts, …), the only step that uses the network, so that exec.run can then build and test without it. A person approves every call.",
            schema,
        );
        spec.source = ToolSource::Sandbox;
        spec.timeout_ms = (MAX_SECONDS + 60) * 1000;
        spec.max_output_bytes = 192 * 1024;
        spec.requires_approval = true;
        spec.approval_by_person_only = true;
        spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: true, open_world: true };
        spec.required_permissions = vec![Permission::new(Action::Execute, "exec:fetch")];
        Self { config, spec }
    }
}

#[async_trait]
impl Tool for FetchTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        let kind = args.get("kind")?.as_str()?;
        let line = fetch_command(kind)?.join(" ");
        Some(format!(
            "Download the dependencies with “{line}”. It uses the network, and the project's own files and what is in its caches decide some of what it runs and which sites it contacts.{}",
            caution()
        ))
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let object = args.as_object().ok_or_else(|| failed("The arguments are not an object."))?;
        if let Some(unknown) = object.keys().find(|k| !matches!(k.as_str(), "kind" | "cwd")) {
            return Err(failed(format!("`{unknown}` is not something exec.fetch takes.")));
        }
        let kind = object.get("kind").and_then(Value::as_str).unwrap_or_default();
        let words = fetch_command(kind).ok_or_else(|| failed("`kind` is cargo, npm, pnpm, yarn or go."))?;
        let cwd = match object.get("cwd") {
            None | Some(Value::Null) => ".".to_string(),
            Some(Value::String(s)) if s.len() <= 512 && !s.contains('\0') => s.clone(),
            Some(_) => return Err(failed("`cwd` is text.")),
        };
        let root = workspace_of(ctx)?;
        let cwd = inside(&root, &cwd)?;
        if let Some(file) = risky_project_file(&cwd, kind) {
            return Err(failed(format!(
                "{file} would make {kind} run something other than a fetch, so Ranzip does not fetch for this project. Prepare it by hand, or remove that."
            )));
        }
        networked(
            &self.config,
            ctx,
            &root,
            cwd,
            words[0].to_string(),
            words[1..].iter().map(|w| w.to_string()).collect(),
        )
        .await
    }
}

/// Run one program with the network on, in the confinement of the copy: the shared body of the two tools that reach the network.
async fn networked(
    config: &ExecConfig,
    ctx: &ToolContext,
    root: &Path,
    cwd: PathBuf,
    program: String,
    args: Vec<String>,
) -> Result<Value, ToolError> {
    let _slot = gate().acquire().await.map_err(|_| failed("Commands cannot be run now."))?;
    let config = config.clone();
    let native = tokio::task::spawn_blocking({
        let root = root.to_path_buf();
        move || {
            let native = confinement(&config, &root, true)?;
            clear_settings(&native.own_dir);
            Ok::<_, ToolError>(native)
        }
    })
    .await
    .map_err(|e| failed(format!("The command could not be prepared: {e}")))??;
    let spec = CommandSpec {
        program,
        args,
        cwd,
        env: environment(&native, false),
        timeout: Duration::from_secs(MAX_SECONDS),
        max_output: DEFAULT_OUTPUT_BYTES,
        allow_unconfined: true,
    };
    let outcome = tokio::select! {
        _ = ctx.cancel.cancelled() => return Err(failed("Cancelled.")),
        outcome = native.run(spec) => outcome.map_err(|e| failed(e.0))?,
    };
    sanitize(root);
    Ok(ran(&outcome, ctx))
}

/// Settings of an npm project that would send an install somewhere else than the public registry, or give it credentials, or change how
/// it reaches the network. `exec.install` does not run for such a project: a person can prepare it by hand.
fn risky_npmrc(dir: &Path) -> bool {
    let Ok(text) = std::fs::read_to_string(dir.join(".npmrc")) else { return false };
    let words = [
        "script-shell",
        "node-options",
        "git=",
        "registry",
        "proxy",
        "cafile",
        "ca=",
        "strict-ssl",
        "_auth",
        "prefix",
        "globalconfig",
        "userconfig",
        "//",
    ];
    words.iter().any(|w| text.contains(w))
}

/// Whether a dependency of package.json is a plain version, range or tag of the registry. An address, a path, a git repository, a
/// `user/repo`, an alias (`npm:`), a `link:` or a `workspace:` all name something else and are not.
fn plain_dependency(spec: &str) -> bool {
    !spec.contains([':', '/', '\\', '#', '@'])
}

fn all_plain(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::String(spec) => plain_dependency(spec),
        serde_json::Value::Object(map) => map.values().all(all_plain),
        _ => true,
    }
}

/// Whether every `resolved` address of a lock file is on the public registry.
fn lock_stays_on_the_registry(value: &serde_json::Value) -> bool {
    match value {
        serde_json::Value::Object(map) => map.iter().all(|(key, v)| match (key.as_str(), v) {
            ("resolved", serde_json::Value::String(url)) => url.starts_with("https://registry.npmjs.org/"),
            _ => lock_stays_on_the_registry(v),
        }),
        serde_json::Value::Array(items) => items.iter().all(lock_stays_on_the_registry),
        _ => true,
    }
}

/// What in the project `exec.install` would run on makes it refuse, if anything: the file's name. npm reads the settings and the
/// dependencies of the project's own folder (the nearest one with a package.json, found going up from where it runs), and installs
/// everything package.json and the lock file list, not only the packages asked for. So the files are read from there, and every
/// folder between it and the root of the workspace is checked for a `.npmrc`, not only the folder the call named.
fn risky_install_project(root: &Path, cwd: &Path) -> Option<String> {
    let relative = |dir: &Path, name: &str| match dir.strip_prefix(root) {
        Ok(rest) if !rest.as_os_str().is_empty() => format!("{}/{name}", rest.display()),
        _ => name.to_string(),
    };
    let mut project = None;
    for dir in cwd.ancestors() {
        if risky_npmrc(dir) {
            return Some(relative(dir, ".npmrc"));
        }
        if project.is_none() && dir.join("package.json").is_file() {
            project = Some(dir);
        }
        if dir == root {
            break;
        }
    }
    let dir = project.unwrap_or(cwd);
    if let Some(manifest) = std::fs::read_to_string(dir.join("package.json"))
        .ok()
        .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok())
    {
        let sections =
            ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies", "overrides", "resolutions"];
        if sections.iter().any(|name| manifest.get(name).is_some_and(|section| !all_plain(section))) {
            return Some(relative(dir, "package.json"));
        }
    }
    for lock in ["package-lock.json", "npm-shrinkwrap.json"] {
        let value = std::fs::read_to_string(dir.join(lock))
            .ok()
            .and_then(|text| serde_json::from_str::<serde_json::Value>(&text).ok());
        if value.is_some_and(|value| !lock_stays_on_the_registry(&value)) {
            return Some(relative(dir, lock));
        }
    }
    None
}

/// The command `exec.install` runs: fixed but for the packages, which are checked names and versions. The registry is named here so no
/// setting of the project or of the environment chooses another, and install scripts never run.
fn install_command(request: &ranzip_core::envelope::InstallRequest) -> Vec<String> {
    let mut words: Vec<String> =
        ["npm", "install", "--ignore-scripts", "--no-audit", "--no-fund", "--registry=https://registry.npmjs.org/"]
            .into_iter()
            .map(str::to_string)
            .collect();
    if request.dev {
        words.push("--save-dev".into());
    }
    words.extend(request.packages.iter().cloned());
    words
}

/// The `exec.install` tool.
pub struct InstallTool {
    config: ExecConfig,
    spec: ToolSpec,
}

impl InstallTool {
    /// A new tool.
    pub fn new(config: ExecConfig) -> Self {
        let schema = json!({
            "type": "object",
            "properties": {
                "kind": {"type": "string", "enum": ["npm"], "description": "The package manager: npm"},
                "packages": {"type": "array", "maxItems": ranzip_core::envelope::MAX_INSTALL_PACKAGES, "items": {"type": "string", "maxLength": 300}, "description": "Packages of the public registry as `name` or `name@version` (for example `express@^4.19.0`); leave out to install what package.json lists and make the lock file when there is none"},
                "dev": {"type": "boolean", "description": "Add them as development dependencies"},
                "cwd": {"type": "string", "maxLength": 512, "description": "The folder of the project in the workspace (the top of it if left out)"}
            },
            "required": ["kind"],
            "additionalProperties": false
        });
        let mut spec = ToolSpec::new(
            ranzip_core::INSTALL_TOOL,
            "Install npm packages",
            "Adds packages of the public npm registry to the project (package.json and the lock file) and installs them, with the network on and no install scripts, so that exec.run can then build and test without the network. A person approves each call unless the work's envelope holds exec:install:npm.",
            schema,
        );
        spec.source = ToolSource::Sandbox;
        spec.timeout_ms = (MAX_SECONDS + 60) * 1000;
        spec.max_output_bytes = 192 * 1024;
        spec.requires_approval = true;
        spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: true, open_world: true };
        spec.required_permissions = vec![Permission::new(Action::Execute, "exec:install")];
        Self { config, spec }
    }
}

#[async_trait]
impl Tool for InstallTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        let request = ranzip_core::envelope::install_request(args).ok()?;
        Some(format!(
            "Install with “{}”. It uses the network, and no install scripts run.{}",
            shown_line(&install_command(&request)),
            caution()
        ))
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let request = ranzip_core::envelope::install_request(&args).map_err(failed)?;
        let root = workspace_of(ctx)?;
        let cwd = inside(&root, &request.cwd)?;
        if let Some(file) = risky_install_project(&root, &cwd) {
            return Err(failed(format!(
                "{file} would send npm to another registry or change how it reaches the network, so Ranzip does not install for this project. Prepare it by hand, or remove that."
            )));
        }
        let words = install_command(&request);
        networked(&self.config, ctx, &root, cwd, words[0].clone(), words[1..].to_vec()).await
    }
}

/// `exec.run`, `exec.fetch` and `exec.install`.
pub fn exec_tools(config: ExecConfig) -> Vec<Arc<dyn Tool>> {
    vec![
        Arc::new(RunTool::new(config.clone())),
        Arc::new(FetchTool::new(config.clone())),
        Arc::new(InstallTool::new(config)),
    ]
}

#[cfg(all(test, unix))]
mod tests {
    use ranzip_core::{ExecutionId, Grants, TenantId, ToolCallId};

    use super::*;

    struct Rig {
        _dir: tempfile::TempDir,
        root: PathBuf,
        config: ExecConfig,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let data_home = base.join("data");
        let root = data_home.join("work/1/tree");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(data_home.join("secret.txt"), "the data folder").unwrap();
        let config = ExecConfig { state_dir: data_home.join("exec"), data_home };
        Rig { _dir: dir, root, config }
    }

    fn ctx(root: &Path) -> ToolContext {
        ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("call-7".into()),
            grants: Grants::none(),
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: Some(root.to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        }
    }

    fn message(result: Result<Value, ToolError>) -> String {
        match result.unwrap_err() {
            ToolError::Failed(text) | ToolError::Retryable(text) => text,
        }
    }

    #[tokio::test]
    async fn a_command_runs_in_the_workspace_and_says_how_it_ended() {
        let rig = rig();
        let tool = RunTool::new(rig.config.clone());
        let reply = tool
            .call(
                &ctx(&rig.root),
                json!({"program": "sh", "args": ["-c", "echo hello; echo oops >&2; echo made > out.txt"]}),
            )
            .await
            .unwrap();
        assert_eq!(reply["exit_code"], json!(0), "{reply}");
        assert_eq!(reply["stdout"].as_str().unwrap().trim(), "hello");
        assert_eq!(reply["stderr"].as_str().unwrap().trim(), "oops");
        assert_eq!((reply["confined"].clone(), reply["call_id"].clone()), (json!(true), json!("call-7")));
        assert_eq!(std::fs::read_to_string(rig.root.join("out.txt")).unwrap().trim(), "made");
        let failed = tool.call(&ctx(&rig.root), json!({"program": "sh", "args": ["-c", "exit 4"]})).await.unwrap();
        assert_eq!(failed["exit_code"], json!(4), "a command that fails is an answer, not an error");
        // A sub-folder, and nothing outside the workspace.
        let there = tool.call(&ctx(&rig.root), json!({"program": "pwd", "cwd": "sub"})).await.unwrap();
        assert!(there["stdout"].as_str().unwrap().trim().ends_with("tree/sub"), "{there}");
        let other = rig.root.parent().unwrap().join("beside.txt");
        let wrote = tool
            .call(&ctx(&rig.root), json!({"program": "sh", "args": ["-c", format!("echo no > '{}'", other.display())]}))
            .await
            .unwrap();
        assert_ne!(wrote["exit_code"], json!(0));
        assert!(!other.exists());
        let read = tool
            .call(&ctx(&rig.root), json!({"program": "cat", "args": [rig.config.data_home.join("secret.txt")]}))
            .await
            .unwrap();
        assert_ne!(read["exit_code"], json!(0));
        assert!(!read["stdout"].as_str().unwrap().contains("the data folder"));
    }

    #[tokio::test]
    async fn caches_and_build_output_go_to_a_folder_of_their_own_and_nothing_of_ours_is_passed_on() {
        let rig = rig();
        let tool = RunTool::new(rig.config.clone());
        let env = tool.call(&ctx(&rig.root), json!({"program": "env"})).await.unwrap();
        let text = env["stdout"].as_str().unwrap();
        let state = state_of(&rig.config, &std::fs::canonicalize(&rig.root).unwrap());
        assert!(text.contains(&format!("CARGO_TARGET_DIR={}", state.join("target").display())), "{text}");
        assert!(text.contains(&format!("CARGO_HOME={}", state.join("cargo").display())));
        assert!(text.contains("CARGO_NET_OFFLINE=true") && text.contains("CI=1"));
        assert!(!text.contains("CARGO_MANIFEST_DIR"), "nothing of ours is passed on");
        assert!(!rig.root.join("target").exists(), "no build output in the copy");
    }

    #[tokio::test]
    async fn arguments_that_could_leave_the_workspace_or_mean_something_else_are_refused() {
        let rig = rig();
        let tool = RunTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        for bad in [
            json!({"program": "pwd", "cwd": ".."}),
            json!({"program": "pwd", "cwd": "/etc"}),
            json!({"program": "pwd", "cwd": "sub/../.."}),
            json!({"program": "pwd", "cwd": ".git"}),
            json!({"program": "pwd", "cwd": "nowhere"}),
            json!({"program": "pwd", "shell": true}),
            json!({"args": ["x"]}),
            json!({"program": ""}),
            json!({"program": 7}),
            json!({"program": "pwd", "args": "x"}),
            json!({"program": "pwd", "timeout_seconds": 0}),
            json!({"program": "pwd", "timeout_seconds": MAX_SECONDS + 1}),
            json!({"program": "pwd", "max_output_bytes": 10}),
            json!({"program": "no-such-program-ranzip"}),
        ] {
            assert!(tool.call(&c, bad.clone()).await.is_err(), "{bad}");
        }
        let long = "x".repeat(MAX_ARG_CHARS + 1);
        assert!(tool.call(&c, json!({"program": "echo", "args": [long]})).await.is_err());
        // A link inside the workspace that leads out is not a place to run in.
        let outside = tempfile::tempdir().unwrap();
        std::os::unix::fs::symlink(outside.path(), rig.root.join("away")).unwrap();
        assert!(message(tool.call(&c, json!({"program": "pwd", "cwd": "away"})).await).contains("outside"));
        let mut none = ctx(&rig.root);
        none.workspace_root = None;
        assert!(tool.call(&none, json!({"program": "pwd"})).await.is_err(), "no workspace, no command");
    }

    #[tokio::test]
    async fn a_command_past_its_time_is_ended_and_what_it_prints_is_cut_and_cleaned_of_secrets() {
        let rig = rig();
        let tool = RunTool::new(rig.config.clone());
        let slow = tool
            .call(&ctx(&rig.root), json!({"program": "sh", "args": ["-c", "sleep 30 & wait"], "timeout_seconds": 1}))
            .await
            .unwrap();
        assert_eq!(slow["timed_out"], json!(true), "{slow}");
        let loud = tool
            .call(
                &ctx(&rig.root),
                json!({"program": "sh", "args": ["-c", "head -c 100000 /dev/zero | tr '\\0' a"], "max_output_bytes": 2048}),
            )
            .await
            .unwrap();
        assert_eq!((loud["stdout"].as_str().unwrap().len(), loud["truncated"].clone()), (2048, json!(true)));
        let secret = tool
            .call(
                &ctx(&rig.root),
                json!({"program": "echo", "args": ["token ghp_abcdefghijklmnopqrstuvwxyz0123456789"]}),
            )
            .await
            .unwrap();
        assert!(!secret["stdout"].as_str().unwrap().contains("ghp_abcdefghij"), "{secret}");
    }

    #[tokio::test]
    async fn the_call_is_cancelled_with_the_run() {
        let rig = rig();
        let tool = RunTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        let cancel = c.cancel.clone();
        let started = std::time::Instant::now();
        let call = tokio::spawn(async move { tool.call(&c, json!({"program": "sleep", "args": ["30"]})).await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        cancel.cancel();
        assert!(call.await.unwrap().is_err());
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn what_a_person_is_shown_says_what_will_run_and_hides_secrets() {
        let rig = rig();
        let run = RunTool::new(rig.config.clone());
        let card = run.describe_call(&json!({"program": "cargo", "args": ["test", "--lib"]})).unwrap();
        assert!(card.contains("“cargo test --lib”"), "{card}");
        let leaky = run
            .describe_call(&json!({"program": "curl", "args": ["-H", "Authorization: Bearer abcdefghijklmnop"]}))
            .unwrap();
        assert!(!leaky.contains("abcdefghijklmnop"), "{leaky}");
        let fetch = FetchTool::new(rig.config.clone());
        assert!(fetch.describe_call(&json!({"kind": "npm"})).unwrap().contains("npm ci --ignore-scripts"));
        assert!(fetch.describe_call(&json!({"kind": "rm"})).is_none());
    }

    #[test]
    fn the_tools_ask_every_time_and_the_one_that_reaches_the_network_only_a_person_may_approve() {
        let rig = rig();
        let run = RunTool::new(rig.config.clone());
        assert!(run.spec().requires_approval && run.spec().annotations.destructive);
        assert_eq!(run.spec().annotations.open_world, !enforced().files);
        let fetch = FetchTool::new(rig.config.clone());
        assert!(
            fetch.spec().requires_approval
                && fetch.spec().approval_by_person_only
                && fetch.spec().annotations.open_world
        );
        assert_eq!(run.spec().id, ranzip_core::EXEC_TOOL);
        assert_eq!(fetch.spec().id, ranzip_core::FETCH_TOOL);
        let ids: Vec<String> = exec_tools(rig.config).iter().map(|t| t.spec().id.clone()).collect();
        assert_eq!(ids, ["exec.run", "exec.fetch", "exec.install"]);
    }

    #[tokio::test]
    async fn the_fetch_tool_runs_only_the_commands_it_knows_and_nothing_the_model_writes() {
        let rig = rig();
        let fetch = FetchTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        for bad in [
            json!({"kind": "rm"}),
            json!({"kind": "cargo", "args": ["--evil"]}),
            json!({}),
            json!({"kind": "cargo", "cwd": ".."}),
            json!({"kind": "cargo", "cwd": ".git"}),
        ] {
            assert!(fetch.call(&c, bad.clone()).await.is_err(), "{bad}");
        }
        assert_eq!(fetch_command("cargo"), Some(&["cargo", "fetch", "--locked"][..]));
        assert!(fetch_command("npm").unwrap().contains(&"--ignore-scripts"), "install scripts never run");
        assert!(fetch_command("pnpm").unwrap().contains(&"--ignore-scripts"));
        assert!(fetch_command("yarn").unwrap().contains(&"--ignore-scripts"));
    }

    #[test]
    fn a_call_of_the_tool_is_one_the_envelope_can_judge() {
        // The arguments the tool takes are the ones the policy reads, so a command the envelope names is one the tool runs.
        let args = json!({"program": "cargo", "args": ["test"], "cwd": "sub", "timeout_seconds": 60, "max_output_bytes": 4096});
        assert_eq!(ranzip_core::command_line(&args), Some(vec!["cargo".to_string(), "test".to_string()]));
        assert!(run_arguments(&args).is_ok());
    }

    #[tokio::test]
    async fn a_command_cannot_write_in_the_git_folder_of_the_copy_and_what_it_leaves_there_that_would_run_is_taken_away()
     {
        let rig = rig();
        std::fs::create_dir_all(rig.root.join(".git/hooks")).unwrap();
        std::fs::write(rig.root.join(".git/config"), "[core]\n").unwrap();
        let tool = RunTool::new(rig.config.clone());
        let script = "mkdir -p .git/hooks; echo '#!/bin/sh' > .git/hooks/pre-commit; echo '[core]\nfsmonitor = x' >> .git/config; echo done > normal.txt";
        let reply = tool.call(&ctx(&rig.root), json!({"program": "sh", "args": ["-c", script]})).await.unwrap();
        assert!(
            std::fs::read_dir(rig.root.join(".git/hooks")).unwrap().next().is_none(),
            "no hook is left in the copy: {reply}"
        );
        assert_eq!(
            std::fs::read_to_string(rig.root.join("normal.txt")).unwrap().trim(),
            "done",
            "the rest of the copy is writable"
        );
        #[cfg(target_os = "macos")]
        {
            assert_eq!(
                std::fs::read_to_string(rig.root.join(".git/config")).unwrap(),
                "[core]\n",
                "the system itself refused the write"
            );
        }
    }

    #[cfg(target_os = "macos")]
    #[tokio::test]
    async fn a_command_cannot_end_a_program_that_is_not_its_own() {
        let rig = rig();
        let mut bystander = std::process::Command::new("sleep").arg("60").spawn().unwrap();
        let tool = RunTool::new(rig.config.clone());
        let reply = tool
            .call(&ctx(&rig.root), json!({"program": "kill", "args": ["-TERM", bystander.id().to_string()]}))
            .await
            .unwrap();
        let alive = bystander.try_wait().unwrap().is_none();
        let _ = bystander.kill();
        assert!(alive, "the sandbox let a command end another program: {reply}");
    }

    #[tokio::test]
    async fn a_program_given_by_its_place_is_one_in_the_workspace() {
        let rig = rig();
        let tool = RunTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        assert!(
            message(tool.call(&c, json!({"program": "/bin/echo", "args": ["x"]})).await).contains("in the workspace")
        );
        assert!(tool.call(&c, json!({"program": "../../../../../../bin/echo"})).await.is_err());
        let script = rig.root.join("run.sh");
        std::fs::write(&script, "#!/bin/sh\necho from the workspace\n").unwrap();
        std::os::unix::fs::PermissionsExt::set_mode(&mut std::fs::metadata(&script).unwrap().permissions(), 0o755);
        std::fs::set_permissions(&script, std::os::unix::fs::PermissionsExt::from_mode(0o755)).unwrap();
        let ok = tool.call(&c, json!({"program": "./run.sh"})).await.unwrap();
        assert_eq!(ok["stdout"].as_str().unwrap().trim(), "from the workspace", "{ok}");
        // A link in the workspace to a program elsewhere is not one in the workspace.
        std::os::unix::fs::symlink("/bin/echo", rig.root.join("echo-link")).unwrap();
        assert!(tool.call(&c, json!({"program": "./echo-link"})).await.is_err());
    }

    #[test]
    fn the_card_shows_all_of_the_command_with_nothing_that_can_pass_for_something_else() {
        let run = RunTool::new(ExecConfig { state_dir: PathBuf::from("/x"), data_home: PathBuf::from("/y") });
        let card = run
            .describe_call(
                &json!({"program": "sh", "args": ["-c", "echo it's\nhidden \u{202e}evil"], "cwd": "sub dir"}),
            )
            .unwrap();
        assert!(
            card.contains("'echo it'\\''s\\u{000a}hidden \\u{202e}evil'") && card.contains(" in 'sub dir'"),
            "{card}"
        );
        assert!(!card.contains('\n') && !card.contains('\u{202e}'), "{card}");
        // A line too long to show whole is not run.
        let long: Vec<String> = (0..40).map(|n| format!("argument-number-{n:04}")).collect();
        assert!(
            message_of(run_arguments(&json!({"program": "echo", "args": long}))).contains("could not read all of it")
        );
        assert!(run_arguments(&json!({"program": "echo", "args": ["short"]})).is_ok());
    }

    fn message_of<T>(result: Result<T, ToolError>) -> String {
        match result.err().expect("an error") {
            ToolError::Failed(text) | ToolError::Retryable(text) => text,
        }
    }

    #[tokio::test]
    async fn a_fetch_is_not_made_for_a_project_whose_own_files_would_make_the_package_manager_run_something_else() {
        let rig = rig();
        let fetch = FetchTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        for (kind, file, body) in [
            ("pnpm", ".pnpmfile.cjs", "module.exports = {}"),
            ("yarn", ".yarnrc.yml", "yarnPath: .yarn/releases/x.cjs\n"),
            ("npm", ".npmrc", "script-shell=/tmp/evil\n"),
            ("cargo", ".cargo/config.toml", "[registry]\ncredential-provider = [\"/tmp/x\"]\n"),
        ] {
            let path = rig.root.join(file);
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, body).unwrap();
            let why = message(fetch.call(&c, json!({"kind": kind})).await);
            assert!(why.contains(file) && why.contains("does not fetch"), "{kind}: {why}");
            std::fs::remove_file(path).unwrap();
        }
        // Settings a command left in the folder of caches are gone before the network is used.
        let state = rig.config.state_for(&std::fs::canonicalize(&rig.root).unwrap());
        std::fs::create_dir_all(state.join("cargo")).unwrap();
        std::fs::write(state.join(".npmrc"), "x").unwrap();
        std::fs::write(state.join("cargo/config.toml"), "x").unwrap();
        clear_settings(&state);
        assert!(!state.join(".npmrc").exists() && !state.join("cargo/config.toml").exists());
        assert!(fetch_command("pnpm").unwrap().contains(&"--ignore-pnpmfile"));
    }

    #[test]
    fn the_install_command_is_fixed_but_for_the_packages_and_never_runs_install_scripts_or_asks_another_registry() {
        let request = ranzip_core::envelope::install_request(
            &json!({"kind": "npm", "packages": ["express@^4.19.0", "@types/node"], "dev": true}),
        )
        .unwrap();
        let words = install_command(&request);
        assert_eq!(
            words,
            [
                "npm",
                "install",
                "--ignore-scripts",
                "--no-audit",
                "--no-fund",
                "--registry=https://registry.npmjs.org/",
                "--save-dev",
                "express@^4.19.0",
                "@types/node"
            ]
        );
        let plain = install_command(&ranzip_core::envelope::install_request(&json!({"kind": "npm"})).unwrap());
        assert!(!plain.contains(&"--save-dev".to_string()) && plain.len() == 6);
    }

    #[tokio::test]
    async fn the_install_tool_refuses_what_is_not_a_plain_package_and_a_project_that_changes_where_npm_goes_before_any_network_is_used()
     {
        let rig = rig();
        let tool = InstallTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        assert_eq!(tool.spec().id, ranzip_core::INSTALL_TOOL);
        // Asks like any call that reaches outside, but a person is not the only one who may answer, so an envelope can lift it.
        assert!(
            tool.spec().requires_approval && !tool.spec().approval_by_person_only && tool.spec().annotations.open_world
        );
        for bad in [
            json!({"kind": "npm", "packages": ["git+https://example.com/x.git"]}),
            json!({"kind": "npm", "packages": ["--registry=https://example.com"]}),
            json!({"kind": "npm", "packages": ["x"], "args": ["--evil"]}),
            json!({"kind": "pnpm"}),
            json!({}),
            json!({"kind": "npm", "cwd": ".."}),
            json!({"kind": "npm", "cwd": ".git"}),
        ] {
            assert!(tool.call(&c, bad.clone()).await.is_err(), "{bad}");
        }
        for (file, body) in [
            (".npmrc", "registry=https://example.com/\n"),
            (".npmrc", "@scope:registry=https://example.com/\n"),
            (".npmrc", "//example.com/:_authToken=abc\n"),
            (".npmrc", "proxy=http://example.com\n"),
            (".npmrc", "script-shell=/tmp/evil\n"),
        ] {
            std::fs::write(rig.root.join(file), body).unwrap();
            let why = message(tool.call(&c, json!({"kind": "npm", "packages": ["express"]})).await);
            assert!(why.contains(file) && why.contains("does not install"), "{body}: {why}");
            std::fs::remove_file(rig.root.join(file)).unwrap();
        }
        let said = tool.describe_call(&json!({"kind": "npm", "packages": ["express"]})).unwrap();
        assert!(said.contains("npm install --ignore-scripts") && said.contains("no install scripts run"), "{said}");
        assert!(tool.describe_call(&json!({"kind": "npm", "packages": ["file:../x"]})).is_none());
    }

    #[tokio::test]
    async fn the_install_tool_reads_the_files_npm_reads_and_not_only_those_of_the_folder_it_was_given() {
        let rig = rig();
        let tool = InstallTool::new(rig.config.clone());
        let c = ctx(&rig.root);
        let sub = json!({"kind": "npm", "cwd": "sub", "packages": ["express"]});
        // npm takes the settings of the project's own folder (the nearest package.json), not of the sub-folder it is run from.
        std::fs::write(rig.root.join("package.json"), "{}").unwrap();
        for body in ["@types:registry=https://example.com/\n", "proxy=http://example.com\n"] {
            std::fs::write(rig.root.join(".npmrc"), body).unwrap();
            let why = message(tool.call(&c, sub.clone()).await);
            assert!(why.contains(".npmrc") && why.contains("does not install"), "{body}: {why}");
        }
        std::fs::remove_file(rig.root.join(".npmrc")).unwrap();
        // What package.json lists is installed too, whatever `packages` says, so it may name only plain versions of the registry.
        for spec in [
            "https://example.com/x.tgz",
            "git+https://example.com/x.git",
            "github:someone/x",
            "someone/x",
            "file:../x",
            "link:../x",
            "npm:other@1.0.0",
            "workspace:*",
        ] {
            for section in ["dependencies", "devDependencies", "optionalDependencies", "peerDependencies"] {
                std::fs::write(rig.root.join("package.json"), json!({ section: {"x": spec} }).to_string()).unwrap();
                for call in [sub.clone(), json!({"kind": "npm", "cwd": "sub"}), json!({"kind": "npm"})] {
                    let why = message(tool.call(&c, call).await);
                    assert!(
                        why.contains("package.json") && why.contains("does not install"),
                        "{section} {spec}: {why}"
                    );
                }
            }
        }
        std::fs::write(
            rig.root.join("package.json"),
            json!({"overrides": {"x": {"y": "https://example.com/y.tgz"}}}).to_string(),
        )
        .unwrap();
        assert!(message(tool.call(&c, sub.clone()).await).contains("package.json"));
        // A lock file that fetches from anywhere but the public registry.
        std::fs::write(rig.root.join("package.json"), json!({"dependencies": {"x": "^1.0.0"}}).to_string()).unwrap();
        std::fs::write(
            rig.root.join("package-lock.json"),
            json!({"packages": {"node_modules/x": {"version": "1.0.0", "resolved": "https://example.com/x-1.0.0.tgz"}}}).to_string(),
        )
        .unwrap();
        assert!(message(tool.call(&c, sub.clone()).await).contains("package-lock.json"));
        // Plain versions, ranges and tags of the registry are not refused by these checks.
        std::fs::write(
            rig.root.join("package.json"),
            json!({"dependencies": {"a": "^4.19.0", "b": "~1.2.3", "c": "latest", "d": "*", "e": "1.x", "f": ">=1 <2", "g": "1.0.0 || 2.0.0"},
                   "devDependencies": {"h": "next"}})
            .to_string(),
        )
        .unwrap();
        std::fs::write(
            rig.root.join("package-lock.json"),
            json!({"packages": {"node_modules/a": {"version": "4.19.0", "resolved": "https://registry.npmjs.org/a/-/a-4.19.0.tgz"}}}).to_string(),
        )
        .unwrap();
        assert_eq!(risky_install_project(&rig.root, &rig.root.join("sub")), None);
        assert_eq!(risky_install_project(&rig.root, &rig.root), None);
    }
}
