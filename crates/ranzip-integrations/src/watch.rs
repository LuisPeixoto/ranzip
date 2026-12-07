//! Looking for new tickets: issues of a GitHub or GitLab repository, or of a Jira project, created since the last look
//! (ADR-0056). The first look only marks where to start, so nothing old is ever reported.
//!
//! What a ticket says is other people's text. It is bounded here and handed on as data.

use std::sync::Arc;
use std::time::Duration;

use ranzip_core::{Clock, ConnectionKind, SystemClock, TenantId, ToolError};
use reqwest::Method;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::api::{Api, Reply};
use crate::connections::{Services, clip, encode, query};
use crate::forge::{Forge, forge_api, repo_name};
use crate::jira::{adf_text, is_project_key, jira_api};

/// The most tickets one look reports.
pub const MAX_NEW: usize = 20;
/// The most ids remembered so that a ticket is reported once.
const SEEN: usize = 200;
/// The most of a ticket's text passed on.
const BODY_CHARS: usize = 8_000;

/// Where to look.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// Issues of a GitHub repository (not its pull requests).
    Github,
    /// Issues of a GitLab project.
    Gitlab,
    /// Issues of a Jira project.
    Jira,
}

impl Source {
    fn kind(self) -> ConnectionKind {
        match self {
            Source::Github => ConnectionKind::Github,
            Source::Gitlab => ConnectionKind::Gitlab,
            Source::Jira => ConnectionKind::Jira,
        }
    }
}

/// Where the last look stopped. Kept by the caller between looks.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Cursor {
    /// Tickets created before this are old news (RFC 3339).
    pub since: String,
    /// Tickets already reported (or there at the start).
    #[serde(default)]
    pub seen: Vec<String>,
    /// GitHub's validator, so an unchanged list costs nothing.
    #[serde(default)]
    pub etag: Option<String>,
}

/// What a look found.
#[derive(Clone, Debug)]
pub struct Found {
    /// The new tickets, oldest first: `{ticket, source, project, number, title, body, author, labels, url, created_at}`.
    pub tickets: Vec<Value>,
    /// Where the next look starts.
    pub cursor: Cursor,
}

/// Why a look failed.
#[derive(Debug)]
pub enum LookError {
    /// The service asks to wait, or had a passing problem: look again later, after this long when it said.
    Later(Option<Duration>, String),
    /// Something a person has to fix (the connection, the repository, a permission).
    Failed(String),
}

impl From<ToolError> for LookError {
    fn from(error: ToolError) -> Self {
        match error {
            ToolError::Retryable(why) => LookError::Later(None, why),
            ToolError::Failed(why) => LookError::Failed(why),
        }
    }
}

/// Rate limits and server errors, with the wait the service asked for.
fn check(api: &Api, reply: &Reply, what: &str) -> Result<(), LookError> {
    let wait = reply
        .header("retry-after")
        .and_then(|s| s.parse::<u64>().ok())
        .or_else(|| {
            let reset: i64 = reply.header("x-ratelimit-reset")?.parse().ok()?;
            let remaining_zero = reply.header("x-ratelimit-remaining") == Some("0");
            remaining_zero.then(|| u64::try_from(reset - SystemClock.now().millis() / 1000).unwrap_or(0))
        })
        .map(Duration::from_secs);
    api.check(reply, what).map_err(|e| match LookError::from(e) {
        LookError::Later(_, why) => LookError::Later(wait, why),
        other => other,
    })
}

fn at(text: &str) -> Option<OffsetDateTime> {
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

fn now_text() -> String {
    SystemClock.now().to_rfc3339()
}

/// Look for tickets created since `cursor`; with none, mark where to start.
pub async fn new_tickets(
    services: &Arc<Services>,
    tenant: &TenantId,
    source: Source,
    connection: Option<&str>,
    project: &str,
    cursor: Option<Cursor>,
) -> Result<Found, LookError> {
    let connection = services.pick(tenant, source.kind(), connection).await?;
    match source {
        Source::Github => {
            let repo = repo_name(Forge::Github, project)?;
            let api = forge_api(services, Forge::Github, connection, false).await?;
            github(&api, &repo, cursor).await
        }
        Source::Gitlab => {
            let repo = repo_name(Forge::Gitlab, project)?;
            let connection = connection.ok_or_else(|| LookError::Failed("There is no GitLab connection.".into()))?;
            let api = forge_api(services, Forge::Gitlab, Some(connection), false).await?;
            gitlab(&api, &repo, cursor).await
        }
        Source::Jira => {
            let key = project.to_ascii_uppercase();
            if !is_project_key(&key) {
                return Err(LookError::Failed("That is not a Jira project key (such as ABC).".into()));
            }
            let connection = connection.ok_or_else(|| LookError::Failed("There is no Jira connection.".into()))?;
            let api = jira_api(services, &connection, false).await?;
            jira(&api, &connection.settings, &key, cursor).await
        }
    }
}

/// Keep what is new, oldest first, and move the cursor past it. `listed` is every ticket the look returned, as (id, created, value).
fn advance(cursor: Option<Cursor>, listed: Vec<(String, String, Value)>, etag: Option<String>) -> Found {
    let Some(cursor) = cursor else {
        // The first look: what is there now is history, not news.
        let seen = listed.iter().take(SEEN).map(|(id, _, _)| id.clone()).collect();
        return Found { tickets: Vec::new(), cursor: Cursor { since: now_text(), seen, etag } };
    };
    let since = at(&cursor.since);
    let mut fresh: Vec<(String, String, Value)> = listed
        .into_iter()
        .filter(|(id, created, _)| {
            !cursor.seen.contains(id) && at(created).zip(since).is_none_or(|(created, since)| created >= since)
        })
        .collect();
    fresh.sort_by_key(|(_, created, _)| at(created));
    // Only so many at once; what is left is found at the next look, because the cursor does not pass it.
    let more = fresh.len() > MAX_NEW;
    fresh.truncate(MAX_NEW);
    let newest = fresh
        .iter()
        .filter_map(|(_, created, _)| at(created).map(|t| (t, created.clone())))
        .max_by_key(|(t, _)| *t)
        .map(|(_, text)| text);
    let mut seen: Vec<String> = fresh.iter().map(|(id, _, _)| id.clone()).collect();
    seen.extend(cursor.seen.iter().cloned());
    seen.truncate(SEEN);
    let since = newest.unwrap_or(cursor.since);
    Found {
        tickets: fresh.into_iter().map(|(_, _, value)| value).collect(),
        // A validator would hide the tickets left for next time.
        cursor: Cursor { since, seen, etag: if more { None } else { etag } },
    }
}

fn labels(value: &Value, key: &str) -> Vec<String> {
    value
        .as_array()
        .map(|a| a.iter().filter_map(|l| l.as_str().or_else(|| l[key].as_str()).map(str::to_string)).take(20).collect())
        .unwrap_or_default()
}

fn ticket(source: &str, project: &str, id: &str, number: Value, v: &Value, fields: [&Value; 5]) -> Value {
    let [title, body, author, url, created] = fields;
    json!({
        "ticket": id,
        "source": source,
        "project": project,
        "number": number,
        "title": title.as_str().map(|t| clip(t, 300)),
        "body": body.as_str().map(|b| clip(b, BODY_CHARS)),
        "author": author,
        "labels": labels(&v["labels"], "name"),
        "url": url,
        "created_at": created,
    })
}

async fn github(api: &Api, repo: &str, cursor: Option<Cursor>) -> Result<Found, LookError> {
    let path = format!(
        "/repos/{repo}/issues{}",
        query(&[
            ("state", Some("all".into())),
            ("sort", Some("created".into())),
            ("direction", Some("desc".into())),
            ("per_page", Some("50".into()))
        ])
    );
    let etag = cursor.as_ref().and_then(|c| c.etag.clone());
    let extra: Vec<(&str, &str)> = etag.as_deref().map(|e| ("If-None-Match", e)).into_iter().collect();
    let reply = api.send_with(Method::GET, &path, &extra, None).await?;
    if reply.status == 304
        && let Some(cursor) = cursor
    {
        return Ok(Found { tickets: Vec::new(), cursor });
    }
    check(api, &reply, "the list of issues")?;
    let next_etag = reply.header("etag").map(str::to_string);
    let listed = reply
        .json()?
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        // GitHub lists pull requests among the issues.
        .filter(|v| v.get("pull_request").is_none())
        .map(|v| {
            let number = v["number"].as_u64().unwrap_or(0);
            let id = format!("github:{repo}#{number}");
            let created = v["created_at"].as_str().unwrap_or_default().to_string();
            let fields = [&v["title"], &v["body"], &v["user"]["login"], &v["html_url"], &v["created_at"]];
            (id.clone(), created, ticket("github", repo, &id, json!(number), v, fields))
        })
        .collect();
    Ok(advance(cursor, listed, next_etag))
}

async fn gitlab(api: &Api, repo: &str, cursor: Option<Cursor>) -> Result<Found, LookError> {
    let after = cursor.as_ref().map(|c| c.since.clone());
    let path = format!(
        "/projects/{}/issues{}",
        encode(repo),
        query(&[
            ("scope", Some("all".into())),
            ("order_by", Some("created_at".into())),
            // Oldest first after the cursor; the newest first on the first look, to remember what is already there.
            ("sort", Some(if after.is_some() { "asc" } else { "desc" }.into())),
            ("created_after", after),
            ("per_page", Some("50".into()))
        ])
    );
    let reply = api.send(Method::GET, &path, None, None).await?;
    check(api, &reply, "the list of issues")?;
    let listed = reply
        .json()?
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(|v| {
            let number = v["iid"].as_u64().unwrap_or(0);
            let id = format!("gitlab:{repo}#{number}");
            let created = v["created_at"].as_str().unwrap_or_default().to_string();
            let fields = [&v["title"], &v["description"], &v["author"]["username"], &v["web_url"], &v["created_at"]];
            (id.clone(), created, ticket("gitlab", repo, &id, json!(number), v, fields))
        })
        .collect();
    Ok(advance(cursor, listed, None))
}

/// Jira writes `2026-11-28T10:00:00.000+0100`; RFC 3339 wants a colon in the offset.
fn jira_time(text: &str) -> String {
    match text.len().checked_sub(5).map(|at| text.split_at(at)) {
        Some((rest, offset)) if offset.starts_with(['+', '-']) && !offset.contains(':') => {
            format!("{rest}{}:{}", &offset[..3], &offset[3..])
        }
        _ => text.to_string(),
    }
}

async fn jira(api: &Api, settings: &Value, key: &str, cursor: Option<Cursor>) -> Result<Found, LookError> {
    // Relative, so the account's time zone cannot shift the window; a margin covers the clocks and the rounding.
    let minutes = cursor
        .as_ref()
        .and_then(|c| at(&c.since))
        .map_or(24 * 60, |since| (OffsetDateTime::now_utc() - since).whole_minutes().clamp(0, 30 * 24 * 60) + 5);
    // The project is a checked key, so it cannot widen the query.
    let jql = format!("project = \"{key}\" AND created >= -{minutes}m ORDER BY created DESC");
    let body =
        json!({"jql": jql, "maxResults": 50, "fields": ["summary", "description", "reporter", "labels", "created"]});
    let reply = api.send(Method::POST, "/rest/api/3/search/jql", None, Some(&body)).await?;
    check(api, &reply, "the search for new issues")?;
    let site = settings["base_url"].as_str().unwrap_or_default().trim_end_matches('/').to_string();
    let listed = reply.json()?["issues"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .filter_map(|v| {
            let issue = v["key"].as_str()?;
            // Only issues of the project asked for, whatever came back.
            issue.strip_prefix(key)?.strip_prefix('-')?;
            let f = &v["fields"];
            let id = format!("jira:{issue}");
            let created = jira_time(f["created"].as_str().unwrap_or_default());
            let text = json!(adf_text(&f["description"]));
            let url = json!(format!("{site}/browse/{issue}"));
            let created_value = json!(created);
            let fields = [&f["summary"], &text, &f["reporter"]["displayName"], &url, &created_value];
            Some((id.clone(), created, ticket("jira", key, &id, json!(issue), f, fields)))
        })
        .collect();
    Ok(advance(cursor, listed, None))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn item(id: &str, created: &str) -> (String, String, Value) {
        (id.into(), created.into(), json!({"ticket": id}))
    }

    #[test]
    fn the_first_look_reports_nothing_and_later_ones_only_what_is_new_once() {
        let first = advance(None, vec![item("a", "2020-01-01T00:00:00Z")], Some("e1".into()));
        assert!(first.tickets.is_empty());
        let mut cursor = first.cursor;
        cursor.since = "2026-11-01T00:00:00Z".into();
        let listed = vec![
            item("c", "2026-11-03T00:00:00Z"),
            item("b", "2026-11-02T00:00:00.500Z"),
            item("old", "2026-10-31T00:00:00Z"),
            item("a", "2026-11-05T00:00:00Z"),
        ];
        let second = advance(Some(cursor), listed.clone(), Some("e2".into()));
        let ids: Vec<&str> = second.tickets.iter().map(|t| t["ticket"].as_str().unwrap()).collect();
        assert_eq!(ids, ["b", "c"], "oldest first; the one seen at the start and the older one are left out");
        assert_eq!(second.cursor.since, "2026-11-03T00:00:00Z");
        let third = advance(Some(second.cursor), listed, None);
        assert!(third.tickets.is_empty(), "each ticket once");
    }

    #[test]
    fn a_flood_is_taken_in_parts_without_losing_any() {
        let cursor = Cursor { since: "2026-11-01T00:00:00Z".into(), seen: vec![], etag: None };
        let listed: Vec<_> =
            (0..MAX_NEW + 5).map(|n| item(&format!("t{n}"), &format!("2026-11-02T00:{n:02}:00Z"))).collect();
        let first = advance(Some(cursor), listed.clone(), Some("e".into()));
        assert_eq!(first.tickets.len(), MAX_NEW);
        assert_eq!(first.cursor.etag, None, "the next look must not be told that nothing changed");
        let rest = advance(Some(first.cursor), listed, None);
        assert_eq!(rest.tickets.len(), 5);
    }

    #[test]
    fn jira_offsets_are_read() {
        assert!(at(&jira_time("2026-11-28T10:00:00.000+0100")).is_some());
        assert_eq!(jira_time("2026-11-28T10:00:00Z"), "2026-11-28T10:00:00Z");
    }
}
