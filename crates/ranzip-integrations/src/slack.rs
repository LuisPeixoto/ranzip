//! Slack tools (ADR-0021): see the channels a run may read, read them, and post. A channel is the resource a person grants:
//! `read` or `write` on `slack:<channel id>` or `slack:<channel name>`. Posting always asks and cannot ping everyone.
//! The resource `slack:dm` stands for every direct message between two people (their ids start with `D`), and nothing else:
//! no channel, no group conversation (ADR-0080).

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    Action, ConnectionKind, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSource, ToolSpec,
};
use reqwest::Method;
use serde_json::{Value, json};

use crate::api::{Api, Reply};
use crate::connections::{Services, clip, query};

const DEFAULT_API: &str = "https://slack.com/api";
const TEXT_CHARS: usize = 4_000;
/// The resource of a grant that covers every direct message between two people.
const DM: &str = "dm";
/// Most conversations looked at in one call, and most of them that are shown.
const MAX_DMS_LISTED: usize = 200;
const MAX_DMS_SHOWN: usize = 30;
/// Most names of people looked up in one call.
const MAX_NAMES: usize = 20;

/// Whether a conversation id is a direct message between two people.
fn is_direct_message(id: &str) -> bool {
    id.len() >= 9 && id.starts_with('D') && id.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
}

fn failed(message: impl Into<String>) -> ToolError {
    ToolError::Failed(message.into())
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    ListChannels,
    ReadChannel,
    ReadThread,
    ReadDms,
    SendMessage,
}

impl Op {
    fn id(self) -> &'static str {
        match self {
            Op::ListChannels => "list_channels",
            Op::ReadChannel => "read_channel",
            Op::ReadThread => "read_thread",
            Op::ReadDms => "read_dms",
            Op::SendMessage => "send_message",
        }
    }
}

/// A Slack tool.
pub struct SlackTool {
    services: Arc<Services>,
    op: Op,
    spec: ToolSpec,
}

/// The Slack tools.
pub fn slack_tools(services: Arc<Services>) -> Vec<Arc<dyn Tool>> {
    let channel = json!({"type": "string", "minLength": 1, "maxLength": 80, "description": "The channel id (C0123…) or its name (#general)."});
    let connection = json!({"type": "string", "maxLength": 32, "description": "Which Slack connection, when there is more than one."});
    let limit =
        json!({"type": "integer", "minimum": 1, "maximum": 50, "description": "How many messages (default 20)."});
    [Op::ListChannels, Op::ReadChannel, Op::ReadThread, Op::ReadDms, Op::SendMessage]
        .into_iter()
        .map(|op| {
            let (describe, props, required): (&str, Vec<(&str, Value)>, Vec<&str>) = match op {
                Op::ListChannels => ("List the channels this execution may read.", vec![], vec![]),
                Op::ReadChannel => ("Read the latest messages of a channel.", vec![("channel", channel.clone()), ("limit", limit.clone())], vec!["channel"]),
                Op::ReadThread => ("Read the replies of a thread.", vec![("channel", channel.clone()), ("thread_ts", json!({"type": "string", "pattern": "^[0-9]+\\.[0-9]+$", "description": "The thread's timestamp."})), ("limit", limit.clone())], vec!["channel", "thread_ts"]),
                Op::ReadDms => (
                    "Read the new direct messages, from every conversation between two people, written by others since a time. Needs the grant `slack:dm`. It reads every conversation, so call it once: calling again soon makes Slack limit the requests, and an answer marked incomplete stays so for about a minute.",
                    vec![
                        ("since", json!({"type": "string", "pattern": "^[0-9]+(\\.[0-9]+)?$", "description": "Only messages after this Slack timestamp (seconds since 1970), such as 1767312000.000000. Give this or within_minutes."})),
                        ("within_minutes", json!({"type": "integer", "minimum": 1, "maximum": 1440, "description": "Only messages written in the last this many minutes. Give this or since."})),
                        ("limit", json!({"type": "integer", "minimum": 1, "maximum": 20, "description": "How many messages per conversation (default 5)."})),
                    ],
                    vec![],
                ),
                Op::SendMessage => (
                    "Post a message to a channel, or as a reply in a thread. A person approves every message first. It cannot notify the whole channel.",
                    vec![
                        ("channel", channel.clone()),
                        ("text", json!({"type": "string", "minLength": 1, "maxLength": TEXT_CHARS})),
                        ("thread_ts", json!({"type": "string", "pattern": "^[0-9]+\\.[0-9]+$"})),
                    ],
                    vec!["channel", "text"],
                ),
            };
            let mut properties: serde_json::Map<String, Value> = props.into_iter().map(|(k, v)| (k.to_string(), v)).collect();
            properties.insert("connection".into(), connection.clone());
            let mut spec = ToolSpec::new(
                format!("slack.{}", op.id()),
                format!("Slack {}", op.id().replace('_', " ")),
                format!("{describe} On Slack."),
                json!({"type": "object", "properties": properties, "required": required, "additionalProperties": false}),
            );
            spec.source = ToolSource::Integration { connection: None };
            spec.timeout_ms = 40_000;
            spec.max_output_bytes = 128 * 1024;
            spec.requires_approval = op == Op::SendMessage;
            spec.annotations = ToolAnnotations { read_only: op != Op::SendMessage, destructive: false, idempotent: op != Op::SendMessage, open_world: true };
            Arc::new(SlackTool { services: services.clone(), op, spec }) as Arc<dyn Tool>
        })
        .collect()
}

/// Whether `text` would notify a whole channel or workspace.
fn broadcasts(text: &str) -> bool {
    let lower = text.to_ascii_lowercase();
    ["<!channel", "<!here", "<!everyone", "@channel", "@here", "@everyone"].iter().any(|m| lower.contains(m))
}

/// Slack answers HTTP 200 with `ok: false` and an error code. Say what it means.
fn slack_check(reply: &Reply) -> Result<Value, ToolError> {
    if reply.status == 429 {
        return Err(ToolError::Retryable(format!(
            "Slack is limiting requests; try again in {} seconds.",
            reply.header("retry-after").unwrap_or("a little")
        )));
    }
    if reply.status >= 500 {
        return Err(ToolError::Retryable(format!("Slack had a problem ({}). Try again later.", reply.status)));
    }
    let body = reply.json()?;
    if body["ok"] == true {
        return Ok(body);
    }
    let code = body["error"].as_str().unwrap_or("unknown_error");
    Err(failed(match code {
        "not_in_channel" => {
            "The Slack app has not been invited to that channel. A person has to add it there.".to_string()
        }
        "channel_not_found" => "Slack cannot find that channel (or the app cannot see it).".to_string(),
        "invalid_auth" | "token_revoked" | "token_expired" | "account_inactive" | "not_authed" => {
            "Slack did not accept the connection's token. A person needs to replace it.".to_string()
        }
        "missing_scope" => format!(
            "The Slack token lacks a permission it needs ({}).",
            body["needed"].as_str().unwrap_or("see the app's scopes")
        ),
        "ratelimited" => return Err(ToolError::Retryable("Slack is limiting requests; try again shortly.".into())),
        "is_archived" => "That channel is archived.".to_string(),
        "msg_too_long" | "no_text" => format!("Slack rejected the message ({code})."),
        other => format!("Slack refused the request ({other})."),
    }))
}

impl SlackTool {
    async fn api(&self, ctx: &ToolContext, args: &Value) -> Result<Api, ToolError> {
        let connection = self
            .services
            .pick(&ctx.tenant, ConnectionKind::Slack, args.get("connection").and_then(Value::as_str))
            .await?
            .ok_or_else(|| failed("There is no Slack connection. Add one with `ranzip connect add slack <name>`."))?;
        let token = self
            .services
            .secret(&connection)
            .await?
            .ok_or_else(|| failed(format!("The Slack connection {} has no token stored.", connection.name)))?;
        let base = connection.settings["base_url"].as_str().unwrap_or(DEFAULT_API);
        Api::new("Slack", base, vec![("Authorization".into(), format!("Bearer {token}"))])
    }

    /// May this execution use the channel? A grant names its id or its name.
    fn allowed(ctx: &ToolContext, action: Action, id: &str, name: Option<&str>) -> bool {
        let check = |r: &str| ctx.grants.allows(&Permission::new(action, format!("slack:{r}")));
        // A direct message between two people has an id that starts with D; group conversations (G…) and channels (C…) never
        // count as one.
        (is_direct_message(id) && check(DM))
            || check(id)
            || name
                .is_some_and(|n| check(n.trim_start_matches('#')) || check(&format!("#{}", n.trim_start_matches('#'))))
    }

    /// The channel's id and name from what was asked for: an id, or a name found in the workspace's channel list.
    async fn resolve(&self, api: &Api, asked: &str) -> Result<(String, Option<String>), ToolError> {
        let is_id = asked.len() >= 9
            && asked.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            && asked.starts_with(['C', 'G', 'D']);
        if is_id {
            let reply = api
                .send(
                    Method::GET,
                    &format!("/conversations.info{}", query(&[("channel", Some(asked.to_string()))])),
                    None,
                    None,
                )
                .await?;
            let name = slack_check(&reply).ok().and_then(|b| b["channel"]["name"].as_str().map(str::to_string));
            return Ok((asked.to_string(), name));
        }
        let wanted = asked.trim_start_matches('#').to_ascii_lowercase();
        let mut cursor: Option<String> = None;
        for _ in 0..10 {
            let reply = api
                .send(
                    Method::GET,
                    &format!(
                        "/conversations.list{}",
                        query(&[
                            ("types", Some("public_channel,private_channel".into())),
                            ("exclude_archived", Some("true".into())),
                            ("limit", Some("200".into())),
                            ("cursor", cursor.clone())
                        ])
                    ),
                    None,
                    None,
                )
                .await?;
            let body = slack_check(&reply)?;
            if let Some(found) = body["channels"]
                .as_array()
                .and_then(|a| a.iter().find(|c| c["name"].as_str().is_some_and(|n| n.to_ascii_lowercase() == wanted)))
            {
                return Ok((
                    found["id"].as_str().unwrap_or("").to_string(),
                    found["name"].as_str().map(str::to_string),
                ));
            }
            cursor = body["response_metadata"]["next_cursor"].as_str().filter(|c| !c.is_empty()).map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        Err(failed(format!("Slack has no channel called {asked} that the app can see.")))
    }

    /// The new direct messages written by others, from every conversation between two people (ADR-0080). Bounded: at most
    /// [`MAX_DMS_LISTED`] conversations are looked at and [`MAX_DMS_SHOWN`] shown; what was cut is said.
    async fn read_dms(&self, ctx: &ToolContext, api: &Api, args: &Value) -> Result<Value, ToolError> {
        if !ctx.grants.allows(&Permission::new(Action::Read, format!("slack:{DM}"))) {
            return Err(failed(
                "This execution has no permission to read slack:dm. A person can grant it with `--allow-chat slack:dm`.",
            ));
        }
        let since = match (args.get("since"), args.get("within_minutes")) {
            (Some(since), None) => since
                .as_str()
                .filter(|s| !s.is_empty() && s.chars().all(|c| c.is_ascii_digit() || c == '.'))
                .ok_or_else(|| failed("since is not a Slack timestamp such as 1767312000.000000."))?
                .to_string(),
            (None, Some(minutes)) => {
                let minutes = minutes
                    .as_u64()
                    .filter(|m| (1..=1440).contains(m))
                    .ok_or_else(|| failed("within_minutes is a whole number from 1 to 1440."))?;
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map_err(|_| failed("The clock of this computer is before 1970."))?
                    .as_secs();
                format!("{}.000000", now.saturating_sub(minutes * 60))
            }
            _ => return Err(failed("give exactly one of since (a Slack timestamp) or within_minutes.")),
        };
        let since = since.as_str();
        let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(5).clamp(1, 20).to_string();
        let me = slack_check(&api.send(Method::GET, "/auth.test", None, None).await?)?["user_id"]
            .as_str()
            .map(str::to_string);

        let mut conversations: Vec<(String, Option<String>)> = Vec::new();
        let mut cursor: Option<String> = None;
        let mut cut = false;
        for _ in 0..5 {
            let body = slack_check(
                &api.send(
                    Method::GET,
                    &format!(
                        "/conversations.list{}",
                        query(&[
                            ("types", Some("im".into())),
                            ("exclude_archived", Some("true".into())),
                            ("limit", Some("200".into())),
                            ("cursor", cursor.clone())
                        ])
                    ),
                    None,
                    None,
                )
                .await?,
            )?;
            for c in body["channels"].as_array().into_iter().flatten() {
                let id = c["id"].as_str().unwrap_or("");
                if is_direct_message(id) && c["is_user_deleted"] != true {
                    if conversations.len() >= MAX_DMS_LISTED {
                        cut = true;
                    } else {
                        conversations.push((id.to_string(), c["user"].as_str().map(str::to_string)));
                    }
                }
            }
            cursor = body["response_metadata"]["next_cursor"].as_str().filter(|c| !c.is_empty()).map(str::to_string);
            if cursor.is_none() {
                break;
            }
        }
        cut |= cursor.is_some();

        let mut found: Vec<Value> = Vec::new();
        let mut partial = false;
        let mut skipped = 0;
        for (id, user) in &conversations {
            if found.len() >= MAX_DMS_SHOWN {
                partial = true;
                break;
            }
            let path = format!(
                "/conversations.history{}",
                query(&[
                    ("channel", Some(id.clone())),
                    ("oldest", Some(since.to_string())),
                    ("limit", Some(limit.clone()))
                ])
            );
            let reply = match api.send(Method::GET, &path, None, None).await {
                Ok(reply) => reply,
                // Slack is limiting requests: what was found so far is still worth giving, and it is said to be incomplete.
                Err(ToolError::Retryable(_)) => {
                    partial = true;
                    break;
                }
                Err(other) => return Err(other),
            };
            // One conversation Slack lists but will not open must not hide what the others hold. Only that answer is skipped: a
            // problem of the token or of its permissions stops the call.
            if serde_json::from_slice::<Value>(&reply.body).is_ok_and(|b| b["error"] == "channel_not_found") {
                skipped += 1;
                continue;
            }
            let body = match slack_check(&reply) {
                Ok(body) => body,
                Err(ToolError::Retryable(_)) => {
                    partial = true;
                    break;
                }
                Err(other) => return Err(other),
            };
            let messages: Vec<Value> = body["messages"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|m| m["subtype"].is_null() && m["user"].as_str() != me.as_deref())
                .map(|m| json!({"user": m.get("user").or_else(|| m.get("bot_id")), "ts": m["ts"], "thread_ts": m.get("thread_ts"), "text": clip(m["text"].as_str().unwrap_or(""), TEXT_CHARS)}))
                .collect();
            if !messages.is_empty() {
                found.push(json!({"channel": id, "with": user, "messages": messages}));
            }
        }

        // Names, for the few people who wrote: they make a reply easier to write. A failed lookup only leaves the id.
        let mut names: std::collections::BTreeMap<String, String> = Default::default();
        for entry in &found {
            let Some(user) = entry["with"].as_str() else { continue };
            if names.len() >= MAX_NAMES || names.contains_key(user) {
                continue;
            }
            let path = format!("/users.info{}", query(&[("user", Some(user.to_string()))]));
            if let Ok(reply) = api.send(Method::GET, &path, None, None).await
                && let Ok(body) = slack_check(&reply)
                && let Some(name) = body["user"]["real_name"].as_str().or_else(|| body["user"]["name"].as_str())
            {
                names.insert(user.to_string(), clip(name, 80));
            }
        }
        for entry in &mut found {
            if let Some(name) = entry["with"].as_str().and_then(|u| names.get(u)).cloned() {
                entry["name"] = json!(name);
            }
        }
        Ok(
            json!({"conversations": found, "looked_at": conversations.len(), "skipped": skipped, "incomplete": partial || cut}),
        )
    }

    async fn run(&self, ctx: &ToolContext, args: &Value) -> Result<Value, ToolError> {
        let api = self.api(ctx, args).await?;
        if self.op == Op::ListChannels {
            let reply = api
                .send(
                    Method::GET,
                    &format!(
                        "/conversations.list{}",
                        query(&[
                            ("types", Some("public_channel,private_channel".into())),
                            ("exclude_archived", Some("true".into())),
                            ("limit", Some("200".into()))
                        ])
                    ),
                    None,
                    None,
                )
                .await?;
            let body = slack_check(&reply)?;
            // Only what this execution may read is shown: a run does not learn the names of channels it cannot use.
            let channels: Vec<Value> = body["channels"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter(|c| Self::allowed(ctx, Action::Read, c["id"].as_str().unwrap_or(""), c["name"].as_str()))
                        .map(|c| json!({"id": c["id"], "name": c["name"], "private": c["is_private"], "member": c["is_member"], "topic": c["topic"]["value"], "members": c["num_members"]}))
                        .collect()
                })
                .unwrap_or_default();
            return Ok(json!({"channels": channels}));
        }
        if self.op == Op::ReadDms {
            return self.read_dms(ctx, &api, args).await;
        }
        let asked = args
            .get("channel")
            .and_then(Value::as_str)
            .filter(|c| !c.is_empty())
            .ok_or_else(|| failed("channel is missing."))?;
        let action = if self.op == Op::SendMessage { Action::Write } else { Action::Read };
        let (id, name) = self.resolve(&api, asked).await?;
        if !Self::allowed(ctx, action, &id, name.as_deref()) {
            return Err(failed(format!(
                "This execution has no permission to {action} slack:{}. A person can grant it with `--allow-chat slack:{}{}`.",
                name.as_deref().unwrap_or(&id),
                name.as_deref().unwrap_or(&id),
                if action == Action::Write { ":write" } else { "" }
            )));
        }
        let limit = args.get("limit").and_then(Value::as_u64).unwrap_or(20).clamp(1, 50).to_string();
        match self.op {
            Op::ReadChannel | Op::ReadThread => {
                let path = if self.op == Op::ReadChannel {
                    format!("/conversations.history{}", query(&[("channel", Some(id.clone())), ("limit", Some(limit))]))
                } else {
                    format!(
                        "/conversations.replies{}",
                        query(&[
                            ("channel", Some(id.clone())),
                            ("ts", args.get("thread_ts").and_then(Value::as_str).map(str::to_string)),
                            ("limit", Some(limit))
                        ])
                    )
                };
                let body = slack_check(&api.send(Method::GET, &path, None, None).await?)?;
                let messages: Vec<Value> = body["messages"]
                    .as_array()
                    .map(|a| a.iter().map(|m| json!({"user": m.get("user").or_else(|| m.get("bot_id")), "ts": m["ts"], "thread_ts": m.get("thread_ts"), "replies": m.get("reply_count"), "text": clip(m["text"].as_str().unwrap_or(""), TEXT_CHARS)})).collect())
                    .unwrap_or_default();
                Ok(json!({"channel": id, "messages": messages, "has_more": body["has_more"]}))
            }
            Op::SendMessage => {
                let text = args
                    .get("text")
                    .and_then(Value::as_str)
                    .filter(|t| !t.is_empty())
                    .ok_or_else(|| failed("text is missing."))?;
                if broadcasts(text) {
                    return Err(failed(
                        "A message may not notify the whole channel (@channel, @here, @everyone). Rewrite it without.",
                    ));
                }
                let mut body = json!({"channel": id, "text": text, "unfurl_links": false, "unfurl_media": false, "link_names": false});
                if let Some(ts) = args.get("thread_ts").and_then(Value::as_str) {
                    body["thread_ts"] = json!(ts);
                }
                let sent = slack_check(&api.send(Method::POST, "/chat.postMessage", None, Some(&body)).await?)?;
                Ok(json!({"ok": true, "channel": id, "ts": sent["ts"]}))
            }
            Op::ListChannels | Op::ReadDms => unreachable!("handled above"),
        }
    }
}

#[async_trait]
impl Tool for SlackTool {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        self.run(ctx, &args).await
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        if self.op == Op::ReadDms {
            return Some("Read the new direct messages on Slack".to_string());
        }
        let channel = args.get("channel").and_then(Value::as_str)?;
        Some(match self.op {
            Op::SendMessage => format!(
                "Post a message to {channel} on Slack: “{}”",
                clip(args.get("text").and_then(Value::as_str).unwrap_or(""), 120)
            ),
            other => format!("{} {channel} on Slack", other.id().replace('_', " ")),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anything_that_would_notify_everyone_is_caught() {
        for yes in ["<!channel> hi", "hello @channel", "@HERE now", "<!everyone>", "x <!here|here>"] {
            assert!(broadcasts(yes), "{yes}");
        }
        for no in ["hello team", "email ana@example.com", "#general is busy", "a channel is a place"] {
            assert!(!broadcasts(no), "{no}");
        }
    }
}
