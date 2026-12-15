//! `workspace.search`: find files by name and text inside them, in the folder the file tools are confined to.
//!
//! It looks only at what the execution may read, one file at a time, and never follows a link. It leaves out what git ignores and the
//! folders no one searches (`.git`, `.ranzip`), reads no more than a megabyte of a file, skips what is not text, and stops at a number
//! of files, a number of answers and a time, saying so.

use std::fs;
use std::io::{BufRead, BufReader, Read};
use std::path::Path;
use std::time::{Duration, Instant};

use async_trait::async_trait;
use globset::{GlobBuilder, GlobMatcher};
use ignore::WalkBuilder;
use ranzip_core::{Action, Grants, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec};
use regex::{Regex, RegexBuilder};
use serde_json::{Value, json};

use crate::workspace::{MAX_READ_BYTES, RelativePath};

/// Most matches (or files) one search returns.
pub const MAX_RESULTS: usize = 200;
/// How many it returns when `max_results` is left out.
pub const DEFAULT_RESULTS: usize = 50;
/// Most files one search looks at.
pub const MAX_FILES: usize = 20_000;
/// Largest file one search reads. A bigger one is skipped and counted.
pub const MAX_FILE_BYTES: u64 = 1024 * 1024;
/// Longest a search runs.
pub const MAX_SECONDS: u64 = 8;
/// Longest text of one match that is returned, in characters.
pub const MAX_LINE_CHARS: usize = 240;
/// Longest pattern or glob.
pub const MAX_PATTERN: usize = 512;
/// How much of a file is looked at to tell whether it is text.
const SNIFF_BYTES: usize = 8192;

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

/// What to look for.
#[derive(Clone, Debug)]
pub struct Query {
    /// The text (or regular expression) to find in files. Without it, the search lists files by name.
    pub pattern: Option<String>,
    /// `pattern` is a regular expression.
    pub regex: bool,
    /// Do not tell upper from lower case.
    pub ignore_case: bool,
    /// Only the files whose path matches, such as `**/*.rs` or `*.md` (without a `/`, any folder).
    pub glob: Option<String>,
    /// The folder to look in, relative to the workspace.
    pub path: String,
    /// The most results.
    pub max_results: usize,
}

impl Query {
    /// The query a call's arguments ask for.
    pub fn from_arguments(args: &Value) -> Result<Self, ToolError> {
        if let Some(object) = args.as_object()
            && let Some(unknown) = object
                .keys()
                .find(|k| !matches!(k.as_str(), "pattern" | "regex" | "ignore_case" | "glob" | "path" | "max_results"))
        {
            return Err(failed(format!("`{unknown}` is not something workspace.search takes.")));
        }
        let text = |key: &str| -> Result<Option<String>, ToolError> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(None),
                Some(Value::String(s)) if s.len() <= MAX_PATTERN && !s.contains('\0') => Ok(Some(s.clone())),
                Some(_) => Err(failed(format!("`{key}` must be text of at most {MAX_PATTERN} bytes."))),
            }
        };
        let flag = |key: &str| -> Result<bool, ToolError> {
            match args.get(key) {
                None | Some(Value::Null) => Ok(false),
                Some(Value::Bool(b)) => Ok(*b),
                Some(_) => Err(failed(format!("`{key}` must be true or false."))),
            }
        };
        let max_results = match args.get("max_results") {
            None | Some(Value::Null) => DEFAULT_RESULTS,
            Some(value) => match value.as_u64() {
                Some(n) if (1..=MAX_RESULTS as u64).contains(&n) => n as usize,
                _ => return Err(failed(format!("`max_results` must be a whole number from 1 to {MAX_RESULTS}."))),
            },
        };
        let query = Self {
            pattern: text("pattern")?.filter(|p| !p.is_empty()),
            regex: flag("regex")?,
            ignore_case: flag("ignore_case")?,
            glob: text("glob")?.filter(|g| !g.is_empty()),
            path: text("path")?.unwrap_or_else(|| ".".into()),
            max_results,
        };
        if query.pattern.is_none() && query.glob.is_none() {
            return Err(failed("Give a `pattern` to find in files, a `glob` to find files by name, or both."));
        }
        if query.pattern.is_none() && (query.regex || query.ignore_case) {
            return Err(failed("`regex` and `ignore_case` are about the `pattern`, which is missing."));
        }
        Ok(query)
    }
}

/// How a line is tested.
enum Finder {
    Literal { needle: String, ignore_case: bool },
    Pattern(Regex),
}

impl Finder {
    fn new(query: &Query, pattern: &str) -> Result<Self, ToolError> {
        if query.regex {
            let regex = RegexBuilder::new(pattern)
                .case_insensitive(query.ignore_case)
                // A pattern that would need a lot of memory is refused, never run.
                .size_limit(2 * 1024 * 1024)
                .dfa_size_limit(2 * 1024 * 1024)
                .build()
                .map_err(|e| failed(format!("`pattern` is not a valid regular expression: {e}")))?;
            Ok(Self::Pattern(regex))
        } else {
            let needle = if query.ignore_case { pattern.to_lowercase() } else { pattern.to_string() };
            Ok(Self::Literal { needle, ignore_case: query.ignore_case })
        }
    }

    fn matches(&self, line: &str) -> bool {
        match self {
            Self::Literal { needle, ignore_case: false } => line.contains(needle.as_str()),
            Self::Literal { needle, ignore_case: true } => line.to_lowercase().contains(needle.as_str()),
            Self::Pattern(regex) => regex.is_match(line),
        }
    }
}

fn glob_matcher(glob: &str) -> Result<GlobMatcher, ToolError> {
    // Without a folder in it, a glob means any folder, as people write `*.rs`.
    let text = if glob.contains('/') { glob.trim_start_matches("./").to_string() } else { format!("**/{glob}") };
    GlobBuilder::new(&text)
        .literal_separator(true)
        .build()
        .map(|g| g.compile_matcher())
        .map_err(|e| failed(format!("`glob` is not a valid pattern: {e}")))
}

/// A line cut to a length a reply can hold.
fn shown(line: &str) -> String {
    let line = line.trim_end_matches(['\n', '\r']);
    if line.chars().count() <= MAX_LINE_CHARS {
        return line.to_string();
    }
    let cut: String = line.chars().take(MAX_LINE_CHARS).collect();
    format!("{cut} […]")
}

/// Whether the start of a file looks like text: no NUL byte.
fn is_text(file: &mut fs::File) -> bool {
    let mut head = [0u8; SNIFF_BYTES];
    let n = file.read(&mut head).unwrap_or(0);
    !head[..n].contains(&0)
}

/// The folders of git and of Ranzip.
fn kept_out(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    name.eq_ignore_ascii_case(".git") || name.eq_ignore_ascii_case(".ranzip")
}

/// Search the workspace. `root` is its folder.
pub fn search(root: &Path, grants: &Grants, query: &Query) -> Result<Value, ToolError> {
    let root = fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))?;
    let base = RelativePath::parse(&query.path)?;
    let start = fs::canonicalize(base.join_onto(&root)).map_err(|e| match e.kind() {
        std::io::ErrorKind::NotFound => failed(format!("There is no such file or folder: {}.", base.display())),
        _ => failed(format!("Cannot open {}: {e}", base.display())),
    })?;
    if !start.starts_with(&root) {
        return Err(failed("That path leads outside the workspace."));
    }
    // One file may be named as well as a folder. The walker leaves these folders out below where it starts, so a path that starts
    // inside one of them is refused here.
    if start.strip_prefix(&root).is_ok_and(|inside| inside.components().any(|c| kept_out(c.as_os_str()))) {
        return Err(failed(format!("{} is in a folder of git or of Ranzip, which is not searched.", base.display())));
    }
    let finder = query.pattern.as_deref().map(|p| Finder::new(query, p)).transpose()?;
    let matcher = query.glob.as_deref().map(glob_matcher).transpose()?;
    let deadline = Instant::now() + Duration::from_secs(MAX_SECONDS);

    let walker = WalkBuilder::new(&start)
        .follow_links(false)
        .hidden(false)
        .git_global(false)
        .git_exclude(false)
        .parents(false)
        .require_git(false)
        .sort_by_file_name(Ord::cmp)
        .filter_entry(|entry| !kept_out(entry.file_name()))
        .build();

    let (mut looked, mut skipped_big, mut skipped_binary, mut denied) = (0usize, 0usize, 0usize, 0usize);
    let mut results: Vec<Value> = Vec::new();
    let mut reply_bytes = 0usize;
    let mut stopped: Option<&str> = None;
    'files: for entry in walker.filter_map(Result::ok) {
        let Some(kind) = entry.file_type() else { continue };
        if !kind.is_file() || entry.path_is_symlink() {
            continue;
        }
        if looked >= MAX_FILES {
            stopped = Some("files");
            break;
        }
        if Instant::now() > deadline {
            stopped = Some("time");
            break;
        }
        looked += 1;
        let Ok(inside) = entry.path().strip_prefix(&root) else { continue };
        let relative: Vec<String> = inside.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect();
        let Ok(path) = RelativePath::parse(&relative.join("/")) else { continue };
        if let Some(matcher) = &matcher
            && !matcher.is_match(path.display())
        {
            continue;
        }
        if !grants.allows(&Permission::new(Action::Read, path.resource())) {
            denied += 1;
            continue;
        }
        let Some(finder) = &finder else {
            // Listing by name.
            reply_bytes += path.display().len() + 16;
            results.push(json!({ "path": path.display() }));
            if results.len() >= query.max_results || reply_bytes > MAX_READ_BYTES {
                stopped = Some("results");
                break;
            }
            continue;
        };
        let Ok(mut file) = fs::File::open(entry.path()) else { continue };
        let Ok(meta) = file.metadata() else { continue };
        if meta.len() > MAX_FILE_BYTES {
            skipped_big += 1;
            continue;
        }
        if !is_text(&mut file) {
            skipped_binary += 1;
            continue;
        }
        // The file is opened again at its start rather than seeking back, which keeps the sniffing apart from the reading.
        let Ok(file) = fs::File::open(entry.path()) else { continue };
        let mut reader = BufReader::new(file.take(MAX_FILE_BYTES));
        let mut line = String::new();
        let mut number = 0usize;
        loop {
            line.clear();
            match reader.read_line(&mut line) {
                Ok(0) | Err(_) => break,
                Ok(_) => {}
            }
            number += 1;
            if finder.matches(&line) {
                let text = shown(&line);
                reply_bytes += path.display().len() + text.len() + 32;
                results.push(json!({ "path": path.display(), "line": number, "text": text }));
                if results.len() >= query.max_results || reply_bytes > MAX_READ_BYTES {
                    stopped = Some("results");
                    break 'files;
                }
            }
        }
    }
    Ok(json!({
        "results": results,
        "files_looked_at": looked,
        "truncated": stopped.is_some(),
        "stopped_because": stopped,
        "skipped_too_large": skipped_big,
        "skipped_not_text": skipped_binary,
        "skipped_not_readable": denied,
    }))
}

/// The `workspace.search` tool.
pub struct SearchTool {
    spec: ToolSpec,
}

impl SearchTool {
    /// A new tool.
    pub fn new() -> Self {
        let schema = json!({
            "type": "object",
            "properties": {
                "pattern": {"type": "string", "maxLength": MAX_PATTERN, "description": "Text to find in the files (a line that has it is a match)"},
                "regex": {"type": "boolean", "description": "Treat pattern as a regular expression"},
                "ignore_case": {"type": "boolean", "description": "Do not tell upper from lower case"},
                "glob": {"type": "string", "maxLength": MAX_PATTERN, "description": "Only files whose path matches, such as src/**/*.rs or *.md"},
                "path": {"type": "string", "maxLength": 512, "description": "The folder or file to look in, relative to the workspace (the whole workspace if left out)"},
                "max_results": {"type": "integer", "minimum": 1, "maximum": MAX_RESULTS, "description": "At most this many results (50 if left out)"}
            },
            "additionalProperties": false
        });
        let mut spec = ToolSpec::new(
            "workspace.search",
            "Search files",
            "Finds files by name (glob) and lines of text in them (pattern), in the workspace. It looks only at files you may read, leaves out what git ignores and files that are not text, and says when it stopped early.",
            schema,
        );
        spec.annotations = ToolAnnotations::safe_read();
        Self { spec }
    }
}

impl Default for SearchTool {
    fn default() -> Self {
        Self::new()
    }
}

#[async_trait]
impl Tool for SearchTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let root = ctx
            .workspace_root
            .clone()
            .ok_or_else(|| failed("No workspace folder is configured for this execution."))?;
        let grants = ctx.grants.clone();
        let query = Query::from_arguments(&args)?;
        tokio::task::spawn_blocking(move || search(&root, &grants, &query))
            .await
            .map_err(|e| failed(format!("The search failed: {e}")))?
    }
}

#[cfg(test)]
mod tests {
    use ranzip_core::{ExecutionId, TenantId, ToolCallId};

    use super::*;

    fn everything() -> Grants {
        Grants::none().with(Permission::new(Action::Read, "workspace:*"))
    }

    fn query(pattern: Option<&str>, glob: Option<&str>) -> Query {
        Query {
            pattern: pattern.map(str::to_string),
            regex: false,
            ignore_case: false,
            glob: glob.map(str::to_string),
            path: ".".into(),
            max_results: DEFAULT_RESULTS,
        }
    }

    fn paths(reply: &Value) -> Vec<String> {
        let mut seen: Vec<String> =
            reply["results"].as_array().unwrap().iter().map(|r| r["path"].as_str().unwrap().to_string()).collect();
        seen.dedup();
        seen
    }

    /// A small project: sources, a readme, what git ignores, the git folder, a binary and a file nobody may read.
    fn project() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let put = |path: &str, body: &[u8]| {
            let full = dir.path().join(path);
            fs::create_dir_all(full.parent().unwrap()).unwrap();
            fs::write(full, body).unwrap();
        };
        put("src/a.rs", b"fn main() {}\nfn Helper() {}\n");
        put("src/deep/b.rs", b"// main is elsewhere\n");
        put("README.md", b"# Title\nrun main to start\n");
        put(".gitignore", b"target/\n");
        put("target/out.rs", b"fn main() { ignored }\n");
        put(".git/config", b"main = secret\n");
        put(".ranzip/state", b"main = secret\n");
        put("image.bin", b"main\0\0\0");
        dir
    }

    #[test]
    fn a_pattern_finds_the_lines_that_have_it_with_where_they_are() {
        let dir = project();
        let reply = search(dir.path(), &everything(), &query(Some("main"), None)).unwrap();
        let found: Vec<(String, u64)> = reply["results"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| (r["path"].as_str().unwrap().into(), r["line"].as_u64().unwrap()))
            .collect();
        assert_eq!(found, vec![("README.md".to_string(), 2), ("src/a.rs".into(), 1), ("src/deep/b.rs".into(), 1)]);
        assert!(reply["results"][1]["text"].as_str().unwrap().contains("fn main"));
        assert_eq!(reply["truncated"], json!(false));
        assert_eq!(reply["skipped_not_text"], json!(1), "the binary file was skipped and counted");
    }

    #[test]
    fn what_git_ignores_and_the_folders_of_git_and_ranzip_are_never_searched() {
        let dir = project();
        let reply = search(dir.path(), &everything(), &query(Some("main"), None)).unwrap();
        let seen = paths(&reply);
        for left_out in ["target/out.rs", ".git/config", ".ranzip/state"] {
            assert!(!seen.iter().any(|p| p == left_out), "{left_out} in {seen:?}");
        }
        let by_name = search(dir.path(), &everything(), &query(None, Some("**/*"))).unwrap();
        let names = paths(&by_name);
        assert!(
            names.contains(&".gitignore".to_string())
                && !names.iter().any(|p| p.starts_with("target/") || p.starts_with(".git/")),
            "{names:?}"
        );
    }

    #[test]
    fn one_file_can_be_searched_by_its_path_under_the_same_rules() {
        let dir = project();
        let mut one = query(Some("main"), None);
        one.path = "src/a.rs".into();
        assert_eq!(paths(&search(dir.path(), &everything(), &one).unwrap()), ["src/a.rs"]);
        for kept_out in [".git/config", ".ranzip/state"] {
            one.path = kept_out.into();
            assert!(search(dir.path(), &everything(), &one).is_err(), "{kept_out}");
        }
        one.path = "src/a.rs".into();
        let readme_only = Grants::none().with(Permission::new(Action::Read, "workspace:README.md"));
        assert_eq!(paths(&search(dir.path(), &readme_only, &one).unwrap()), Vec::<String>::new());
    }

    #[test]
    fn case_regular_expressions_and_globs_narrow_what_is_found() {
        let dir = project();
        let mut q = query(Some("helper"), None);
        assert!(paths(&search(dir.path(), &everything(), &q).unwrap()).is_empty(), "case matters unless said");
        q.ignore_case = true;
        assert_eq!(paths(&search(dir.path(), &everything(), &q).unwrap()), vec!["src/a.rs"]);
        let mut re = query(Some(r"fn\s+\w+\(\)"), Some("*.rs"));
        re.regex = true;
        let reply = search(dir.path(), &everything(), &re).unwrap();
        assert_eq!(reply["results"].as_array().unwrap().len(), 2, "two functions in src/a.rs, not the readme");
        // A glob with a folder is matched from the workspace; one without means any folder.
        assert_eq!(
            paths(&search(dir.path(), &everything(), &query(None, Some("src/*.rs"))).unwrap()),
            vec!["src/a.rs"]
        );
        assert_eq!(
            paths(&search(dir.path(), &everything(), &query(None, Some("*.rs"))).unwrap()),
            vec!["src/a.rs", "src/deep/b.rs"]
        );
        let mut inside = query(Some("main"), None);
        inside.path = "src".into();
        assert_eq!(paths(&search(dir.path(), &everything(), &inside).unwrap()), vec!["src/a.rs", "src/deep/b.rs"]);
    }

    #[test]
    fn only_what_the_execution_may_read_is_looked_at_and_counted() {
        let dir = project();
        let src_only = Grants::none().with(Permission::new(Action::Read, "workspace:src/*"));
        let reply = search(dir.path(), &src_only, &query(Some("main"), None)).unwrap();
        assert_eq!(paths(&reply), vec!["src/a.rs", "src/deep/b.rs"], "the readme is not for this run");
        assert!(reply["skipped_not_readable"].as_u64().unwrap() >= 1);
        assert!(
            search(dir.path(), &Grants::none(), &query(Some("main"), None)).unwrap()["results"]
                .as_array()
                .unwrap()
                .is_empty()
        );
    }

    #[test]
    fn a_search_stops_at_its_limits_and_says_so() {
        let dir = tempfile::tempdir().unwrap();
        for n in 0..30 {
            fs::write(dir.path().join(format!("f{n:02}.txt")), "needle\nneedle\n").unwrap();
        }
        let mut q = query(Some("needle"), None);
        q.max_results = 7;
        let reply = search(dir.path(), &everything(), &q).unwrap();
        assert_eq!(
            (reply["results"].as_array().unwrap().len(), reply["truncated"].clone(), reply["stopped_because"].clone()),
            (7, json!(true), json!("results"))
        );
        // A line that is too long is cut, a file that is too large is skipped.
        fs::write(dir.path().join("wide.txt"), format!("needle {}\n", "x".repeat(2000))).unwrap();
        fs::write(dir.path().join("huge.txt"), format!("needle\n{}", "y".repeat(MAX_FILE_BYTES as usize + 1))).unwrap();
        let mut one = query(Some("needle"), Some("wide.txt"));
        one.max_results = 5;
        let wide = search(dir.path(), &everything(), &one).unwrap();
        assert!(wide["results"][0]["text"].as_str().unwrap().chars().count() <= MAX_LINE_CHARS + 4);
        let big = search(dir.path(), &everything(), &query(Some("needle"), Some("huge.txt"))).unwrap();
        assert_eq!((big["results"].as_array().unwrap().len(), big["skipped_too_large"].clone()), (0, json!(1)));
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_never_followed_so_what_is_outside_is_never_read() {
        let outside = tempfile::tempdir().unwrap();
        fs::write(outside.path().join("secret.txt"), "needle top secret").unwrap();
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "needle").unwrap();
        std::os::unix::fs::symlink(outside.path().join("secret.txt"), dir.path().join("link.txt")).unwrap();
        std::os::unix::fs::symlink(outside.path(), dir.path().join("folder-link")).unwrap();
        let reply = search(dir.path(), &everything(), &query(Some("needle"), None)).unwrap();
        assert_eq!(paths(&reply), vec!["a.txt"]);
        let mut through = query(Some("needle"), None);
        through.path = "folder-link".into();
        assert!(search(dir.path(), &everything(), &through).is_err(), "a folder that leads outside is not searched");
    }

    #[test]
    fn a_search_asks_for_something_and_nothing_odd_and_a_bad_pattern_is_explained() {
        let ask = |args: Value| Query::from_arguments(&args);
        assert!(ask(json!({})).is_err(), "nothing to look for");
        assert!(ask(json!({"regex": true, "glob": "*.rs"})).is_err(), "regex is about a pattern");
        assert!(ask(json!({"pattern": "x", "shell": true})).is_err());
        assert!(ask(json!({"pattern": 5})).is_err());
        assert!(ask(json!({"pattern": "x", "max_results": 0})).is_err());
        assert!(ask(json!({"pattern": "x", "max_results": MAX_RESULTS + 1})).is_err());
        assert!(ask(json!({"pattern": "x", "ignore_case": "yes"})).is_err());
        assert_eq!(ask(json!({"pattern": "x"})).unwrap().path, ".");
        let dir = project();
        let mut bad = query(Some("("), None);
        bad.regex = true;
        assert!(
            matches!(search(dir.path(), &everything(), &bad), Err(ToolError::Failed(why)) if why.contains("regular expression"))
        );
        let mut huge = query(Some(r"(a{1000}){1000}"), None);
        huge.regex = true;
        assert!(
            search(dir.path(), &everything(), &huge).is_err(),
            "a pattern that needs too much memory is refused, not run"
        );
        assert!(search(dir.path(), &everything(), &query(None, Some("[unclosed"))).is_err());
        let mut missing = query(Some("x"), None);
        missing.path = "nowhere".into();
        assert!(search(dir.path(), &everything(), &missing).is_err());
    }

    #[tokio::test]
    async fn the_tool_reads_only_and_needs_a_workspace() {
        let dir = project();
        let mut ctx = ToolContext {
            execution_id: ExecutionId::new(),
            root: None,
            tenant: TenantId::local(),
            call_id: ToolCallId("c".into()),
            grants: everything(),
            cancel: tokio_util::sync::CancellationToken::new(),
            workspace_root: Some(dir.path().to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        };
        let tool = SearchTool::new();
        assert!(tool.spec().annotations.read_only && !tool.spec().requires_approval);
        let reply = tool.call(&ctx, json!({"pattern": "Helper"})).await.unwrap();
        assert_eq!(paths(&reply), vec!["src/a.rs"]);
        ctx.workspace_root = None;
        assert!(tool.call(&ctx, json!({"pattern": "Helper"})).await.is_err());
    }
}
