//! The Claude Code that is installed on this computer, as a provider (ADR-0078).
//!
//! Ranzip runs the program the person approved, as a child process: in an empty folder of its own, with its own tools, plugins,
//! skills, MCP servers and settings switched off, with a minimal environment (no keys of Ranzip's are passed on), a timeout and
//! caps on what it prints. It answers in **text**: it has no tools of Ranzip's, so it is offered only to work that needs none
//! (a conversation, a summary, a judgement). The sign-in is the person's own, kept by Claude Code; Ranzip never reads it, and
//! the cost is the subscription's, so no price is known and a limit on cost refuses this model.

use std::path::Path;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ranzip_core::{
    Effort, FinishReason, ModelError, ModelErrorKind, ModelGateway, ModelProfile, ModelRequest, ModelResponse, NoSink,
    Role, TextSink, Usage,
};
use serde_json::Value;
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio_util::sync::CancellationToken;

use crate::adapter::Discover;
use crate::catalog::{Catalog, Latency, ModelInfo};

/// The longest a call may take.
const TOTAL_TIMEOUT: Duration = Duration::from_secs(600);
/// How long the program may be silent.
const IDLE_TIMEOUT: Duration = Duration::from_secs(180);
/// The longest line of its output that is read.
const MAX_LINE: usize = 1024 * 1024;
/// The most of its output that is read.
const MAX_OUTPUT: usize = 64 * 1024 * 1024;
/// The most of its error output that is kept.
const MAX_STDERR: usize = 2048;

/// The models that can always be asked for by alias.
pub const ALIASES: &[(&str, u8)] = &[("sonnet", 4), ("opus", 5), ("haiku", 2)];

/// An absolute path, with no control characters.
pub fn valid_command(path: &str) -> bool {
    !path.is_empty() && path.len() <= 1024 && Path::new(path).is_absolute() && !path.chars().any(char::is_control)
}

/// A model name Claude Code takes: an alias or a full name, safe to pass as an argument.
pub fn valid_model(model: &str) -> bool {
    !model.is_empty()
        && model.len() <= 80
        && !model.starts_with('-')
        && model.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | ':' | '-' | '[' | ']'))
}

/// Says whether the program at this path was approved by the person.
pub type Approved = Arc<dyn Fn(&str) -> bool + Send + Sync>;

/// A Claude Code provider instance.
pub struct ClaudeCodeGateway {
    name: String,
    command: String,
    approved: Approved,
    catalog: Arc<Catalog>,
}

impl ClaudeCodeGateway {
    /// A gateway for the instance called `name`, which runs `command`.
    pub fn new(name: &str, command: &str, approved: Approved, catalog: Arc<Catalog>) -> Result<Self, String> {
        if !valid_command(command) {
            return Err("The command of Claude Code must be an absolute path.".into());
        }
        Ok(Self { name: name.into(), command: command.into(), approved, catalog })
    }

    fn error(&self, kind: ModelErrorKind, text: impl AsRef<str>) -> ModelError {
        ModelError::provider(kind, format!("{}: {}", self.name, text.as_ref()))
    }
}

/// What a conversation looks like as the text Claude Code is given: the system prompt apart, the rest as a transcript.
pub fn render(request: &ModelRequest) -> (String, String) {
    let mut system: Vec<String> = Vec::new();
    let mut turns: Vec<String> = Vec::new();
    for message in &request.messages {
        // Claude Code is given text only: each image is told as a note.
        let notes: Vec<String> =
            message.images.iter().map(|image| image.note("this way of reaching the model takes text only")).collect();
        let content = crate::images::text_with(message, &notes);
        if content.trim().is_empty() {
            continue;
        }
        match message.role {
            Role::System => system.push(content),
            Role::User => turns.push(format!("User: {content}")),
            Role::Assistant => turns.push(format!("Assistant: {content}")),
            // No tools run here, so a tool's result can only be what an earlier turn left in the conversation.
            Role::Tool => turns.push(format!("Result of a tool: {content}")),
        }
    }
    if let Some(schema) = &request.response_schema {
        system.push(crate::adapter::schema_instruction(schema));
    }
    let prompt = if turns.len() <= 1 {
        turns.first().map(|t| t.strip_prefix("User: ").unwrap_or(t).to_string()).unwrap_or_default()
    } else {
        format!("{}\n\nAnswer as the assistant, to the last message.", turns.join("\n\n"))
    };
    (system.join("\n\n"), prompt)
}

/// The arguments that make Claude Code answer in text, alone: no tools, no plugins, no skills, no servers, no settings.
pub fn arguments(model: &str, system: &str, effort: Option<Effort>) -> Vec<String> {
    let mut args: Vec<String> = [
        "-p",
        "--output-format",
        "stream-json",
        "--verbose",
        "--include-partial-messages",
        "--no-session-persistence",
        "--tools",
        "",
        "--strict-mcp-config",
        "--setting-sources",
        "",
        "--disable-slash-commands",
        "--model",
    ]
    .iter()
    .map(|s| s.to_string())
    .collect();
    args.push(model.to_string());
    if let Some(effort) = effort {
        args.push("--effort".into());
        args.push(
            match effort {
                Effort::Low => "low",
                Effort::Medium => "medium",
                Effort::High => "high",
                Effort::XHigh => "xhigh",
                Effort::Max => "max",
            }
            .into(),
        );
    }
    args.push("--system-prompt".into());
    args.push(if system.trim().is_empty() {
        "You are a helpful assistant. Do not use tools.".to_string()
    } else {
        system.to_string()
    });
    args
}

/// What the child may see of the environment: where its own sign-in is kept, how to find programs, and nothing else.
fn environment() -> Vec<(String, String)> {
    [
        "PATH",
        "HOME",
        "USER",
        "LOGNAME",
        "LANG",
        "LC_ALL",
        "TMPDIR",
        "XDG_CONFIG_HOME",
        "XDG_DATA_HOME",
        "SYSTEMROOT",
        "USERPROFILE",
        "APPDATA",
    ]
    .iter()
    .filter_map(|name| std::env::var(name).ok().map(|value| (name.to_string(), value)))
    .collect()
}

fn usage_of(value: &Value) -> Usage {
    Usage {
        input_tokens: value["input_tokens"].as_u64().unwrap_or(0),
        output_tokens: value["output_tokens"].as_u64().unwrap_or(0),
        cache_read_tokens: value["cache_read_input_tokens"].as_u64().unwrap_or(0),
        cache_write_tokens: value["cache_creation_input_tokens"].as_u64().unwrap_or(0),
        reasoning_tokens: value["output_tokens_details"]["thinking_tokens"].as_u64().unwrap_or(0),
        model_calls: 1,
        ..Usage::default()
    }
}

/// Turn the text of a failed run into a kind the router can act on.
fn classify(text: &str) -> ModelErrorKind {
    let lower = text.to_lowercase();
    if lower.contains("rate limit")
        || lower.contains("usage limit")
        || lower.contains("limit reached")
        || lower.contains("overloaded")
    {
        ModelErrorKind::RateLimited
    } else if lower.contains("log in")
        || lower.contains("login")
        || lower.contains("authenticat")
        || lower.contains("not signed in")
        || lower.contains("invalid api key")
    {
        ModelErrorKind::Auth
    } else if lower.contains("context") && lower.contains("long") {
        ModelErrorKind::ContextTooLong
    } else {
        ModelErrorKind::Unavailable
    }
}

#[async_trait]
impl ModelGateway for ClaudeCodeGateway {
    async fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        self.generate_live(request, cancel, Arc::new(NoSink)).await
    }

    async fn generate_live(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
        sink: Arc<dyn TextSink>,
    ) -> Result<ModelResponse, ModelError> {
        if !(self.approved)(&self.command) {
            return Err(self.error(
                ModelErrorKind::Auth,
                "the program has not been approved. Approve it again (`ranzip provider connect claude-code`) to use it.",
            ));
        }
        if !valid_model(&request.model) {
            return Err(self.error(ModelErrorKind::Invalid, "that is not a name of a model Claude Code takes."));
        }
        if !request.tools.is_empty() {
            return Err(self.error(
                ModelErrorKind::Invalid,
                "Claude Code is used here for text only; it cannot run Ranzip's tools.",
            ));
        }
        let (system, prompt) = render(&request);
        if prompt.trim().is_empty() {
            return Err(self.error(ModelErrorKind::Invalid, "there is nothing to ask."));
        }
        // An empty folder of its own: whatever Claude Code would read there is nothing.
        let folder = tempfile_dir().map_err(|e| self.error(ModelErrorKind::Unavailable, e))?;
        let mut command = tokio::process::Command::new(&self.command);
        command
            .args(arguments(&request.model, &system, request.params.effort))
            .current_dir(&folder)
            .env_clear()
            .envs(environment())
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        // A program that was written a moment ago can still be "busy" for an instant on Linux (ETXTBSY): try again briefly.
        let mut tries = 0;
        let mut child = loop {
            match command.spawn() {
                Ok(child) => break child,
                Err(e) if e.raw_os_error() == Some(26) && tries < 10 => {
                    tries += 1;
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                Err(e) => {
                    return Err(self.error(
                        ModelErrorKind::Unavailable,
                        format!("the program could not be started ({}).", e.kind()),
                    ));
                }
            }
        };
        let mut stdin =
            child.stdin.take().ok_or_else(|| self.error(ModelErrorKind::Unavailable, "it has no input."))?;
        let mut stdout = BufReader::new(
            child.stdout.take().ok_or_else(|| self.error(ModelErrorKind::Unavailable, "it has no output."))?,
        );
        let mut stderr =
            child.stderr.take().ok_or_else(|| self.error(ModelErrorKind::Unavailable, "it has no error output."))?;
        let writer = tokio::spawn(async move {
            let _ = stdin.write_all(prompt.as_bytes()).await;
            let _ = stdin.shutdown().await;
        });
        let errors = tokio::spawn(async move {
            let mut kept = Vec::new();
            let mut chunk = [0u8; 512];
            while let Ok(n) = stderr.read(&mut chunk).await {
                if n == 0 {
                    break;
                }
                if kept.len() < MAX_STDERR {
                    kept.extend_from_slice(&chunk[..n.min(MAX_STDERR - kept.len())]);
                }
            }
            String::from_utf8_lossy(&kept).into_owned()
        });

        let started = tokio::time::Instant::now();
        let (mut text, mut reasoning) = (String::new(), String::new());
        let mut result: Option<Value> = None;
        let mut received = 0usize;
        let mut line = String::new();
        loop {
            line.clear();
            let remaining = TOTAL_TIMEOUT.saturating_sub(started.elapsed());
            let read = tokio::select! {
                _ = cancel.cancelled() => return Err(ModelError::Cancelled),
                read = tokio::time::timeout(IDLE_TIMEOUT.min(remaining), read_line(&mut stdout, &mut line)) => read,
            };
            match read {
                Err(_) => return Err(self.error(ModelErrorKind::Unavailable, "it stopped answering.")),
                Ok(Err(why)) => return Err(self.error(ModelErrorKind::Unavailable, why)),
                Ok(Ok(0)) => break,
                Ok(Ok(n)) => received += n,
            }
            if received > MAX_OUTPUT {
                return Err(self.error(ModelErrorKind::Unavailable, "it printed more than Ranzip reads."));
            }
            let Ok(event) = serde_json::from_str::<Value>(line.trim()) else { continue };
            match event["type"].as_str() {
                Some("stream_event") => {
                    let delta = &event["event"]["delta"];
                    if event["event"]["type"] == "content_block_delta" {
                        if let Some(piece) = delta["text"].as_str().filter(|p| !p.is_empty()) {
                            text.push_str(piece);
                            sink.text(piece);
                        }
                        if let Some(thought) = delta["thinking"].as_str().filter(|p| !p.is_empty()) {
                            reasoning.push_str(thought);
                            sink.reasoning(thought);
                        }
                    }
                }
                Some("result") => result = Some(event),
                _ => {}
            }
        }
        let _ = writer.await;
        let status = tokio::time::timeout(Duration::from_secs(10), child.wait()).await.ok().and_then(Result::ok);
        let stderr_text = errors.await.unwrap_or_default();
        let _ = std::fs::remove_dir_all(&folder);
        let Some(result) = result else {
            let why = ranzip_core::redact_text(stderr_text.trim());
            let kind = classify(&why);
            return Err(self.error(
                kind,
                format!(
                    "it ended without an answer{}{}",
                    status.map(|s| format!(" ({s})")).unwrap_or_default(),
                    if why.is_empty() { String::new() } else { format!(": {why}") }
                ),
            ));
        };
        if result["is_error"].as_bool().unwrap_or(false) || result["subtype"].as_str().is_some_and(|s| s != "success") {
            let why = ranzip_core::redact_text(result["result"].as_str().unwrap_or("it reported an error"));
            return Err(self.error(classify(&why), why));
        }
        // What the stream built is the answer; the final line is the same text and the usage.
        let final_text = result["result"].as_str().unwrap_or_default();
        let answer = if text.is_empty() { final_text.to_string() } else { text };
        let finish = match result["stop_reason"].as_str() {
            Some("max_tokens") => FinishReason::Length,
            _ => FinishReason::Stop,
        };
        let mut response =
            ModelResponse::new(request.model.clone(), answer, Vec::new(), usage_of(&result["usage"]), finish);
        response.provider = Some(self.name.clone());
        response.reasoning = Some(reasoning).filter(|r| !r.is_empty());
        Ok(response)
    }

    fn describe(&self, model: &str) -> Option<ModelProfile> {
        self.catalog.get(&self.name, model).map(|m| m.profile())
    }
}

/// Read one line of at most [`MAX_LINE`] bytes.
async fn read_line(reader: &mut BufReader<tokio::process::ChildStdout>, line: &mut String) -> Result<usize, String> {
    let mut bytes = Vec::new();
    let n = reader
        .take(MAX_LINE as u64 + 1)
        .read_until(b'\n', &mut bytes)
        .await
        .map_err(|e| format!("its output broke off ({}).", e.kind()))?;
    if bytes.len() > MAX_LINE {
        return Err("it printed a line longer than Ranzip reads.".into());
    }
    line.push_str(&String::from_utf8_lossy(&bytes));
    Ok(n)
}

/// A folder that did not exist, for one call. The name has the process, the time and a counter, so two calls at once never meet.
fn tempfile_dir() -> Result<std::path::PathBuf, String> {
    static COUNTER: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
    let nanos = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_nanos()).unwrap_or(0);
    let n = COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = std::env::temp_dir().join(format!("ranzip-claude-{}-{nanos:x}-{n}", std::process::id()));
    std::fs::create_dir(&path).map_err(|e| format!("could not make a working folder ({}).", e.kind()))?;
    Ok(path)
}

#[async_trait]
impl Discover for ClaudeCodeGateway {
    async fn discover(&self, _cancel: &CancellationToken) -> Result<Vec<ModelInfo>, ModelError> {
        // Claude Code takes aliases; no call is made to list them.
        let mut models: Vec<ModelInfo> = ALIASES
            .iter()
            .map(|(alias, tier)| ModelInfo {
                provider: self.name.clone(),
                id: (*alias).to_string(),
                display_name: format!("Claude {alias} (this computer's Claude Code)"),
                context_window: 200_000,
                max_output: 32_000,
                // Text only: Ranzip's tools cannot be given to it.
                tools: false,
                vision: false,
                thinking: true,
                latency: Latency::Standard,
                tier: *tier,
                assumed: true,
                ..ModelInfo::default()
            })
            .collect();
        models.sort_by(|a, b| a.id.cmp(&b.id));
        Ok(models)
    }
}
