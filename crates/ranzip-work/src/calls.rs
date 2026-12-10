//! The calls a piece of work made to models, read from the events of its runs (`ranzip work calls`): each answer with the model and
//! provider that gave it and what it cost, each retry with why, and each run that ended in a failure. The ledger counts what was spent;
//! this is the history, so a failure or a retry that cost nothing is there too.

use ranzip_core::{EventKind, Execution, ExecutionEvent, Timestamp};
use serde::Serialize;
use serde_json::Value;

/// What happened in one line.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum CallKind {
    /// A model answered.
    Answer,
    /// A call failed and was tried again after a pause.
    Retry,
    /// The run ended in a failure.
    RunFailed,
}

/// One line of the history.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct CallLine {
    /// When.
    pub at: Timestamp,
    /// The run.
    pub run: String,
    /// The agent of the run, when it has one.
    pub agent: Option<String>,
    /// The class allocation chose, when it did.
    pub class: Option<String>,
    /// What it is.
    pub kind: CallKind,
    /// The model that answered, or the one asked for.
    pub model: Option<String>,
    /// The provider that answered.
    pub provider: Option<String>,
    /// Tokens sent, produced and the cost in millionths of a dollar, for an answer.
    pub input_tokens: u64,
    /// Tokens produced.
    pub output_tokens: u64,
    /// Cost.
    pub cost_micros: u64,
    /// How the answer ended (`stop`, `tool_calls`…), the attempt of a retry, or the kind of failure.
    pub detail: String,
    /// Why, for a retry or a failure.
    pub why: Option<String>,
}

fn number(value: &Value, key: &str) -> u64 {
    value.get(key).and_then(Value::as_u64).unwrap_or(0)
}

/// The lines of one run, from its events (in order) and its record.
pub fn lines_of(run: &Execution, events: &[ExecutionEvent]) -> Vec<CallLine> {
    let agent = run.agent.as_ref().map(|a| a.slug.to_string());
    let class = run.request.metadata.get(ranzip_core::delegation::meta::CLASS).cloned();
    let asked = run.request.model.clone();
    let id = run.id.to_string();
    let base = |at: Timestamp, kind: CallKind| CallLine {
        at,
        run: id.chars().take(8).collect(),
        agent: agent.clone(),
        class: class.clone(),
        kind,
        model: Some(asked.clone()),
        provider: None,
        input_tokens: 0,
        output_tokens: 0,
        cost_micros: 0,
        detail: String::new(),
        why: None,
    };
    let mut out = Vec::new();
    for event in events {
        match event.kind {
            EventKind::ModelResponded => {
                let p = &event.payload;
                let usage = p.get("usage").cloned().unwrap_or(Value::Null);
                let mut line = base(event.at, CallKind::Answer);
                line.model = p.get("model").and_then(Value::as_str).map(str::to_string).or(line.model);
                line.provider = p.get("provider").and_then(Value::as_str).map(str::to_string);
                line.input_tokens = number(&usage, "input_tokens")
                    + number(&usage, "cache_read_tokens")
                    + number(&usage, "cache_write_tokens");
                line.output_tokens = number(&usage, "output_tokens");
                line.cost_micros = number(&usage, "cost_micros");
                line.detail = p.get("finish").and_then(Value::as_str).unwrap_or("").to_string();
                out.push(line);
            }
            EventKind::ModelRetrying => {
                let p = &event.payload;
                let mut line = base(event.at, CallKind::Retry);
                line.detail = format!("attempt {}", number(p, "attempt"));
                line.why = p.get("error").and_then(Value::as_str).map(|e| e.chars().take(300).collect());
                out.push(line);
            }
            _ => {}
        }
    }
    if let Some(failure) = &run.failure {
        let at = events.last().map_or(run.created_at, |e| e.at);
        let mut line = base(at, CallKind::RunFailed);
        line.detail = format!("{:?}", failure.kind).to_ascii_lowercase();
        line.why = Some(failure.message.chars().take(300).collect());
        out.push(line);
    }
    out
}

/// A line of text for a person.
pub fn describe(line: &CallLine) -> String {
    let who = format!(
        "{}{}",
        line.agent.as_deref().unwrap_or("-"),
        line.class.as_deref().map(|c| format!("/{c}")).unwrap_or_default()
    );
    let model = match (&line.provider, &line.model) {
        (Some(p), Some(m)) => format!("{p}/{m}"),
        (None, Some(m)) => m.clone(),
        _ => "-".into(),
    };
    match line.kind {
        CallKind::Answer => format!(
            "{} {} {who} answered {model} · {} in, {} out · ${}.{:04} · {}",
            line.at.millis(),
            line.run,
            line.input_tokens,
            line.output_tokens,
            line.cost_micros / 1_000_000,
            (line.cost_micros % 1_000_000) / 100,
            line.detail
        ),
        CallKind::Retry => format!(
            "{} {} {who} RETRY {model} · {} · {}",
            line.at.millis(),
            line.run,
            line.detail,
            line.why.as_deref().unwrap_or("")
        ),
        CallKind::RunFailed => format!(
            "{} {} {who} FAILED {model} · {} · {}",
            line.at.millis(),
            line.run,
            line.detail,
            line.why.as_deref().unwrap_or("")
        ),
    }
}
