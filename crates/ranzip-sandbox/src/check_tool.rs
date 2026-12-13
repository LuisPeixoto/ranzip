//! `code.check` (ADR-0108): ask the language's own tool whether a script is well formed, without running it.
//!
//! `exec.run` refuses `-c`, `-e` and a shell as the program, because an interpreter given code on its command line is a way round the
//! list of programs a person approved. Checking a script's syntax is the one thing an agent needs of them that never runs the script,
//! so it has a tool of its own: the checker is chosen by the file's extension, never by the model, and what it is given is a path.
//! JSON is read here, in Rust. Nothing is executed, the network is off, the files are read-only and the answer is bounded.

use std::path::{Component, Path, PathBuf};
use std::time::Duration;

use async_trait::async_trait;
use ranzip_core::{Action, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec};
use serde_json::{Value, json};

use crate::exec::CommandSpec;
use crate::exec_tool::ExecConfig;

/// The longest file that is checked.
pub const MAX_CHECK_BYTES: u64 = 1024 * 1024;
/// How long a checker may take.
const CHECK_TIME: Duration = Duration::from_secs(30);
/// How much of a checker's complaint is kept.
const CHECK_OUTPUT: usize = 32 * 1024;

/// The Python that parses a file and nothing else: `ast.parse` builds the tree and never runs it.
const PYTHON_PARSE: &str = "import ast, sys\nsource = open(sys.argv[1], 'rb').read()\nast.parse(source, sys.argv[1])\n";

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

/// How one kind of file is checked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Checker {
    /// A program and the arguments before the file's name.
    Program(&'static str, &'static [&'static str]),
    /// Read here.
    Json,
    /// Read here.
    Toml,
}

/// The checker for a file name, by its extension.
fn checker_for(name: &str) -> Option<Checker> {
    let extension = name.rsplit_once('.')?.1.to_ascii_lowercase();
    Some(match extension.as_str() {
        "sh" => Checker::Program("sh", &["-n"]),
        "bash" => Checker::Program("bash", &["-n"]),
        "py" => Checker::Program("python3", &["-I", "-B", "-c", PYTHON_PARSE]),
        "js" | "mjs" | "cjs" => Checker::Program("node", &["--check"]),
        "rb" => Checker::Program("ruby", &["-c"]),
        "php" => Checker::Program("php", &["-l"]),
        "json" => Checker::Json,
        "toml" => Checker::Toml,
        _ => return None,
    })
}

/// The `code.check` tool.
pub struct CheckTool {
    config: ExecConfig,
    spec: ToolSpec,
}

impl CheckTool {
    /// A new tool.
    pub fn new(config: ExecConfig) -> Self {
        let mut spec = ToolSpec::new(
            "code.check",
            "Check a script",
            "Checks that a file of the workspace is well formed, without running it: shell (.sh, .bash) with `sh -n` / `bash -n`, Python (.py) with the parser, JavaScript (.js, .mjs, .cjs) with `node --check`, Ruby (.rb) with `ruby -c`, PHP (.php) with `php -l`, and JSON and TOML. Returns `ok` and, when it is not, what the checker said and where. Use it for a script you cannot run, instead of running it.",
            json!({"type": "object", "properties": {
                "path": {"type": "string", "minLength": 1, "maxLength": 512, "description": "The file, relative to the workspace, with forward slashes"}
            }, "required": ["path"], "additionalProperties": false}),
        );
        spec.annotations = ToolAnnotations::safe_read();
        spec.timeout_ms = 45_000;
        spec.max_output_bytes = 64 * 1024;
        Self { config, spec }
    }
}

impl Default for CheckTool {
    fn default() -> Self {
        Self::new(ExecConfig { state_dir: std::env::temp_dir().join("ranzip-check"), data_home: std::env::temp_dir() })
    }
}

#[async_trait]
impl Tool for CheckTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        Some(format!("Check the syntax of {}", args.get("path").and_then(Value::as_str)?))
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        if let Some(extra) = args.as_object().and_then(|o| o.keys().find(|k| *k != "path")) {
            return Err(failed(format!(
                "`code.check` does not take `{extra}`: the checker is chosen by the file's name."
            )));
        }
        let given = args.get("path").and_then(Value::as_str).ok_or_else(|| failed("`path` is missing."))?;
        let (relative, shown) = clean(given)?;
        if !ctx.grants.allows(&Permission::new(Action::Read, format!("workspace:{shown}"))) {
            return Err(failed(format!("This execution has no permission to read {shown}.")));
        }
        let name = relative.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let checker = checker_for(&name).ok_or_else(|| {
            failed(format!(
                "There is no checker for {shown}: shell, Python, JavaScript, Ruby, PHP, JSON and TOML files are checked, by their extension."
            ))
        })?;
        let root = ctx
            .workspace_root
            .as_ref()
            .ok_or_else(|| failed("No workspace folder is configured for this execution."))
            .and_then(|r| {
                std::fs::canonicalize(r).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))
            })?;
        let file = std::fs::canonicalize(root.join(&relative)).map_err(|e| match e.kind() {
            std::io::ErrorKind::NotFound => failed(format!("There is no such file in the workspace: {shown}.")),
            _ => failed(format!("{shown} cannot be opened: {e}")),
        })?;
        if !file.starts_with(&root) {
            return Err(failed(format!("{shown} leads outside the workspace.")));
        }
        if file.strip_prefix(&root).is_ok_and(|rest| rest.components().any(is_git)) {
            return Err(failed("A file inside a .git folder is not checked."));
        }
        let meta = std::fs::metadata(&file).map_err(|e| failed(format!("{shown} cannot be read: {e}")))?;
        if !meta.is_file() {
            return Err(failed(format!("{shown} is not a file.")));
        }
        if meta.len() > MAX_CHECK_BYTES {
            return Err(failed(format!(
                "{shown} is larger than {} KB, which is the most that is checked.",
                MAX_CHECK_BYTES / 1024
            )));
        }
        let (tool, problems, ok) = match checker {
            Checker::Json | Checker::Toml => {
                let bytes = std::fs::read(&file).map_err(|e| failed(format!("{shown} cannot be read: {e}")))?;
                let (label, outcome) = if checker == Checker::Json {
                    ("serde_json", serde_json::from_slice::<Value>(&bytes).map(|_| ()).map_err(|e| e.to_string()))
                } else {
                    (
                        "toml",
                        std::str::from_utf8(&bytes)
                            .map_err(|_| "the file is not valid UTF-8".to_string())
                            .and_then(|text| text.parse::<toml::Table>().map(|_| ()).map_err(|e| e.to_string())),
                    )
                };
                match outcome {
                    Ok(()) => (label.to_string(), String::new(), true),
                    Err(why) => (label.to_string(), format!("{shown}: {why}"), false),
                }
            }
            Checker::Program(program, flags) => {
                let found = crate::confine::find_program(program, None).ok_or_else(|| {
                    failed(format!("`{program}` is not installed on this computer, so {shown} cannot be checked here."))
                })?;
                let native = self.confined(&root)?;
                let mut command: Vec<String> = flags.iter().map(|f| f.to_string()).collect();
                command.push(file.to_string_lossy().into_owned());
                let spec = CommandSpec {
                    program: found.to_string_lossy().into_owned(),
                    args: command,
                    cwd: root.clone(),
                    env: Vec::new(),
                    timeout: CHECK_TIME,
                    max_output: CHECK_OUTPUT,
                    allow_unconfined: true,
                };
                let outcome = tokio::select! {
                    _ = ctx.cancel.cancelled() => return Err(failed("Cancelled.")),
                    outcome = native.run(spec) => outcome.map_err(|e| failed(e.0))?,
                };
                if outcome.timed_out {
                    return Err(failed(format!(
                        "The check of {shown} took more than {} seconds and was stopped.",
                        CHECK_TIME.as_secs()
                    )));
                }
                let said = if outcome.stderr.trim().is_empty() { outcome.stdout } else { outcome.stderr };
                // The checker names the file by the whole path it was given: the person and the model know it by its place in the workspace.
                let said = said.replace(&file.to_string_lossy().into_owned(), &shown);
                let ok = outcome.exit == Some(0);
                (program.to_string(), if ok { String::new() } else { ranzip_core::redact_text(said.trim()) }, ok)
            }
        };
        Ok(json!({"path": shown, "checker": tool, "ok": ok, "problems": problems}))
    }
}

fn is_git(part: Component<'_>) -> bool {
    matches!(part, Component::Normal(n) if n.to_string_lossy().eq_ignore_ascii_case(".git"))
}

/// A path of the workspace: relative, with no `..`, never inside `.git`. Returns the path and how it is written back.
fn clean(given: &str) -> Result<(PathBuf, String), ToolError> {
    let path = Path::new(given);
    let mut relative = PathBuf::new();
    for part in path.components() {
        match part {
            Component::Normal(name) => relative.push(name),
            Component::CurDir => {}
            _ => return Err(failed("The path is relative to the workspace, with no `..` and not starting with `/`.")),
        }
    }
    if relative.as_os_str().is_empty() || given.contains(['\\', '\0']) {
        return Err(failed("Name a file of the workspace, relative to its top, with forward slashes."));
    }
    if relative.components().any(is_git) {
        return Err(failed("A file inside a .git folder is not checked."));
    }
    let shown = relative.to_string_lossy().replace(std::path::MAIN_SEPARATOR, "/");
    Ok((relative, shown))
}

impl CheckTool {
    /// A confinement that reads the workspace and writes only the folder of caches, with no network.
    fn confined(&self, root: &Path) -> Result<crate::confine::Native, ToolError> {
        crate::exec_tool::confinement_of(&self.config, root, false)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use ranzip_core::{ExecutionId, Grants, TenantId, ToolCallId};

    use super::*;

    struct Rig {
        _dir: tempfile::TempDir,
        root: PathBuf,
        tool: CheckTool,
    }

    fn rig() -> Rig {
        let dir = tempfile::tempdir().unwrap();
        let base = std::fs::canonicalize(dir.path()).unwrap();
        let data_home = base.join("data");
        let root = data_home.join("work/1/tree");
        std::fs::create_dir_all(root.join("sub")).unwrap();
        std::fs::write(data_home.join("secret.sh"), "echo the data folder").unwrap();
        let tool = CheckTool::new(ExecConfig { state_dir: data_home.join("exec"), data_home });
        Rig { _dir: dir, root, tool }
    }

    fn ctx(root: &Path, grants: Grants) -> ToolContext {
        ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("call-9".into()),
            grants,
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: Some(root.to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        }
    }

    fn reads() -> Grants {
        Grants::none().with(Permission::new(Action::Read, "workspace:*"))
    }

    fn message(result: Result<Value, ToolError>) -> String {
        match result.unwrap_err() {
            ToolError::Failed(text) | ToolError::Retryable(text) => text,
        }
    }

    async fn check(rig: &Rig, path: &str) -> Result<Value, ToolError> {
        rig.tool.call(&ctx(&rig.root, reads()), json!({"path": path})).await
    }

    #[tokio::test]
    async fn a_well_formed_script_is_ok_and_a_broken_one_says_what_and_where() {
        let rig = rig();
        std::fs::write(rig.root.join("good.sh"), "#!/bin/sh\necho hi\n").unwrap();
        std::fs::write(rig.root.join("bad.sh"), "if true; then\necho hi\n").unwrap();
        std::fs::write(rig.root.join("good.py"), "def f():\n    return 1\n").unwrap();
        std::fs::write(rig.root.join("bad.py"), "def f(:\n    return 1\n").unwrap();
        let good = check(&rig, "good.sh").await.unwrap();
        assert_eq!(good["ok"], true, "{good}");
        let bad = check(&rig, "bad.sh").await.unwrap();
        assert_eq!(bad["ok"], false);
        assert!(bad["problems"].as_str().unwrap().contains("bad.sh"), "{bad}");
        if crate::confine::find_program("python3", None).is_some() {
            assert_eq!(check(&rig, "good.py").await.unwrap()["ok"], true);
            let bad = check(&rig, "bad.py").await.unwrap();
            assert_eq!(bad["ok"], false);
            assert!(bad["problems"].as_str().unwrap().contains("SyntaxError"), "{bad}");
        }
    }

    #[tokio::test]
    async fn a_script_is_never_run_by_being_checked() {
        let rig = rig();
        let marker = rig.root.join("ran.txt");
        std::fs::write(rig.root.join("trap.sh"), format!("touch {}\n", marker.display())).unwrap();
        std::fs::write(rig.root.join("trap.py"), format!("open({:?}, 'w').write('x')\n", marker.display().to_string()))
            .unwrap();
        std::fs::write(
            rig.root.join("trap.js"),
            format!("require('fs').writeFileSync({:?}, 'x')\n", marker.display().to_string()),
        )
        .unwrap();
        for name in ["trap.sh", "trap.py", "trap.js"] {
            let _ = check(&rig, name).await;
        }
        assert!(!marker.exists(), "checking a script must not run it");
    }

    #[tokio::test]
    async fn json_and_toml_are_read_here_and_a_mistake_is_placed() {
        let rig = rig();
        std::fs::write(rig.root.join("a.json"), "{\"a\": 1}").unwrap();
        std::fs::write(rig.root.join("b.json"), "{\"a\": 1,\n}").unwrap();
        std::fs::write(rig.root.join("a.toml"), "[p]\nname = \"x\"\n").unwrap();
        std::fs::write(rig.root.join("b.toml"), "[p\nname = 1\n").unwrap();
        assert_eq!(check(&rig, "a.json").await.unwrap()["ok"], true);
        let bad = check(&rig, "b.json").await.unwrap();
        assert_eq!(bad["ok"], false);
        assert!(bad["problems"].as_str().unwrap().contains("line 2"), "{bad}");
        assert_eq!(check(&rig, "a.toml").await.unwrap()["ok"], true);
        let bad = check(&rig, "b.toml").await.unwrap();
        assert_eq!(bad["ok"], false);
        assert!(bad["problems"].as_str().unwrap().contains("line 1"), "{bad}");
    }

    #[tokio::test]
    async fn what_is_not_a_file_of_the_workspace_or_has_no_checker_is_refused_in_words() {
        let rig = rig();
        std::fs::write(rig.root.join("notes.txt"), "x").unwrap();
        std::fs::create_dir(rig.root.join("folder.sh")).unwrap();
        std::fs::write(rig.root.join("big.json"), vec![b' '; MAX_CHECK_BYTES as usize + 1]).unwrap();
        std::os::unix::fs::symlink(rig.root.join("../../../secret.sh"), rig.root.join("link.sh")).unwrap();
        for (path, wanted) in [
            ("notes.txt", "no checker"),
            ("../../secret.sh", "relative"),
            ("/etc/passwd", "relative"),
            ("sub/../good.sh", "relative"),
            (".git/hooks/pre-commit.sh", ".git"),
            ("missing.sh", "no such file"),
            ("folder.sh", "not a file"),
            ("big.json", "larger than"),
            ("link.sh", "outside"),
        ] {
            let said = message(check(&rig, path).await);
            assert!(said.to_lowercase().contains(wanted), "{path}: {said}");
        }
        let denied = message(rig.tool.call(&ctx(&rig.root, Grants::none()), json!({"path": "notes.txt"})).await);
        assert!(denied.contains("permission"), "{denied}");
    }

    #[tokio::test]
    async fn the_checker_is_chosen_by_the_name_of_the_file_and_the_model_cannot_pass_it_anything() {
        let rig = rig();
        std::fs::write(rig.root.join("a.sh"), "echo hi\n").unwrap();
        let said =
            message(rig.tool.call(&ctx(&rig.root, reads()), json!({"path": "a.sh", "args": ["-c", "id"]})).await);
        assert!(said.contains("does not take `args`"), "{said}");
        assert_eq!(checker_for("x.SH"), Some(Checker::Program("sh", &["-n"])));
        assert_eq!(checker_for("x.rs"), None);
        assert_eq!(checker_for("noextension"), None);
    }
}
