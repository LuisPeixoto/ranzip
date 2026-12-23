//! The tools: `app.start`, `app.logs`, `app.stop`, `browser.open`, `browser.act`, `browser.look` and `browser.close`.
//!
//! Each work has at most one application and one browser, kept in [`Sessions`] by the folder of the work's copy. They end when the agent
//! stops them, after fifteen idle minutes, and when the work's round ends or the work is discarded (the work service calls
//! [`stop_under`]). The tools need `exec:browser` among the access of the work, a system that can keep a process to one port of the
//! loopback and a browser to start; where one is missing they say which, and start nothing.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use base64::Engine as _;
use ranzip_core::{Action, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec};
use ranzip_sandbox::confine::enforced;
use ranzip_sandbox::service::{Service, ServiceSpec, free_port};
use ranzip_sandbox::trial::Trial;
use ranzip_sandbox::{ExecConfig, plan_trial};
use serde_json::{Value, json};
use tokio::sync::Mutex as AsyncMutex;

use crate::session::{Browser, Launch, PageReport, Viewport, browser_dir};

/// How long an application or a browser may sit unused before it is ended.
pub const IDLE: Duration = Duration::from_secs(15 * 60);
/// How long an application has to start listening, when the call does not say.
const READY: Duration = Duration::from_secs(30);
/// The most of an application's output given to the model.
const LOG_SHOWN: usize = 16 * 1024;

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

struct Session {
    app: Option<Service>,
    /// The throwaway copy the application runs in (ADR-0114).
    trial: Option<Trial>,
    browser: Option<Browser>,
    viewport: Viewport,
    used: Instant,
}

/// The applications and browsers of the works that are running, by the folder of each work's copy.
#[derive(Default)]
pub struct Sessions {
    all: parking_lot::Mutex<HashMap<PathBuf, Arc<AsyncMutex<Session>>>>,
}

static SESSIONS: OnceLock<Sessions> = OnceLock::new();

/// The applications and browsers of this process.
pub fn sessions() -> &'static Sessions {
    SESSIONS.get_or_init(Sessions::default)
}

/// End every application and browser of this process. A program that ends must call it: what the sessions hold is a process group of
/// its own, which nothing else would end.
pub async fn stop_all() {
    sessions().stop_all().await;
}

/// End every application and browser of the works whose copy is `root` or inside it: at the end of a round, when a work is discarded or
/// deleted, and when the program ends.
pub async fn stop_under(root: &Path) {
    sessions().stop_under(root).await;
}

impl Sessions {
    fn of(&self, root: &Path) -> Arc<AsyncMutex<Session>> {
        self.all
            .lock()
            .entry(root.to_path_buf())
            .or_insert_with(|| {
                Arc::new(AsyncMutex::new(Session {
                    app: None,
                    trial: None,
                    browser: None,
                    viewport: Viewport::Desktop,
                    used: Instant::now(),
                }))
            })
            .clone()
    }

    /// End the application and the browser of every work under `root`.
    pub async fn stop_under(&self, root: &Path) {
        // Take them out of the map first: a call that asks for the session after this starts a new one, never one that is being ended.
        let found: Vec<Arc<AsyncMutex<Session>>> = {
            let mut all = self.all.lock();
            let paths: Vec<PathBuf> = all.keys().filter(|path| path.starts_with(root)).cloned().collect();
            paths.iter().filter_map(|path| all.remove(path)).collect()
        };
        for session in found {
            stop(&mut *session.lock().await).await;
        }
    }

    /// End every application and browser, whatever path their work has.
    pub async fn stop_all(&self) {
        let found: Vec<Arc<AsyncMutex<Session>>> = self.all.lock().drain().map(|(_, s)| s).collect();
        for session in found {
            stop(&mut *session.lock().await).await;
        }
    }

    /// End what has sat unused for [`IDLE`].
    async fn reap(&self) {
        let found: Vec<Arc<AsyncMutex<Session>>> = self.all.lock().values().cloned().collect();
        for session in found {
            if let Ok(mut open) = session.try_lock()
                && open.used.elapsed() > IDLE
                && (open.app.is_some() || open.browser.is_some())
            {
                stop(&mut open).await;
            }
        }
    }
}

async fn stop(session: &mut Session) {
    if let Some(mut browser) = session.browser.take() {
        browser.close().await;
    }
    if let Some(mut app) = session.app.take() {
        app.stop().await;
    }
    // A copy that cannot be counted now is left there, and counted when the list is next read.
    if let Some(trial) = session.trial.take()
        && let Err(e) = trial.end()
    {
        tracing::warn!("the copy an application ran in was not counted: {e}");
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    AppStart,
    AppLogs,
    AppStop,
    Open,
    Act,
    Look,
    Close,
}

/// One of the tools.
pub struct BrowserTool {
    kind: Kind,
    config: ExecConfig,
    spec: ToolSpec,
}

/// The tools of the browser.
pub fn browser_tools(config: ExecConfig) -> Vec<Arc<dyn Tool>> {
    let path = json!({"type": "string", "minLength": 1, "maxLength": 512, "description": "A page of the application: a path that starts with /, such as /tickets?id=3"});
    let viewport = json!({"type": "string", "enum": ["desktop", "mobile"], "description": "desktop (1280×800, the default) or mobile (390×844)"});
    let none = json!({"type": "object", "properties": {}, "additionalProperties": false});
    let defs: Vec<(Kind, &str, &str, &str, Value, bool)> = vec![
        (
            Kind::AppStart,
            "app.start",
            "Start the application",
            "Starts the application you built, in the same sandbox as every command (your copy's files, no network) and with one port of this computer's loopback, which is given to it in PORT (and HOST=127.0.0.1): it must listen there. Waits until it does. One application a work: starting another ends the first. Then use browser.open.",
            json!({"type": "object", "properties": {
                "program": {"type": "string", "minLength": 1, "maxLength": 1000, "description": "The program, such as node or npm"},
                "args": {"type": "array", "items": {"type": "string", "maxLength": 1000}, "maxItems": 128, "description": "Its arguments, such as [\"server.js\"]"},
                "cwd": {"type": "string", "maxLength": 512, "description": "A folder of the workspace, relative to its top"},
                "ready_seconds": {"type": "integer", "minimum": 1, "maximum": 120, "description": "How long to wait for it to listen (30 if left out)"}
            }, "required": ["program"], "additionalProperties": false}),
            false,
        ),
        (
            Kind::AppLogs,
            "app.logs",
            "Application output",
            "The end of what the running application printed, and whether it is still running.",
            none.clone(),
            true,
        ),
        (
            Kind::AppStop,
            "app.stop",
            "Stop the application",
            "Ends the application and the browser of this work.",
            none.clone(),
            false,
        ),
        (
            Kind::Open,
            "browser.open",
            "Open a page",
            "Opens a page of the application in a browser that can reach nothing else, waits for it to settle and says what is on it: title, text, headings and the controls you can use, numbered. Also says what is broken (an exception, a console error, a request to the application that failed, a blank page).",
            json!({"type": "object", "properties": {"path": path.clone(), "viewport": viewport}, "required": ["path"], "additionalProperties": false}),
            false,
        ),
        (
            Kind::Act,
            "browser.act",
            "Use the page",
            "Does one thing a person would do to the page you last looked at: click or check a control by its number, type text into a field, select an option of a list, or press a key. Then waits for the page to settle and says where it is and what broke. Use browser.look to see the result.",
            json!({"type": "object", "properties": {
                "action": {"type": "string", "enum": ["click", "type", "select", "check", "press"]},
                "ref": {"type": "integer", "minimum": 1, "maximum": 150, "description": "The number of the control, from the last look or open"},
                "value": {"type": "string", "maxLength": 2000, "description": "The text to type, the option to select, or the key to press (Enter, Tab, Escape, ArrowDown, ArrowUp, Backspace, Space)"}
            }, "required": ["action"], "additionalProperties": false}),
            false,
        ),
        (
            Kind::Look,
            "browser.look",
            "Look at the page",
            "What the page shows now: title, text, headings, the numbered controls, what is broken, and a picture of the window (which you see if you can read images).",
            json!({"type": "object", "properties": {"screenshot": {"type": "boolean", "description": "Include a picture (true if left out)"}}, "additionalProperties": false}),
            true,
        ),
        (
            Kind::Close,
            "browser.close",
            "Close the browser",
            "Closes the browser; the application keeps running.",
            none,
            false,
        ),
    ];
    defs.into_iter()
        .map(|(kind, id, title, description, schema, read_only)| {
            let mut spec = ToolSpec::new(id, title, description, schema);
            // What an agent does here changes only the application of its own work, which lives in its sandbox and goes with it.
            spec.annotations =
                ToolAnnotations { read_only, destructive: false, idempotent: read_only, open_world: false };
            spec.requires_approval = true;
            spec.timeout_ms = 150_000;
            spec.max_output_bytes = 8 * 1024 * 1024;
            Arc::new(BrowserTool { kind, config: config.clone(), spec }) as Arc<dyn Tool>
        })
        .collect()
}

fn report_json(report: &PageReport, include_picture: bool) -> Value {
    let mut out = json!({
        "title": report.title,
        "path": report.path,
        "headings": report.headings,
        "text": report.text,
        "controls": report.controls,
    });
    if report.text_cut {
        out["text_cut"] = json!(true);
    }
    if report.more_controls {
        out["more_controls"] = json!(true);
    }
    out["broken"] = json!(!report.problems.is_empty());
    out["problems"] = json!(report.problems);
    if !report.blocked.is_empty() {
        out["blocked_outside_the_application"] = json!(report.blocked);
    }
    if include_picture && let Some(png) = &report.screenshot {
        out["$images"] = json!([{
            "base64": base64::engine::general_purpose::STANDARD.encode(png),
            "alt": format!("the page {}", report.path)
        }]);
    }
    out
}

impl BrowserTool {
    fn refuse_here(&self, ctx: &ToolContext) -> Result<(), ToolError> {
        if !ctx.grants.allows(&Permission::new(Action::Execute, "exec:browser")) {
            return Err(failed(
                "This work has no permission to use a browser: its access does not hold `exec:browser`, which a person approves with the plan.",
            ));
        }
        if !enforced().loopback {
            return Err(failed(
                "This system cannot keep a program to one port of the loopback and nothing else of the network, so neither the application nor a browser is started. Nothing was opened.",
            ));
        }
        Ok(())
    }

    async fn start_app(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let port = free_port().map_err(|e| failed(format!("No port could be chosen: {e}")))?;
        let root = workspace(ctx)?;
        let session = sessions().of(&root);
        let mut open = session.lock().await;
        // One application a work: the first, and the browser that was looking at it, end.
        stop(&mut open).await;
        // It runs in a copy made now, so what it writes is never committed with the work (ADR-0114).
        let trial = Trial::make(&self.config, &root, "app")
            .map_err(|e| failed(format!("No copy to run the application in could be made: {e}")))?;
        let tree = trial.tree.clone();
        open.trial = Some(trial);
        let plan = plan_trial(&self.config, &root, &tree, &args, port)?;
        let ready = plan.ready_seconds.map_or(READY, Duration::from_secs);
        let mut service = Service::start(
            &plan.native,
            ServiceSpec {
                program: plan.program.clone(),
                args: plan.args.clone(),
                cwd: plan.cwd.clone(),
                env: plan.env.clone(),
                port,
                ready_within: ready,
            },
        )
        .await
        .map_err(|e| failed(ranzip_core::redact_text(&e.0)))?;
        let started_logs = ranzip_core::redact_text(&service.logs());
        let running = service.running();
        open.app = Some(service);
        open.used = Instant::now();
        Ok(json!({
            "started": running,
            "port": port,
            "listening_on": format!("http://127.0.0.1:{port}"),
            "next": "Use browser.open with a path of the application, such as \"/\".",
            "note": "It runs in a throwaway copy of the files as they are now: start it again to see later changes. What it writes is discarded, and no file it writes may be handed over.",
            "output": tail(&started_logs),
        }))
    }

    async fn browser_call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let root = workspace(ctx)?;
        let session = sessions().of(&root);
        let mut open = session.lock().await;
        open.used = Instant::now();
        match self.kind {
            Kind::AppLogs => {
                let Some(app) = open.app.as_mut() else {
                    return Err(failed("No application is running. Start it with app.start."));
                };
                let running = app.running();
                Ok(json!({"running": running, "output": tail(&ranzip_core::redact_text(&app.logs()))}))
            }
            Kind::AppStop => {
                let had = open.app.is_some() || open.browser.is_some();
                stop(&mut open).await;
                let wrote = ranzip_sandbox::trial::written(&self.config, &root)
                    .map_err(|e| failed(format!("What the application wrote could not be read: {e}")))?;
                Ok(json!({"stopped": had, "wrote": wrote.iter().take(50).collect::<Vec<_>>()}))
            }
            Kind::Close => {
                if let Some(mut browser) = open.browser.take() {
                    browser.close().await;
                }
                Ok(json!({"closed": true}))
            }
            Kind::Open | Kind::Act | Kind::Look => {
                let (running, port) = match open.app.as_mut() {
                    Some(app) => (app.running(), app.port()),
                    None => return Err(failed("No application is running. Start it with app.start first.")),
                };
                if !running {
                    let output = open.app.as_ref().map(|a| ranzip_core::redact_text(&a.logs())).unwrap_or_default();
                    return Err(failed(format!(
                        "The application is no longer running. It printed:\n{}",
                        tail(&output)
                    )));
                }
                let alive = open.browser.as_mut().is_some_and(Browser::running);
                if !alive {
                    if self.kind != Kind::Open {
                        return Err(failed("No page is open. Use browser.open first."));
                    }
                    let chrome = crate::chrome::find_chrome().ok_or_else(|| {
                        failed("No browser was found. Install Google Chrome, Chromium or Edge, or set RANZIP_CHROME to the file of one.")
                    })?;
                    let state = ranzip_sandbox::exec_state_dir(&self.config, &root);
                    let launch = Launch {
                        chrome,
                        own_dir: browser_dir(&state),
                        data_home: self.config.data_home.clone(),
                        port,
                        viewport: open.viewport,
                    };
                    // A browser that was left from before is replaced, never reused across applications.
                    let _ = std::fs::remove_dir_all(&launch.own_dir);
                    open.browser = Some(Browser::launch(launch).await.map_err(failed)?);
                }
                let browser = open.browser.as_ref().expect("a browser is open");
                match self.kind {
                    Kind::Open => {
                        let path =
                            args.get("path").and_then(Value::as_str).ok_or_else(|| failed("`path` is missing."))?;
                        let viewport = match args.get("viewport").and_then(Value::as_str) {
                            None => Viewport::Desktop,
                            Some(word) => {
                                Viewport::parse(word).ok_or_else(|| failed("`viewport` is desktop or mobile."))?
                            }
                        };
                        let report = browser.open(path, viewport).await.map_err(failed)?;
                        open.viewport = viewport;
                        Ok(report_json(&report, false))
                    }
                    Kind::Act => {
                        let action =
                            args.get("action").and_then(Value::as_str).ok_or_else(|| failed("`action` is missing."))?;
                        let reference = args.get("ref").and_then(Value::as_u64).map(|n| n as u32);
                        let value = args.get("value").and_then(Value::as_str);
                        browser.act(action, reference, value).await.map_err(failed)?;
                        let report = browser.look(false).await.map_err(failed)?;
                        Ok(json!({
                            "done": action,
                            "path": report.path,
                            "title": report.title,
                            "broken": !report.problems.is_empty(),
                            "problems": report.problems,
                            "next": "Use browser.look to see the page now.",
                        }))
                    }
                    _ => {
                        let picture = args.get("screenshot").and_then(Value::as_bool).unwrap_or(true);
                        let report = browser.look(picture).await.map_err(failed)?;
                        Ok(report_json(&report, picture))
                    }
                }
            }
            Kind::AppStart => unreachable!("handled by the caller"),
        }
    }
}

/// The work's copy, with links followed.
fn workspace(ctx: &ToolContext) -> Result<PathBuf, ToolError> {
    let root =
        ctx.workspace_root.as_ref().ok_or_else(|| failed("No workspace folder is configured for this execution."))?;
    std::fs::canonicalize(root).map_err(|e| failed(format!("The workspace folder cannot be used: {e}")))
}

fn tail(text: &str) -> String {
    if text.len() <= LOG_SHOWN {
        return text.to_string();
    }
    let mut start = text.len() - LOG_SHOWN;
    while !text.is_char_boundary(start) {
        start += 1;
    }
    format!("… [earlier output left out]\n{}", &text[start..])
}

#[async_trait]
impl Tool for BrowserTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        Some(match self.kind {
            Kind::AppStart => {
                let program = args.get("program").and_then(Value::as_str)?;
                let mut words = vec![program.to_string()];
                for word in args.get("args").and_then(Value::as_array).into_iter().flatten() {
                    // A word that is not text cannot be shown as one: say so rather than leave it out of what is approved.
                    words.push(word.as_str().map_or_else(|| word.to_string(), str::to_string));
                }
                let line = ranzip_sandbox::shown_line(&words);
                let cwd = args
                    .get("cwd")
                    .and_then(Value::as_str)
                    .map_or(String::new(), |c| format!(" in {}", ranzip_sandbox::shown_line(&[c.to_string()])));
                let line: String = line.chars().take(600).collect();
                format!(
                    "Start the application of this work: {line}{cwd}, with one port of the loopback and nothing else of the network"
                )
            }
            Kind::AppLogs => "Read what the application printed".into(),
            Kind::AppStop => "Stop the application and the browser".into(),
            Kind::Open => {
                format!("Open the page {} of the application in the browser", args.get("path").and_then(Value::as_str)?)
            }
            Kind::Act => format!("{} on the page", args.get("action").and_then(Value::as_str)?),
            Kind::Look => "Look at the page".into(),
            Kind::Close => "Close the browser".into(),
        })
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        self.refuse_here(ctx)?;
        sessions().reap().await;
        if ctx.cancel.is_cancelled() {
            return Err(failed("Cancelled."));
        }
        match self.kind {
            Kind::AppStart => self.start_app(ctx, args).await,
            _ => self.browser_call(ctx, args).await,
        }
    }
}
