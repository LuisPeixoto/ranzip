//! One browser, started inside the confinement, that can reach one address: the application of the work it belongs to.
//!
//! Four things keep it there. The confinement lets the browser's process connect to one port of the loopback and to nothing else (the
//! system refuses the rest). The command line points everything at a proxy that answers nowhere and resolves no name but the loopback.
//! Every request a page makes is paused and let through only when it is the application's own origin, or a `data:` or `blob:` URL;
//! anything else is failed and written down. And the model never sends the browser a script: it names an action and a control by number,
//! and the scripts that read the page run in an isolated world the page cannot reach.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use base64::Engine as _;
use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::process::Child;
use tokio::sync::{Notify, mpsc};

use crate::cdp::{Cdp, Event};

/// The script that reads a page: its title, its text, its headings and the controls a person could use, numbered.
const READ_PAGE: &str = include_str!("page.js");
/// The most problems and blocked requests kept between two looks.
const MAX_NOTES: usize = 40;
/// The longest a page is waited for to load.
const LOAD_TIME: Duration = Duration::from_secs(20);
/// How long the network has to be quiet for a page to count as settled.
const QUIET: Duration = Duration::from_millis(350);
/// The longest a page is waited for to settle after a load or an action.
const SETTLE_TIME: Duration = Duration::from_secs(8);
/// The most text typed into a control by one action.
pub const MAX_TYPED: usize = 2_000;

/// The size of the window.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewport {
    /// A wide window, as on a computer.
    Desktop,
    /// A narrow one, as on a phone.
    Mobile,
}

impl Viewport {
    fn size(self) -> (u32, u32, bool) {
        match self {
            Viewport::Desktop => (1280, 800, false),
            Viewport::Mobile => (390, 844, true),
        }
    }

    /// Read it from a word.
    pub fn parse(word: &str) -> Option<Viewport> {
        match word {
            "desktop" => Some(Viewport::Desktop),
            "mobile" => Some(Viewport::Mobile),
            _ => None,
        }
    }
}

/// What a person would see of the page, as words, and what went wrong while it was shown.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PageReport {
    /// The page's title.
    pub title: String,
    /// Where it is, in the application: path, query and fragment.
    pub path: String,
    /// What is written on it, at most 8 KB.
    pub text: String,
    /// The text was longer.
    pub text_cut: bool,
    /// Its headings.
    pub headings: Vec<String>,
    /// What can be clicked or typed in, numbered from 1 for `act`.
    pub controls: Vec<Value>,
    /// There were more controls than are listed.
    pub more_controls: bool,
    /// What is broken: an exception nobody caught, an error the page logged, a request to the application that failed, a blank page.
    pub problems: Vec<String>,
    /// Requests the page made to anything but the application, which were refused.
    pub blocked: Vec<String>,
    /// A picture of the window, PNG.
    pub screenshot: Option<Vec<u8>>,
}

/// What the browser has seen go wrong since the last time it was asked.
#[derive(Default)]
struct Observed {
    problems: Vec<String>,
    blocked: Vec<String>,
    inflight: usize,
    loads: u64,
    last_activity: Option<tokio::time::Instant>,
    urls: HashMap<String, String>,
}

impl Observed {
    fn problem(&mut self, text: String) {
        if self.problems.len() < MAX_NOTES && !self.problems.contains(&text) {
            self.problems.push(text);
        }
    }

    fn blocked(&mut self, url: &str) {
        let shown: String = url.chars().take(120).collect();
        if self.blocked.len() < MAX_NOTES && !self.blocked.contains(&shown) {
            self.blocked.push(shown);
        }
    }
}

/// A running browser.
pub struct Browser {
    child: Child,
    pid: Option<u32>,
    cdp: Cdp,
    session: String,
    origin: String,
    state: Arc<Mutex<Observed>>,
    activity: Arc<Notify>,
}

/// Whether a request is one the application made of itself, or a URL that holds its own data.
pub fn allowed_request(origin: &str, url: &str) -> bool {
    url == origin
        || url.strip_prefix(origin).is_some_and(|rest| rest.starts_with(['/', '?', '#']))
        || url.starts_with("data:")
        || url.starts_with("blob:")
        || url == "about:blank"
}

/// The URL of a path of the application, or why it is not one. The path starts with `/`, never `//` (which names another host) and
/// holds no backslash, space or control character.
pub fn app_url(origin: &str, path: &str) -> Result<String, String> {
    if !path.starts_with('/') || path.starts_with("//") || path.len() > 512 {
        return Err("A page is a path of the application, starting with / (for example /tickets).".into());
    }
    if path.chars().any(|c| c.is_control() || c == '\\' || c == ' ' || !c.is_ascii()) {
        return Err("A path holds no spaces, backslashes or control characters; write them percent-encoded.".into());
    }
    Ok(format!("{origin}{path}"))
}

fn short(text: &str, limit: usize) -> String {
    let one: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if one.chars().count() <= limit { one } else { format!("{}…", one.chars().take(limit).collect::<String>()) }
}

fn remote_text(value: &Value) -> String {
    value
        .get("value")
        .map(|v| v.as_str().map_or_else(|| v.to_string(), str::to_string))
        .or_else(|| value.get("description").and_then(Value::as_str).map(str::to_string))
        .unwrap_or_default()
}

/// What the browser told us that bears on the page being broken or on what it asked for.
fn observe(event: &Event, origin: &str, state: &Mutex<Observed>, cdp: &Cdp, session: &str, activity: &Notify) {
    let mut seen = state.lock();
    seen.last_activity = Some(tokio::time::Instant::now());
    match event.method.as_str() {
        "Fetch.requestPaused" => {
            let id = event.params["requestId"].as_str().unwrap_or_default().to_string();
            let url = event.params["request"]["url"].as_str().unwrap_or_default().to_string();
            let allow = allowed_request(origin, &url);
            if !allow {
                seen.blocked(&url);
            }
            drop(seen);
            let (cdp, session) = (cdp.clone(), session.to_string());
            tokio::spawn(async move {
                let _ = if allow {
                    cdp.send("Fetch.continueRequest", json!({"requestId": id}), Some(&session)).await
                } else {
                    cdp.send(
                        "Fetch.failRequest",
                        json!({"requestId": id, "errorReason": "BlockedByClient"}),
                        Some(&session),
                    )
                    .await
                };
            });
            activity.notify_waiters();
            return;
        }
        "Runtime.exceptionThrown" => {
            let details = &event.params["exceptionDetails"];
            let said = details["exception"]["description"]
                .as_str()
                .or_else(|| details["text"].as_str())
                .unwrap_or("an exception");
            seen.problem(format!("Uncaught exception: {}", short(said, 300)));
        }
        "Runtime.consoleAPICalled" if event.params["type"] == "error" => {
            let said: Vec<String> =
                event.params["args"].as_array().map(|a| a.iter().map(remote_text).collect()).unwrap_or_default();
            seen.problem(format!("console.error: {}", short(&said.join(" "), 300)));
        }
        "Network.requestWillBeSent" => {
            // A redirect is the same request again, and one end of it follows: it is counted once.
            if event.params.get("redirectResponse").is_none_or(Value::is_null) {
                seen.inflight += 1;
            }
            if let (Some(id), Some(url)) = (event.params["requestId"].as_str(), event.params["request"]["url"].as_str())
                && (seen.urls.len() < 500 || seen.urls.contains_key(id))
            {
                seen.urls.insert(id.to_string(), url.to_string());
            }
        }
        "Network.responseReceived" => {
            let url = event.params["response"]["url"].as_str().unwrap_or_default();
            let status = event.params["response"]["status"].as_u64().unwrap_or(0);
            let path = url.strip_prefix(origin).unwrap_or("");
            // A browser asks for the icon whether the page has one or not.
            if !path.is_empty() && status >= 400 && !path.starts_with("/favicon.ico") {
                seen.problem(format!("{path} returned {status}"));
            }
        }
        "Network.loadingFinished" => {
            seen.inflight = seen.inflight.saturating_sub(1);
            if let Some(id) = event.params["requestId"].as_str() {
                seen.urls.remove(id);
            }
        }
        "Network.loadingFailed" => {
            seen.inflight = seen.inflight.saturating_sub(1);
            let id = event.params["requestId"].as_str().unwrap_or_default();
            let url = seen.urls.remove(id).unwrap_or_default();
            let path = url.strip_prefix(origin).unwrap_or("").to_string();
            let cancelled = event.params["canceled"].as_bool().unwrap_or(false);
            if !path.is_empty() && !cancelled && !path.starts_with("/favicon.ico") {
                let why = event.params["errorText"].as_str().unwrap_or("it failed");
                seen.problem(format!("{path} could not be loaded ({why})"));
            }
        }
        "Page.loadEventFired" => seen.loads += 1,
        _ => {}
    }
    drop(seen);
    activity.notify_waiters();
}

#[cfg(unix)]
mod pipes {
    use std::fs::File;
    use std::os::fd::{AsRawFd, FromRawFd, OwnedFd, RawFd};

    /// A pipe with both ends moved above the descriptors the browser is given (3 and 4), closed on exec.
    pub fn pipe() -> std::io::Result<(OwnedFd, OwnedFd)> {
        let mut ends = [0 as RawFd; 2];
        // SAFETY: `pipe` fills the two integers it is given.
        if unsafe { libc::pipe(ends.as_mut_ptr()) } != 0 {
            return Err(std::io::Error::last_os_error());
        }
        let mut owned = Vec::new();
        for fd in ends {
            // SAFETY: `fcntl` with F_DUPFD_CLOEXEC returns a new descriptor at or above 10, and the old one is closed by `OwnedFd`.
            let moved = unsafe { libc::fcntl(fd, libc::F_DUPFD_CLOEXEC, 10) };
            // SAFETY: `fd` came from `pipe` and is owned here, closed once.
            let old = unsafe { OwnedFd::from_raw_fd(fd) };
            if moved < 0 {
                return Err(std::io::Error::last_os_error());
            }
            drop(old);
            // SAFETY: `moved` is a new descriptor nobody else owns.
            owned.push(unsafe { OwnedFd::from_raw_fd(moved) });
        }
        let write = owned.pop().expect("two ends");
        let read = owned.pop().expect("two ends");
        Ok((read, write))
    }

    /// Make the child see `commands` as descriptor 3 and `answers` as 4.
    ///
    /// # Safety
    /// The closure runs between `fork` and `exec` and only calls `dup2`.
    pub unsafe fn give_to(command: &mut tokio::process::Command, commands: RawFd, answers: RawFd) {
        // SAFETY: the closure only makes `dup2` system calls on descriptors that stay open until the exec.
        unsafe {
            command.pre_exec(move || {
                if libc::dup2(commands, 3) < 0 || libc::dup2(answers, 4) < 0 {
                    return Err(std::io::Error::last_os_error());
                }
                Ok(())
            });
        }
    }

    pub fn sender(fd: OwnedFd) -> std::io::Result<tokio::net::unix::pipe::Sender> {
        tokio::net::unix::pipe::Sender::from_file(File::from(fd))
    }

    pub fn receiver(fd: OwnedFd) -> std::io::Result<tokio::net::unix::pipe::Receiver> {
        tokio::net::unix::pipe::Receiver::from_file(File::from(fd))
    }

    pub fn raw(fd: &OwnedFd) -> RawFd {
        fd.as_raw_fd()
    }
}

/// How to start one.
#[derive(Clone, Debug)]
pub struct Launch {
    /// The browser's executable.
    pub chrome: PathBuf,
    /// Its own folder: home, temporary files and profile.
    pub own_dir: PathBuf,
    /// Ranzip's data folder, which it can never read.
    pub data_home: PathBuf,
    /// The port of the loopback where the application listens.
    pub port: u16,
    /// The size of the window.
    pub viewport: Viewport,
}

impl Browser {
    /// Start a browser that can reach the application on `launch.port` and nothing else, and open a blank page in it.
    #[cfg(unix)]
    pub async fn launch(launch: Launch) -> Result<Browser, String> {
        use ranzip_sandbox::confine::{Native, enforced};
        if !enforced().loopback {
            return Err("this system cannot keep a browser to one port of the loopback, so none is started.".into());
        }
        let mut native = Native::new(launch.own_dir.clone(), Vec::new(), false, Some(&launch.data_home))
            .with_loopback(launch.port)
            .for_browser();
        native.prepare().map_err(|e| e.0)?;
        let profile = native.own_dir.join("profile");
        std::fs::create_dir_all(&profile).map_err(|e| format!("The browser's folder could not be made: {e}"))?;
        let (commands_read, commands_write) = pipes::pipe().map_err(|e| e.to_string())?;
        let (answers_read, answers_write) = pipes::pipe().map_err(|e| e.to_string())?;
        let args = crate::chrome::arguments(&profile);
        let mut command =
            native.base_command(&launch.chrome.display().to_string(), &args, &native.own_dir, &[]).map_err(|e| e.0)?;
        // SAFETY: see `give_to`; the descriptors stay open in this process until after the spawn.
        unsafe { pipes::give_to(&mut command, pipes::raw(&commands_read), pipes::raw(&answers_write)) };
        let mut child = command.spawn().map_err(|e| format!("The browser could not be started: {e}"))?;
        drop((commands_read, answers_write));
        let pid = child.id();
        // What the browser prints is of no use and could fill a pipe.
        let said = Arc::new(Mutex::new(String::new()));
        if let Some(out) = child.stdout.take() {
            tokio::spawn(drain(out, said.clone()));
        }
        if let Some(err) = child.stderr.take() {
            tokio::spawn(drain(err, said.clone()));
        }
        let to = pipes::sender(commands_write).map_err(|e| e.to_string())?;
        let from = pipes::receiver(answers_read).map_err(|e| e.to_string())?;
        let (cdp, events) = Cdp::connect(from, to);
        let origin = format!("http://127.0.0.1:{}", launch.port);
        let state = Arc::new(Mutex::new(Observed::default()));
        let activity = Arc::new(Notify::new());
        let mut browser = Browser { child, pid, cdp, session: String::new(), origin, state, activity };
        match browser.attach(events, launch.viewport).await {
            Ok(()) => Ok(browser),
            Err(e) => {
                browser.close().await;
                let printed = said.lock().clone();
                Err(format!(
                    "The browser did not start: {e}{}",
                    if printed.trim().is_empty() {
                        String::new()
                    } else {
                        format!("\nIt printed:\n{}", short(&printed, 1500))
                    }
                ))
            }
        }
    }

    /// Not offered here.
    #[cfg(not(unix))]
    pub async fn launch(_launch: Launch) -> Result<Browser, String> {
        Err("this system cannot keep a browser to one port of the loopback, so none is started.".into())
    }

    async fn attach(&mut self, events: mpsc::UnboundedReceiver<Event>, viewport: Viewport) -> Result<(), String> {
        let said = |e: crate::cdp::CdpError| e.0;
        let created = self.cdp.send("Target.createTarget", json!({"url": "about:blank"}), None).await.map_err(said)?;
        let target = created["targetId"].as_str().ok_or("the browser opened no page")?.to_string();
        let attached = self
            .cdp
            .send("Target.attachToTarget", json!({"targetId": target, "flatten": true}), None)
            .await
            .map_err(said)?;
        self.session = attached["sessionId"].as_str().ok_or("the browser gave no session")?.to_string();
        // Watch before the first request exists: the filter is on before any page can be asked for.
        let (cdp, session, origin) = (self.cdp.clone(), self.session.clone(), self.origin.clone());
        let (state, activity) = (self.state.clone(), self.activity.clone());
        tokio::spawn(async move {
            let mut events = events;
            while let Some(event) = events.recv().await {
                if event.session.as_deref() == Some(session.as_str()) || event.session.is_none() {
                    observe(&event, &origin, &state, &cdp, &session, &activity);
                }
            }
        });
        let on = Some(self.session.as_str());
        self.cdp.send("Fetch.enable", json!({"patterns": [{"urlPattern": "*"}]}), on).await.map_err(said)?;
        for domain in ["Page.enable", "Runtime.enable", "Network.enable"] {
            self.cdp.send(domain, json!({}), on).await.map_err(said)?;
        }
        self.set_viewport(viewport).await.map_err(said)?;
        Ok(())
    }

    async fn set_viewport(&self, viewport: Viewport) -> Result<(), crate::cdp::CdpError> {
        let (width, height, mobile) = viewport.size();
        self.cdp
            .send(
                "Emulation.setDeviceMetricsOverride",
                json!({"width": width, "height": height, "deviceScaleFactor": 1, "mobile": mobile}),
                Some(&self.session),
            )
            .await
            .map(|_| ())
    }

    /// The address of the application this browser can reach.
    pub fn origin(&self) -> &str {
        &self.origin
    }

    /// Whether the browser is still running.
    pub fn running(&mut self) -> bool {
        matches!(self.child.try_wait(), Ok(None))
    }

    /// Go to a page of the application and wait for it to settle.
    pub async fn open(&self, path: &str, viewport: Viewport) -> Result<PageReport, String> {
        let url = app_url(&self.origin, path)?;
        self.set_viewport(viewport).await.map_err(|e| e.0)?;
        {
            let mut seen = self.state.lock();
            seen.problems.clear();
            seen.blocked.clear();
        }
        let before = self.state.lock().loads;
        let navigated =
            self.cdp.send("Page.navigate", json!({"url": url}), Some(&self.session)).await.map_err(|e| e.0)?;
        if let Some(why) = navigated["errorText"].as_str() {
            return Err(format!(
                "The page could not be opened: {why}. Is the application listening and does it serve {path}?"
            ));
        }
        let started = tokio::time::Instant::now();
        while self.state.lock().loads == before {
            if started.elapsed() > LOAD_TIME {
                self.state.lock().problem(format!("{path} did not finish loading in {} seconds", LOAD_TIME.as_secs()));
                break;
            }
            let _ = tokio::time::timeout(Duration::from_millis(200), self.activity.notified()).await;
        }
        self.settle().await;
        self.look(false).await
    }

    /// Show a page of HTML that is not the application's (an approved screen) in the same window, with nothing loaded from anywhere, and
    /// say what it shows.
    pub async fn show_html(&self, html: &str, viewport: Viewport) -> Result<PageReport, String> {
        let said = |e: crate::cdp::CdpError| e.0;
        self.set_viewport(viewport).await.map_err(said)?;
        self.cdp.send("Page.navigate", json!({"url": "about:blank"}), Some(&self.session)).await.map_err(said)?;
        let tree = self.cdp.send("Page.getFrameTree", json!({}), Some(&self.session)).await.map_err(said)?;
        let frame = tree["frameTree"]["frame"]["id"].as_str().ok_or("the page has no frame")?.to_string();
        self.cdp
            .send("Page.setDocumentContent", json!({"frameId": frame, "html": html}), Some(&self.session))
            .await
            .map_err(said)?;
        self.settle().await;
        {
            let mut seen = self.state.lock();
            seen.problems.clear();
        }
        let report = self.look(true).await?;
        Ok(report)
    }

    /// Wait until nothing is being asked for and nothing has happened for a moment, or give up after a while.
    pub async fn settle(&self) {
        let started = tokio::time::Instant::now();
        loop {
            let quiet = {
                let seen = self.state.lock();
                seen.inflight == 0 && seen.last_activity.is_none_or(|at| at.elapsed() >= QUIET)
            };
            if quiet || started.elapsed() > SETTLE_TIME {
                return;
            }
            tokio::time::sleep(Duration::from_millis(80)).await;
        }
    }

    /// Run a script of ours in a world of its own, which the page's scripts cannot see or change, and bring back its value.
    async fn run(&self, expression: &str) -> Result<Value, String> {
        let said = |e: crate::cdp::CdpError| e.0;
        let tree = self.cdp.send("Page.getFrameTree", json!({}), Some(&self.session)).await.map_err(said)?;
        let frame = tree["frameTree"]["frame"]["id"].as_str().ok_or("the page has no frame")?.to_string();
        let world = self
            .cdp
            .send(
                "Page.createIsolatedWorld",
                json!({"frameId": frame, "worldName": "ranzip", "grantUniveralAccess": false}),
                Some(&self.session),
            )
            .await
            .map_err(said)?;
        let context = world["executionContextId"].clone();
        let answer = self
            .cdp
            .send(
                "Runtime.evaluate",
                json!({"expression": expression, "contextId": context, "returnByValue": true, "awaitPromise": false}),
                Some(&self.session),
            )
            .await
            .map_err(said)?;
        if let Some(error) = answer.get("exceptionDetails") {
            return Err(format!("The page could not be read: {}", short(&error.to_string(), 200)));
        }
        Ok(answer["result"]["value"].clone())
    }

    /// What the page looks like now, and what has gone wrong since the last time this was asked.
    pub async fn look(&self, screenshot: bool) -> Result<PageReport, String> {
        let read = self.run(READ_PAGE).await?;
        let mut report = PageReport {
            title: read["title"].as_str().unwrap_or_default().to_string(),
            path: read["path"].as_str().unwrap_or_default().to_string(),
            text: read["text"].as_str().unwrap_or_default().to_string(),
            text_cut: read["text_cut"].as_bool().unwrap_or(false),
            headings: read["headings"]
                .as_array()
                .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default(),
            controls: read["controls"].as_array().cloned().unwrap_or_default(),
            more_controls: read["more_controls"].as_bool().unwrap_or(false),
            ..PageReport::default()
        };
        {
            let mut seen = self.state.lock();
            report.problems = std::mem::take(&mut seen.problems);
            report.blocked = std::mem::take(&mut seen.blocked);
        }
        if report.text.trim().is_empty() && report.controls.is_empty() {
            report.problems.push("The page is blank: nothing is written on it and nothing can be used.".into());
        }
        if screenshot {
            let shot = self
                .cdp
                .send("Page.captureScreenshot", json!({"format": "png"}), Some(&self.session))
                .await
                .map_err(|e| e.0)?;
            let data = shot["data"].as_str().ok_or("the browser sent no picture")?;
            report.screenshot = Some(
                base64::engine::general_purpose::STANDARD.decode(data).map_err(|_| "the picture could not be read")?,
            );
        }
        Ok(report)
    }

    /// Do one thing a person would do to a control of the page last looked at, named by its number.
    pub async fn act(&self, action: &str, reference: Option<u32>, value: Option<&str>) -> Result<(), String> {
        let said = |e: crate::cdp::CdpError| e.0;
        let on = Some(self.session.as_str());
        let control = |n: u32| format!("document.querySelector('[data-rz-ref=\"{n}\"]')");
        let need = |what: &str| {
            reference.ok_or_else(|| format!("`{what}` needs the number of a control (`ref`) from the last look."))
        };
        match action {
            "click" | "check" => {
                let n = need(action)?;
                let place = self
                    .run(&format!(
                        "(() => {{ const e = {c}; if (!e) return null; e.scrollIntoView({{block: 'center', inline: 'center'}}); const r = e.getBoundingClientRect(); return {{x: r.x + r.width / 2, y: r.y + r.height / 2, disabled: !!e.disabled}}; }})()",
                        c = control(n)
                    ))
                    .await?;
                if place.is_null() {
                    return Err(format!("There is no control {n} on the page: look again, the page may have changed."));
                }
                if place["disabled"] == true {
                    return Err(format!("Control {n} is disabled."));
                }
                let (x, y) = (place["x"].as_f64().unwrap_or(0.0), place["y"].as_f64().unwrap_or(0.0));
                for kind in ["mousePressed", "mouseReleased"] {
                    self.cdp
                        .send(
                            "Input.dispatchMouseEvent",
                            json!({"type": kind, "x": x, "y": y, "button": "left", "clickCount": 1}),
                            on,
                        )
                        .await
                        .map_err(said)?;
                }
            }
            "type" => {
                let n = need("type")?;
                let text = value.ok_or("`type` needs the text to write in `value`.")?;
                if text.chars().count() > MAX_TYPED {
                    return Err(format!("At most {MAX_TYPED} characters are typed at once."));
                }
                let focused = self
                    .run(&format!(
                        "(() => {{ const e = {c}; if (!e) return 'missing'; if (!(e.isContentEditable || ['INPUT','TEXTAREA'].includes(e.tagName))) return 'not a field'; e.scrollIntoView({{block: 'center'}}); e.focus(); if (e.select) e.select(); return 'ok'; }})()",
                        c = control(n)
                    ))
                    .await?;
                match focused.as_str() {
                    Some("ok") => {}
                    Some("missing") => return Err(format!("There is no control {n} on the page: look again.")),
                    _ => return Err(format!("Control {n} is not a field that takes text.")),
                }
                self.cdp.send("Input.insertText", json!({"text": text}), on).await.map_err(said)?;
            }
            "select" => {
                let n = need("select")?;
                let wanted = value.ok_or("`select` needs the option, by its text or value, in `value`.")?;
                let chosen = self
                    .run(&format!(
                        "(() => {{ const e = {c}; if (!e || e.tagName !== 'SELECT') return 'not a list'; const w = {w}; const o = [...e.options].find((o) => o.value === w || o.text.trim() === w); if (!o) return 'no such option'; e.value = o.value; e.dispatchEvent(new Event('input', {{bubbles: true}})); e.dispatchEvent(new Event('change', {{bubbles: true}})); return 'ok'; }})()",
                        c = control(n),
                        w = Value::String(wanted.to_string())
                    ))
                    .await?;
                match chosen.as_str() {
                    Some("ok") => {}
                    Some(other) => return Err(format!("Control {n}: {other}.")),
                    None => return Err("The page could not be read.".into()),
                }
            }
            "press" => {
                let key = value.ok_or(
                    "`press` needs a key in `value`: Enter, Tab, Escape, ArrowDown, ArrowUp, Backspace or Space.",
                )?;
                let (name, code, vk, text) = match key {
                    "Enter" => ("Enter", "Enter", 13, Some("\r")),
                    "Tab" => ("Tab", "Tab", 9, None),
                    "Escape" => ("Escape", "Escape", 27, None),
                    "ArrowDown" => ("ArrowDown", "ArrowDown", 40, None),
                    "ArrowUp" => ("ArrowUp", "ArrowUp", 38, None),
                    "Backspace" => ("Backspace", "Backspace", 8, None),
                    "Space" => (" ", "Space", 32, Some(" ")),
                    _ => return Err(
                        "The keys that can be pressed are Enter, Tab, Escape, ArrowDown, ArrowUp, Backspace and Space."
                            .into(),
                    ),
                };
                for kind in ["keyDown", "keyUp"] {
                    let mut event = json!({"type": kind, "key": name, "code": code, "windowsVirtualKeyCode": vk});
                    if let (Some(text), "keyDown") = (text, kind) {
                        event["text"] = json!(text);
                    }
                    self.cdp.send("Input.dispatchKeyEvent", event, on).await.map_err(said)?;
                }
            }
            other => {
                return Err(format!("`{other}` is not an action: use click, type, select, check or press."));
            }
        }
        // What the action started (a request, a navigation) is waited for, so the next look sees its result.
        tokio::time::sleep(Duration::from_millis(150)).await;
        self.settle().await;
        Ok(())
    }

    /// End the browser and what it started.
    pub async fn close(&mut self) {
        let _ = tokio::time::timeout(Duration::from_secs(2), self.cdp.send("Browser.close", json!({}), None)).await;
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            ranzip_sandbox::exec::terminate_group(pid);
            if tokio::time::timeout(ranzip_sandbox::exec::TERMINATE_GRACE, self.child.wait()).await.is_err() {
                ranzip_sandbox::exec::kill_group(pid);
            }
            ranzip_sandbox::exec::kill_group(pid);
        }
        let _ = self.child.start_kill();
        let _ = tokio::time::timeout(Duration::from_secs(3), self.child.wait()).await;
        self.pid = None;
    }
}

impl Drop for Browser {
    fn drop(&mut self) {
        #[cfg(unix)]
        if let Some(pid) = self.pid {
            ranzip_sandbox::exec::kill_group(pid);
        }
        let _ = self.child.start_kill();
    }
}

/// Keep the end of what the browser prints (at most 4 KB), so that when it does not start there is a reason to give.
async fn drain<R: tokio::io::AsyncRead + Unpin>(mut from: R, keep: Arc<Mutex<String>>) {
    use tokio::io::AsyncReadExt;
    let mut chunk = [0u8; 4096];
    while let Ok(n) = from.read(&mut chunk).await {
        if n == 0 {
            break;
        }
        let mut text = keep.lock();
        text.push_str(&String::from_utf8_lossy(&chunk[..n]));
        if text.len() > 4096 {
            let mut cut = text.len() - 4096;
            while !text.is_char_boundary(cut) {
                cut += 1;
            }
            text.drain(..cut);
        }
    }
}

/// Where the browser of a work keeps its own files, inside the work's own state folder.
pub fn browser_dir(state: &Path) -> PathBuf {
    state.join("browser")
}

#[cfg(test)]
mod tests {
    use super::*;

    const ORIGIN: &str = "http://127.0.0.1:4173";

    #[test]
    fn only_the_applications_own_address_and_data_urls_get_through() {
        for ok in [
            "http://127.0.0.1:4173/",
            "http://127.0.0.1:4173/tickets?x=1",
            "http://127.0.0.1:4173",
            "http://127.0.0.1:4173#top",
            "data:image/png;base64,AAAA",
            "blob:http://127.0.0.1:4173/uuid",
            "about:blank",
        ] {
            assert!(allowed_request(ORIGIN, ok), "{ok}");
        }
        for refused in [
            "http://127.0.0.1:4174/",
            "http://127.0.0.1:41730/",
            "http://127.0.0.1:4173.evil.example/",
            "http://127.0.0.1:4173@evil.example/",
            "http://localhost:4173/",
            "https://example.com/",
            "http://[::1]:4173/",
            "ftp://127.0.0.1:4173/",
            "file:///etc/passwd",
            "chrome://settings",
            "view-source:http://127.0.0.1:4173/",
            "javascript:alert(1)",
            "ws://127.0.0.1:4173/socket",
        ] {
            assert!(!allowed_request(ORIGIN, refused), "{refused}");
        }
    }

    #[test]
    fn a_page_is_a_path_of_the_application_and_nothing_that_names_another_place() {
        assert_eq!(app_url(ORIGIN, "/tickets?id=3#a").unwrap(), "http://127.0.0.1:4173/tickets?id=3#a");
        for bad in [
            "tickets",
            "//evil.example/x",
            "http://evil.example/",
            "/a b",
            "/a\\b",
            "/a\nb",
            "/é",
            "",
            "javascript:alert(1)",
        ] {
            assert!(app_url(ORIGIN, bad).is_err(), "{bad:?}");
        }
        assert!(app_url(ORIGIN, &format!("/{}", "a".repeat(600))).is_err());
    }

    #[test]
    fn a_failed_request_to_the_application_is_a_problem_and_the_icon_and_outside_requests_are_not() {
        let state = Mutex::new(Observed::default());
        let (writer, _unused) = mpsc::unbounded_channel::<Vec<u8>>();
        let _ = writer;
        let ev = |method: &str, params: Value| Event { session: Some("s".into()), method: method.into(), params };
        let notify = Notify::new();
        // The observer needs a client only to answer a paused request; these events are not that.
        let (_, rx) = tokio::io::duplex(8);
        let (tx2, _) = tokio::io::duplex(8);
        let rt = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        rt.block_on(async {
            let (cdp, _events) = Cdp::connect(rx, tx2);
            for event in [
                ev("Network.responseReceived", json!({"response": {"url": "http://127.0.0.1:4173/api/tickets", "status": 500}})),
                ev("Network.responseReceived", json!({"response": {"url": "http://127.0.0.1:4173/favicon.ico", "status": 404}})),
                ev("Network.responseReceived", json!({"response": {"url": "https://fonts.example/x.css", "status": 404}})),
                ev("Network.responseReceived", json!({"response": {"url": "http://127.0.0.1:4173/ok", "status": 200}})),
                ev("Runtime.exceptionThrown", json!({"exceptionDetails": {"text": "Uncaught", "exception": {"description": "TypeError: x is undefined\n at app.js:3"}}})),
                ev("Runtime.consoleAPICalled", json!({"type": "error", "args": [{"type": "string", "value": "load failed"}]})),
                ev("Runtime.consoleAPICalled", json!({"type": "log", "args": [{"type": "string", "value": "fine"}]})),
            ] {
                observe(&event, ORIGIN, &state, &cdp, "s", &notify);
            }
        });
        let problems = state.lock().problems.clone();
        assert_eq!(
            problems,
            vec![
                "/api/tickets returned 500".to_string(),
                "Uncaught exception: TypeError: x is undefined at app.js:3".to_string(),
                "console.error: load failed".to_string()
            ]
        );
    }
}
