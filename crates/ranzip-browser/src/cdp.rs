//! A small client of the Chrome DevTools Protocol over the pipes of `--remote-debugging-pipe`.
//!
//! Chrome reads commands on file descriptor 3 and writes answers and events on 4, each message a JSON text ended by a NUL byte. Nothing
//! listens on a port: the only way to drive the browser is the pair of pipes Ranzip made, so no program of the computer, and no page, can
//! reach it. Commands are matched to their answers by number; events go to one receiver.

use std::collections::HashMap;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::Duration;

use parking_lot::Mutex;
use serde_json::{Value, json};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::sync::{mpsc, oneshot};

/// The longest message taken from the browser. A larger one is a page doing something it should not; the connection is ended.
pub const MAX_MESSAGE: usize = 32 * 1024 * 1024;
/// How long a command is waited for.
pub const COMMAND_TIMEOUT: Duration = Duration::from_secs(30);

/// What went wrong with a command.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CdpError(pub String);

impl std::fmt::Display for CdpError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for CdpError {}

/// An event the browser sent.
#[derive(Clone, Debug)]
pub struct Event {
    /// The session it belongs to, when it is one of a page.
    pub session: Option<String>,
    /// Its name, such as `Fetch.requestPaused`.
    pub method: String,
    /// Its parameters.
    pub params: Value,
}

type Pending = Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value, CdpError>>>>>;

/// A connection to a browser.
#[derive(Clone)]
pub struct Cdp {
    writer: mpsc::UnboundedSender<Vec<u8>>,
    pending: Pending,
    next: Arc<AtomicU64>,
    closed: Arc<AtomicBool>,
}

impl Cdp {
    /// Talk to a browser over `to` (what it reads) and `from` (what it writes). Returns the client and the stream of events. The tasks end
    /// when the browser closes its end.
    pub fn connect<R, W>(from: R, to: W) -> (Cdp, mpsc::UnboundedReceiver<Event>)
    where
        R: AsyncRead + Unpin + Send + 'static,
        W: AsyncWrite + Unpin + Send + 'static,
    {
        let pending: Pending = Arc::new(Mutex::new(HashMap::new()));
        let (events_tx, events_rx) = mpsc::unbounded_channel();
        let (writer, mut outgoing) = mpsc::unbounded_channel::<Vec<u8>>();
        tokio::spawn(async move {
            let mut to = to;
            while let Some(message) = outgoing.recv().await {
                if to.write_all(&message).await.is_err() || to.flush().await.is_err() {
                    break;
                }
            }
        });
        let waiting = pending.clone();
        let closed = Arc::new(AtomicBool::new(false));
        let gone = closed.clone();
        tokio::spawn(async move {
            read_messages(from, waiting.clone(), events_tx).await;
            // The browser is gone: nobody will answer what is still asked, or what is asked from now on.
            gone.store(true, Ordering::SeqCst);
            for (_, ask) in waiting.lock().drain() {
                let _ = ask.send(Err(CdpError("the browser closed".into())));
            }
        });
        (Cdp { writer, pending, next: Arc::new(AtomicU64::new(1)), closed }, events_rx)
    }

    /// Send a command and wait for its answer.
    pub async fn send(&self, method: &str, params: Value, session: Option<&str>) -> Result<Value, CdpError> {
        if self.closed.load(Ordering::SeqCst) {
            return Err(CdpError("the browser closed".into()));
        }
        let id = self.next.fetch_add(1, Ordering::Relaxed);
        let (tx, rx) = oneshot::channel();
        self.pending.lock().insert(id, tx);
        // The reader may have ended between the check and the insert: nobody would ever answer this one.
        if self.closed.load(Ordering::SeqCst) {
            self.pending.lock().remove(&id);
            return Err(CdpError("the browser closed".into()));
        }
        let mut message = json!({"id": id, "method": method, "params": params});
        if let Some(session) = session {
            message["sessionId"] = json!(session);
        }
        let mut bytes = serde_json::to_vec(&message).map_err(|e| CdpError(e.to_string()))?;
        bytes.push(0);
        if self.writer.send(bytes).is_err() {
            self.pending.lock().remove(&id);
            return Err(CdpError("the browser closed".into()));
        }
        match tokio::time::timeout(COMMAND_TIMEOUT, rx).await {
            Ok(Ok(answer)) => answer,
            Ok(Err(_)) => Err(CdpError("the browser closed".into())),
            Err(_) => {
                self.pending.lock().remove(&id);
                Err(CdpError(format!("the browser did not answer {method} in {} seconds", COMMAND_TIMEOUT.as_secs())))
            }
        }
    }
}

/// Read NUL-separated messages until the stream ends, resolving answers and passing events on.
async fn read_messages<R: AsyncRead + Unpin>(mut from: R, pending: Pending, events: mpsc::UnboundedSender<Event>) {
    let mut buffer: Vec<u8> = Vec::new();
    let mut chunk = vec![0u8; 64 * 1024];
    loop {
        let n = match from.read(&mut chunk).await {
            Ok(0) | Err(_) => return,
            Ok(n) => n,
        };
        buffer.extend_from_slice(&chunk[..n]);
        while let Some(end) = buffer.iter().position(|b| *b == 0) {
            let message: Vec<u8> = buffer.drain(..=end).collect();
            handle(&message[..message.len() - 1], &pending, &events);
        }
        if buffer.len() > MAX_MESSAGE {
            return;
        }
    }
}

fn handle(bytes: &[u8], pending: &Pending, events: &mpsc::UnboundedSender<Event>) {
    let Ok(value) = serde_json::from_slice::<Value>(bytes) else { return };
    if let Some(id) = value.get("id").and_then(Value::as_u64) {
        if let Some(ask) = pending.lock().remove(&id) {
            let answer = match value.get("error") {
                Some(error) => Err(CdpError(
                    error
                        .get("message")
                        .and_then(Value::as_str)
                        .unwrap_or("the browser refused the command")
                        .to_string(),
                )),
                None => Ok(value.get("result").cloned().unwrap_or(Value::Null)),
            };
            let _ = ask.send(answer);
        }
    } else if let Some(method) = value.get("method").and_then(Value::as_str) {
        let _ = events.send(Event {
            session: value.get("sessionId").and_then(Value::as_str).map(str::to_string),
            method: method.to_string(),
            params: value.get("params").cloned().unwrap_or(Value::Null),
        });
    }
}

#[cfg(test)]
mod tests {
    use tokio::io::duplex;

    use super::*;

    /// A browser that answers `Browser.getVersion`, fails `Nope.nope` and sends an event after each command.
    async fn fake_browser(mut commands: tokio::io::DuplexStream, mut answers: tokio::io::DuplexStream) {
        let mut buffer = Vec::new();
        let mut chunk = [0u8; 4096];
        loop {
            let Ok(n) = commands.read(&mut chunk).await else { return };
            if n == 0 {
                return;
            }
            buffer.extend_from_slice(&chunk[..n]);
            while let Some(end) = buffer.iter().position(|b| *b == 0) {
                let message: Vec<u8> = buffer.drain(..=end).collect();
                let value: Value = serde_json::from_slice(&message[..message.len() - 1]).unwrap();
                let id = value["id"].as_u64().unwrap();
                let reply = match value["method"].as_str().unwrap() {
                    "Nope.nope" => json!({"id": id, "error": {"code": -32601, "message": "'Nope.nope' wasn't found"}}),
                    _ => json!({"id": id, "result": {"product": "Chrome", "seen_session": value.get("sessionId")}}),
                };
                let event = json!({"method": "Page.loadEventFired", "params": {"timestamp": 1}, "sessionId": "s1"});
                for message in [event, reply] {
                    let mut bytes = serde_json::to_vec(&message).unwrap();
                    bytes.push(0);
                    answers.write_all(&bytes).await.unwrap();
                }
            }
        }
    }

    #[tokio::test]
    async fn commands_are_matched_to_their_answers_and_events_come_apart() {
        let (to_browser, browser_reads) = duplex(64 * 1024);
        let (browser_writes, from_browser) = duplex(64 * 1024);
        tokio::spawn(fake_browser(browser_reads, browser_writes));
        let (cdp, mut events) = Cdp::connect(from_browser, to_browser);
        let (a, b) = tokio::join!(
            cdp.send("Browser.getVersion", json!({}), None),
            cdp.send("Browser.getVersion", json!({}), Some("page-1"))
        );
        assert_eq!(a.unwrap()["product"], "Chrome");
        assert_eq!(b.unwrap()["seen_session"], "page-1");
        let error = cdp.send("Nope.nope", json!({}), None).await.unwrap_err();
        assert!(error.0.contains("wasn't found"), "{error}");
        let event = events.recv().await.unwrap();
        assert_eq!((event.method.as_str(), event.session.as_deref()), ("Page.loadEventFired", Some("s1")));
    }

    #[tokio::test]
    async fn a_browser_that_closes_fails_what_is_asked_and_what_comes_after() {
        let (to_browser, browser_reads) = duplex(1024);
        let (browser_writes, from_browser) = duplex(1024);
        let (cdp, _events) = Cdp::connect(from_browser, to_browser);
        let waiting = tokio::spawn({
            let cdp = cdp.clone();
            async move { cdp.send("Browser.getVersion", json!({}), None).await }
        });
        tokio::time::sleep(Duration::from_millis(50)).await;
        drop((browser_reads, browser_writes));
        assert_eq!(waiting.await.unwrap().unwrap_err().0, "the browser closed");
        assert_eq!(cdp.send("Browser.getVersion", json!({}), None).await.unwrap_err().0, "the browser closed");
    }

    #[tokio::test]
    async fn garbage_and_unknown_answers_are_ignored() {
        let (to_browser, _browser_reads) = duplex(1024);
        let (mut browser_writes, from_browser) = duplex(1024);
        let (cdp, mut events) = Cdp::connect(from_browser, to_browser);
        browser_writes.write_all(b"not json\0{\"id\": 999, \"result\": {}}\0{\"method\": \"X.y\"}\0").await.unwrap();
        let event = events.recv().await.unwrap();
        assert_eq!(event.method, "X.y");
        drop(cdp);
    }
}
