//! The browser inside a work, against a real application and a real browser. Skips, saying why, where the system cannot keep a program
//! to one port of the loopback or no browser is installed.

use std::net::{Ipv4Addr, TcpListener};
use std::path::{Path, PathBuf};
use std::sync::Arc;

use ranzip_browser::{browser_tools, find_chrome, stop_under};
use ranzip_core::{Action, ExecutionId, Grants, Permission, TenantId, Tool, ToolCallId, ToolContext, ToolError};
use ranzip_sandbox::ExecConfig;
use serde_json::{Value, json};

struct Rig {
    _dir: tempfile::TempDir,
    root: PathBuf,
    tools: Vec<Arc<dyn Tool>>,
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
    let tools = browser_tools(ExecConfig { state_dir: data_home.join("exec"), data_home });
    Some(Rig { _dir: dir, root, tools })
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
