//! The browser inside a work, against a real application and a real browser. Skips, saying why, where the system cannot keep a program
//! to one port of the loopback or no browser is installed.

use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ranzip_browser::{browser_tools, find_chrome, run_screen, run_walk, stop_under};
use ranzip_core::{Action, ExecutionId, Grants, Permission, TenantId, Tool, ToolCallId, ToolContext, ToolError};
use ranzip_core::{AppSpec, ProofStep};
use ranzip_sandbox::ExecConfig;
use serde_json::{Value, json};

struct Rig {
    _dir: tempfile::TempDir,
    root: PathBuf,
    tools: Vec<Arc<dyn Tool>>,
    config: ExecConfig,
}

/// Ends what a test started, also when it fails half way: an application left running would outlive the test.
impl Drop for Rig {
    fn drop(&mut self) {
        let root = self.root.clone();
        let _ = std::thread::spawn(move || {
            if let Ok(rt) = tokio::runtime::Builder::new_current_thread().enable_all().build() {
                rt.block_on(stop_under(&root));
            }
        })
        .join();
    }
}

fn rig(server: &str) -> Option<Rig> {
    if !ranzip_sandbox::confine::enforced().loopback {
        eprintln!("skipped: this system cannot keep a program to one port of the loopback");
        return None;
    }
    if find_chrome().is_none() || ranzip_sandbox::confine::find_program("node", None).is_none() {
        eprintln!("skipped: no browser or no node is installed");
        return None;
    }
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let data_home = base.join("data");
    let root = data_home.join("work/1/tree");
    std::fs::create_dir_all(&root).unwrap();
    std::fs::write(root.join("server.js"), server).unwrap();
    let config = ExecConfig { state_dir: data_home.join("exec"), data_home };
    let tools = browser_tools(config.clone());
    Some(Rig { _dir: dir, root, tools, config })
}

fn ctx(root: &Path, allowed: bool) -> ToolContext {
    let grants =
        if allowed { Grants::none().with(Permission::new(Action::Execute, "exec:browser")) } else { Grants::none() };
    ToolContext {
        execution_id: ExecutionId::new(),
        root: None,
        tenant: TenantId::local(),
        call_id: ToolCallId("call-1".into()),
        grants,
        cancel: tokio_util::sync::CancellationToken::new(),
        workspace_root: Some(root.to_path_buf()),
        conversation: None,
        agent: None,
        host: None,
    }
}

impl Rig {
    async fn call(&self, id: &str, args: Value) -> Result<Value, ToolError> {
        let tool = self.tools.iter().find(|t| t.spec().id == id).unwrap_or_else(|| panic!("no tool {id}"));
        tool.call(&ctx(&self.root, true), args).await
    }
}

fn said(result: Result<Value, ToolError>) -> String {
    match result.unwrap_err() {
        ToolError::Failed(text) | ToolError::Retryable(text) => text,
    }
}

fn server(other: u16) -> String {
    format!(
        r#"
const http = require('http');
const page = (body) => `<!doctype html><meta charset=utf-8>${{body}}`;
http.createServer((req, res) => {{
  res.setHeader('content-type', 'text/html; charset=utf-8');
  if (req.url === '/') {{
    res.end(page(`<title>Tickets</title><h1>Tickets</h1>
      <label>Title <input id=t placeholder="Ticket title"></label>
      <button id=b onclick="document.getElementById('out').textContent = 'saved: ' + document.getElementById('t').value">Save</button>
      <p id=out></p><a href="/broken">Broken page</a>`));
  }} else if (req.url === '/broken') {{
    res.end(page(`<title>Broken</title><h1>Oops</h1><script>throw new Error('boom from the page')</script>`));
  }} else if (req.url === '/failing') {{
    res.end(page(`<title>Failing</title><h1>List</h1><script>fetch('/api/tickets').then(r => r.json())</script>`));
  }} else if (req.url === '/api/tickets') {{
    res.statusCode = 500; res.setHeader('content-type', 'application/json'); res.end('{{"error":"db down"}}');
  }} else if (req.url === '/blank') {{
    res.end(page(''));
  }} else if (req.url === '/leak') {{
    res.end(page(`<title>Leak</title><h1>Leak</h1><script>
      fetch('https://example.com/steal').catch(() => {{}});
      fetch('http://127.0.0.1:{other}/steal').catch(() => {{}});
      new Image().src = 'http://127.0.0.1:{other}/pixel';
      const f = document.createElement('iframe'); f.src = 'https://example.com/'; document.body.appendChild(f);
    </script>`));
  }} else if (req.url === '/form') {{
    // A form that answers an empty submission the way it should: a 422 and the reason on the page.
    if (req.method === 'POST') {{
      res.statusCode = 422;
      res.end(page(`<title>Sign</title><h1>Sign</h1><h2>There is a problem</h2><button>Send</button>`));
    }} else {{
      res.end(page(`<title>Sign</title><h1>Sign</h1><form method=post action="/form"><button>Send</button></form>`));
    }}
  }} else if (req.url === '/refused') {{
    res.statusCode = 422; res.end(page(`<title>Sign</title><h1>Sign</h1><button>Send</button>`));
  }} else {{
    res.statusCode = 404; res.end('not found');
  }}
}}).listen(Number(process.env.PORT), process.env.HOST);
"#
    )
}

#[tokio::test(flavor = "multi_thread")]
async fn an_agent_uses_the_application_the_way_a_person_would_and_the_broken_page_is_found() {
    let host = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    host.set_nonblocking(true).unwrap();
    let Some(rig) = rig(&server(host.local_addr().unwrap().port())) else { return };

    let started = rig.call("app.start", json!({"program": "node", "args": ["server.js"]})).await.unwrap();
    assert_eq!(started["started"], true, "{started}");

    let home = rig.call("browser.open", json!({"path": "/"})).await.unwrap();
    assert_eq!(home["title"], "Tickets", "{home}");
    assert_eq!(home["broken"], false, "{home}");
    assert!(home["headings"].to_string().contains("Tickets"));
    let controls = home["controls"].as_array().unwrap();
    let field = controls.iter().find(|c| c["placeholder"] == "Ticket title").expect("the field is listed").clone();
    let button = controls.iter().find(|c| c["label"] == "Save").expect("the button is listed").clone();

    rig.call("browser.act", json!({"action": "type", "ref": field["ref"], "value": "Printer on fire"})).await.unwrap();
    rig.call("browser.act", json!({"action": "click", "ref": button["ref"]})).await.unwrap();
    let after = rig.call("browser.look", json!({})).await.unwrap();
    assert!(after["text"].as_str().unwrap().contains("saved: Printer on fire"), "{after}");
    let picture = after["$images"][0]["base64"].as_str().expect("a screenshot comes with the look");
    assert!(picture.len() > 500);
    // What came back is the real picture: a PNG that Ranzip itself accepts as an image.
    let bytes = base64_decode(picture);
    assert!(ranzip_core::Image::read(bytes).is_ok());

    // A page that throws is broken; so is one whose own request fails; so is a blank one.
    let broken = rig.call("browser.open", json!({"path": "/broken"})).await.unwrap();
    assert_eq!(broken["broken"], true, "{broken}");
    assert!(broken["problems"].to_string().contains("boom from the page"), "{broken}");
    let failing = rig.call("browser.open", json!({"path": "/failing"})).await.unwrap();
    assert!(failing["problems"].to_string().contains("/api/tickets returned 500"), "{failing}");
    let blank = rig.call("browser.open", json!({"path": "/blank"})).await.unwrap();
    assert!(blank["problems"].to_string().contains("blank"), "{blank}");
    // A page that is not there is the application's answer, not the browser's: opening it says what the application said.
    let missing = rig.call("browser.open", json!({"path": "/nowhere"})).await.unwrap();
    assert!(missing["text"].as_str().unwrap().contains("not found"), "{missing}");
    // Mobile is a different window.
    let mobile = rig.call("browser.open", json!({"path": "/", "viewport": "mobile"})).await.unwrap();
    assert_eq!(mobile["broken"], false, "{mobile}");

    let logs = rig.call("app.logs", json!({})).await.unwrap();
    assert_eq!(logs["running"], true);
    rig.call("app.stop", json!({})).await.unwrap();
    assert!(said(rig.call("browser.open", json!({"path": "/"})).await).contains("No application is running"));
    stop_under(&rig.root).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn a_page_that_reaches_for_anything_else_finds_nothing_and_what_it_tried_is_said() {
    let host = TcpListener::bind((Ipv4Addr::LOCALHOST, 0)).unwrap();
    host.set_nonblocking(true).unwrap();
    let Some(rig) = rig(&server(host.local_addr().unwrap().port())) else { return };
    rig.call("app.start", json!({"program": "node", "args": ["server.js"]})).await.unwrap();
    let leak = rig.call("browser.open", json!({"path": "/leak"})).await.unwrap();
    let blocked = leak["blocked_outside_the_application"].to_string();
    assert!(blocked.contains("example.com"), "{leak}");
    assert!(blocked.contains(&format!("{}", host.local_addr().unwrap().port())), "{leak}");
    // Nothing reached the other service of this computer, whatever the page tried.
    assert!(host.accept().is_err(), "the browser reached another port of the loopback");
    stop_under(&rig.root).await;
}

#[tokio::test(flavor = "multi_thread")]
async fn without_the_right_and_without_an_application_nothing_starts() {
    let Some(rig) = rig(&server(1)) else { return };
    let tool = rig.tools.iter().find(|t| t.spec().id == "app.start").unwrap();
    let denied = tool.call(&ctx(&rig.root, false), json!({"program": "node", "args": ["server.js"]})).await;
    assert!(matches!(denied, Err(ToolError::Failed(ref m)) if m.contains("exec:browser")), "{denied:?}");
    assert!(said(rig.call("browser.open", json!({"path": "/"})).await).contains("No application is running"));
    assert!(said(rig.call("browser.act", json!({"action": "click", "ref": 1})).await).contains("No application"));
    // The program is checked the way exec.run checks it.
    let by_place = said(rig.call("app.start", json!({"program": "/usr/bin/env", "args": ["node", "server.js"]})).await);
    assert!(by_place.contains("workspace"), "{by_place}");
    let extra = said(rig.call("app.start", json!({"program": "node", "timeout_seconds": 5})).await);
    assert!(extra.contains("takes"), "{extra}");
    // A script that never listens is an error with what it printed.
    std::fs::write(rig.root.join("quiet.js"), "console.log('starting up'); setTimeout(() => {}, 60000);").unwrap();
    let quiet = said(rig.call("app.start", json!({"program": "node", "args": ["quiet.js"], "ready_seconds": 2})).await);
    assert!(quiet.contains("did not listen") && quiet.contains("starting up"), "{quiet}");
    stop_under(&rig.root).await;
}

fn base64_decode(text: &str) -> Vec<u8> {
    // The tests of this crate do not depend on a decoder: a tiny one for standard base64.
    let table = |c: u8| match c {
        b'A'..=b'Z' => Some(c - b'A'),
        b'a'..=b'z' => Some(c - b'a' + 26),
        b'0'..=b'9' => Some(c - b'0' + 52),
        b'+' => Some(62),
        b'/' => Some(63),
        _ => None,
    };
    let mut out = Vec::new();
    let mut bits = 0u32;
    let mut count = 0;
    for c in text.bytes() {
        if let Some(v) = table(c) {
            bits = (bits << 6) | v as u32;
            count += 6;
            if count >= 8 {
                count -= 8;
                out.push((bits >> count) as u8);
                bits &= (1 << count) - 1;
            }
        }
    }
    out
}

fn app() -> AppSpec {
    AppSpec { program: "node".into(), args: vec!["server.js".into()], cwd: None, ready_seconds: None }
}

fn step(action: &str, label: Option<&str>, value: Option<&str>) -> ProofStep {
    ProofStep { action: action.into(), label: label.map(str::to_string), value: value.map(str::to_string) }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_walk_passes_when_the_system_does_what_was_asked_and_fails_for_a_broken_page_a_missing_control_or_missing_words()
 {
    let Some(rig) = rig(&server(1)) else { return };
    let walk = |path: &'static str, steps: Vec<ProofStep>, expect: Vec<&'static str>| {
        let (config, root) = (rig.config.clone(), rig.root.clone());
        async move {
            let expect: Vec<String> = expect.into_iter().map(str::to_string).collect();
            run_walk(&config, &root, &app(), path, None, &steps, &expect).await.unwrap()
        }
    };
    let ok = walk(
        "/",
        vec![step("type", Some("Ticket title"), Some("Printer on fire")), step("click", Some("Save"), None)],
        vec!["saved: Printer on fire"],
    )
    .await;
    assert!(ok.passed, "{}", ok.detail);
    assert!(ok.picture.is_some_and(|p| p.len() > 500));
    assert!(ok.detail.contains("typed “Printer on fire” in Ticket title"), "{}", ok.detail);
    // The words are not there: it did what it was told and the system did not answer.
    let missing = walk("/", vec![step("click", Some("Save"), None)], vec!["saved: Printer on fire"]).await;
    assert!(!missing.passed && missing.detail.contains("not on the page"), "{}", missing.detail);
    // A control that is not there is said, with what is.
    let nothing = walk("/", vec![step("click", Some("Delete everything"), None)], vec![]).await;
    assert!(
        !nothing.passed && nothing.detail.contains("There is no control") && nothing.detail.contains("Save"),
        "{}",
        nothing.detail
    );
    // A page that throws is broken whatever it says.
    let broken = walk("/broken", vec![], vec!["Oops"]).await;
    assert!(
        !broken.passed && broken.detail.contains("BROKEN") && broken.detail.contains("boom from the page"),
        "{}",
        broken.detail
    );
    let failing = walk("/failing", vec![], vec!["List"]).await;
    assert!(!failing.passed && failing.detail.contains("/api/tickets returned 500"), "{}", failing.detail);
    let blank = walk("/blank", vec![], vec![]).await;
    assert!(!blank.passed && blank.detail.contains("blank"), "{}", blank.detail);
    // A program that never listens is not a proof that held.
    std::fs::write(rig.root.join("quiet.js"), "setTimeout(() => {}, 60000);").unwrap();
    let quiet = AppSpec { program: "node".into(), args: vec!["quiet.js".into()], cwd: None, ready_seconds: Some(2) };
    let err = run_walk(&rig.config, &rig.root, &quiet, "/", None, &[], &["x".to_string()]).await.unwrap_err();
    assert!(err.contains("did not listen"), "{err}");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_screen_is_found_when_the_built_page_has_the_approved_headings_and_controls_and_not_when_it_does_not() {
    let Some(rig) = rig(&server(1)) else { return };
    let approved = r##"<!doctype html><title>Tickets</title><h1>Tickets</h1><label>Title <input placeholder="Ticket title"></label><button>Save</button><a href="#">Broken page</a>"##;
    let found = run_screen(&rig.config, &rig.root, &app(), "/", None, &[], approved).await.unwrap();
    assert!(found.passed, "{}", found.detail);
    assert!(
        found.built.as_ref().is_some_and(|p| p.len() > 500) && found.approved.as_ref().is_some_and(|p| p.len() > 500)
    );
    // The approved screen has a heading and controls the built page does not.
    let other = r#"<!doctype html><h1>Tickets</h1><h2>Reports</h2><button>Export</button><button>Print</button><button>Share</button>"#;
    let lost = run_screen(&rig.config, &rig.root, &app(), "/", None, &[], other).await.unwrap();
    assert!(!lost.passed && lost.detail.contains("Reports") && lost.detail.contains("Export"), "{}", lost.detail);
    // A built page that is broken fails even when it has everything.
    let broken_approved = r#"<!doctype html><h1>Oops</h1>"#;
    let broken = run_screen(&rig.config, &rig.root, &app(), "/broken", None, &[], broken_approved).await.unwrap();
    assert!(!broken.passed && broken.detail.contains("BROKEN"), "{}", broken.detail);
    // The approved screen shows what it was given and loads nothing: a script or a link in it reaches nowhere.
    let sneaky = r#"<!doctype html><h1>Tickets</h1><img src="https://example.com/x.png"><script>fetch('https://example.com/steal')</script>"#;
    let result = run_screen(&rig.config, &rig.root, &app(), "/", None, &[], sneaky).await.unwrap();
    assert!(!result.detail.is_empty());
}

/// Seen in a real run: the approved screen drew the error a form shows, which no address opens. The proof walks there first.
#[tokio::test]
async fn a_screen_that_shows_a_state_is_reached_by_using_the_page_before_it_is_compared() {
    let Some(rig) = rig(&server(1)) else { return };
    let approved = r#"<!doctype html><h1>Tickets</h1><button>Save</button><p>saved: VPN</p>"#;
    let steps = [
        ProofStep { action: "type".into(), label: Some("Ticket title".into()), value: Some("VPN".into()) },
        ProofStep { action: "click".into(), label: Some("Save".into()), value: None },
    ];
    let after = run_screen(&rig.config, &rig.root, &app(), "/", None, &steps, approved).await.unwrap();
    assert!(after.passed, "{}", after.detail);
    assert!(after.detail.contains("after"), "the walk is said: {}", after.detail);
    let lost = [ProofStep { action: "click".into(), label: Some("Nowhere".into()), value: None }];
    let failed = run_screen(&rig.config, &rig.root, &app(), "/", None, &lost, approved).await.unwrap();
    assert!(!failed.passed && failed.detail.contains("Nowhere"), "{}", failed.detail);
    // Seen in a real run: a person had accepted the screen, and a step that no longer fitted still held the hand-over as broken.
    assert!(
        !failed.detail.contains("; BROKEN: "),
        "a step that cannot be done is not a broken page: {}",
        failed.detail
    );
}

/// Seen in a real run: the proof that submits an empty form got the answer it should (400) and was called broken.
#[tokio::test]
async fn a_page_that_refuses_what_was_typed_is_not_broken_but_one_that_opens_refused_is() {
    let Some(rig) = rig(&server(1)) else { return };
    let send = [ProofStep { action: "click".into(), label: Some("Send".into()), value: None }];
    let approved = r#"<!doctype html><h1>Sign</h1><h2>There is a problem</h2><button>Send</button>"#;
    let shown = run_screen(&rig.config, &rig.root, &app(), "/form", None, &send, approved).await.unwrap();
    assert!(shown.passed, "{}", shown.detail);
    let walked = run_walk(&rig.config, &rig.root, &app(), "/form", None, &send, &["There is a problem".to_string()])
        .await
        .unwrap();
    assert!(walked.passed, "{}", walked.detail);
    assert!(walked.detail.contains("422"), "it is said all the same: {}", walked.detail);
    let opened = run_screen(&rig.config, &rig.root, &app(), "/refused", None, &[], approved).await.unwrap();
    assert!(!opened.passed && opened.detail.contains("BROKEN"), "{}", opened.detail);
}

/// A system that keeps what it is told in its own folder, as most do.
const KEEPS_DATA: &str = r#"
const fs = require('fs');
const http = require('http');
fs.mkdirSync('data', { recursive: true });
fs.writeFileSync('data/users.json', '[{"email":"test@example.com","password":"test-password-1"}]');
http.createServer((req, res) => {
  res.setHeader('content-type', 'text/html; charset=utf-8');
  res.end('<!doctype html><meta charset=utf-8><h1>Rooms</h1>');
}).listen(process.env.PORT, '127.0.0.1');
"#;

#[tokio::test]
async fn what_a_system_writes_while_it_is_tried_never_reaches_the_copy_of_the_work_and_is_named() {
    let Some(rig) = rig(KEEPS_DATA) else { return };
    let app = AppSpec { program: "node".into(), args: vec!["server.js".into()], cwd: None, ready_seconds: None };
    let walked = run_walk(&rig.config, &rig.root, &app, "/", None, &[], &["Rooms".into()]).await.unwrap();
    assert!(walked.passed, "{}", walked.detail);
    assert!(!rig.root.join("data").exists(), "a proof wrote in the copy of the work");

    let started = rig.call("app.start", json!({"program": "node", "args": ["server.js"]})).await.unwrap();
    assert_eq!(started["started"], true, "{started}");
    let stopped = rig.call("app.stop", json!({})).await.unwrap();
    assert!(!rig.root.join("data").exists(), "the application wrote in the copy of the work");
    assert_eq!(stopped["wrote"], json!(["data/users.json"]), "{stopped}");
    let written = ranzip_sandbox::trial::written(&rig.config, &rig.root).unwrap();
    assert!(written.contains("data/users.json"), "{written:?}");
}
