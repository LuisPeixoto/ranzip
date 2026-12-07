//! `web.search` and `web.read`: look things up on the web (ADR-0095).
//!
//! Both go through the same checked fetch as `http.get`: a host a person granted (`network http:<host>`), HTTPS, a name that resolves to
//! a public address, redirects checked at every hop, and credentials that come from a connection and never from a call. Searching uses a
//! service a person connected (Brave Search or Tavily, an HTTP connection to its host with the key kept in the keychain), and reading
//! turns a page into text. A query leaves this computer, so the host of the search service has to be granted like any other.

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    Action, ConnectionKind, IntegrationStore, Permission, Tool, ToolAnnotations, ToolContext, ToolError, ToolSpec,
    redact_text,
};
use ranzip_providers::SecretStore;
use reqwest::{Method, Url};
use serde_json::{Value, json};

use crate::http_tools::{Env, MAX_CHARS, Request, base_spec, failed, fetch, parse_url, short};

/// The search services Ranzip knows how to ask, by the host of their API.
const SERVICES: &[(&str, &str)] = &[("api.search.brave.com", "brave"), ("api.tavily.com", "tavily")];
/// The longest query.
pub const MAX_QUERY: usize = 400;
/// The most results one search returns.
pub const MAX_RESULTS: usize = 10;
/// How many results one search returns when `count` is left out.
pub const DEFAULT_RESULTS: usize = 5;
/// The longest title kept for a result, in characters.
const TITLE_CHARS: usize = 200;
/// The longest snippet kept for a result, in characters.
const SNIPPET_CHARS: usize = 500;
/// What of a page is read before it is turned into text.
const PAGE_CHARS: usize = 2_000_000;
/// The width the text of a page is wrapped at (wide, so lines are not broken for no reason).
const TEXT_WIDTH: usize = 100;

fn cut(text: &str, chars: usize) -> String {
    let mut kept: String = text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).take(chars).collect();
    if text.chars().count() > chars {
        kept.push('…');
    }
    kept.trim().to_string()
}

/// A result's address, when it is one a person could open: http or https, with a host and no credentials.
fn usable(url: &str) -> Option<String> {
    let parsed = Url::parse(url).ok()?;
    (matches!(parsed.scheme(), "http" | "https")
        && parsed.host_str().is_some()
        && parsed.username().is_empty()
        && parsed.password().is_none())
    .then(|| parsed.to_string())
}

/// The results of a search as every service gives them, in one shape.
fn results_of(provider: &str, body: &Value, count: usize) -> Vec<Value> {
    let (list, snippet) = match provider {
        "brave" => (body["web"]["results"].as_array(), "description"),
        _ => (body["results"].as_array(), "content"),
    };
    list.into_iter()
        .flatten()
        .filter_map(|item| {
            let url = usable(item["url"].as_str()?)?;
            Some(json!({
                "title": cut(item["title"].as_str().unwrap_or(""), TITLE_CHARS),
                "url": url,
                "snippet": cut(item[snippet].as_str().unwrap_or(""), SNIPPET_CHARS),
            }))
        })
        .take(count)
        .collect()
}

/// The `web.search` tool.
pub struct WebSearch {
    env: Arc<Env>,
    spec: ToolSpec,
}

/// The `web.read` tool.
pub struct WebRead {
    env: Arc<Env>,
    spec: ToolSpec,
}

/// `web.search` and `web.read`.
pub fn web_tools(store: Arc<dyn IntegrationStore>, secrets: Arc<dyn SecretStore>) -> Vec<Arc<dyn Tool>> {
    let env = Arc::new(Env::new(store, secrets));
    let mut search = base_spec(
        "web.search",
        "Search the web",
        "Searches the web with the search service a person connected and returns the title, address and a snippet of each result. The query is sent to that service, so keep it free of anything private. Open a result with web.read.",
        json!({"type": "object", "properties": {
            "query": {"type": "string", "minLength": 1, "maxLength": MAX_QUERY, "description": "What to look for."},
            "count": {"type": "integer", "minimum": 1, "maximum": MAX_RESULTS, "description": "How many results (5 if left out)."}
        }, "required": ["query"], "additionalProperties": false}),
    );
    search.annotations = ToolAnnotations { read_only: true, destructive: false, idempotent: true, open_world: true };
    let mut read = base_spec(
        "web.read",
        "Read a web page",
        "Reads a web page and returns its text: HTML is turned into plain text, other text is returned as it is. Only hosts a person granted can be reached, over HTTPS.",
        json!({"type": "object", "properties": {
            "url": {"type": "string", "minLength": 1, "maxLength": 2048, "description": "The https address of the page."},
            "max_chars": {"type": "integer", "minimum": 1, "maximum": MAX_CHARS, "description": "The most characters of text to return."}
        }, "required": ["url"], "additionalProperties": false}),
    );
    read.annotations = ToolAnnotations { read_only: true, destructive: false, idempotent: true, open_world: true };
    vec![Arc::new(WebSearch { env: env.clone(), spec: search }), Arc::new(WebRead { env, spec: read })]
}

#[async_trait]
impl Tool for WebSearch {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        let query = args.get("query")?.as_str()?;
        Some(format!("Search the web for “{}”", redact_text(&cut(query, 120))))
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let object = args.as_object().ok_or_else(|| failed("The arguments are not an object."))?;
        if let Some(unknown) = object.keys().find(|k| !matches!(k.as_str(), "query" | "count")) {
            return Err(failed(format!("`{unknown}` is not something web.search takes.")));
        }
        let query = object.get("query").and_then(Value::as_str).unwrap_or_default().trim().to_string();
        if query.is_empty() || query.chars().count() > MAX_QUERY || query.chars().any(char::is_control) {
            return Err(failed(format!("`query` is text of 1 to {MAX_QUERY} characters, on one line.")));
        }
        let count = match object.get("count") {
            None | Some(Value::Null) => DEFAULT_RESULTS,
            Some(value) => match value.as_u64() {
                Some(n) if (1..=MAX_RESULTS as u64).contains(&n) => n as usize,
                _ => return Err(failed(format!("`count` is a whole number from 1 to {MAX_RESULTS}."))),
            },
        };
        // The service is the one a person connected, found by the host of its API; one the run may not reach is not used.
        let connections = self.env.connections(&ctx.tenant).await?;
        let mut unreachable = None;
        let mut chosen = None;
        for (host, provider) in SERVICES {
            let connected = connections.iter().any(|c| {
                c.kind == ConnectionKind::Http
                    && c.has_secret
                    && c.settings["host"].as_str().is_some_and(|h| h.eq_ignore_ascii_case(host))
            });
            if !connected {
                continue;
            }
            if ctx.grants.allows(&Permission::new(Action::Network, format!("http:{host}"))) {
                chosen = Some((*host, *provider));
                break;
            }
            unreachable.get_or_insert(*host);
        }
        let Some((host, provider)) = chosen else {
            return Err(failed(match unreachable {
                Some(host) => format!(
                    "This execution has no permission to reach {host}, the search service. A person can grant it with `network http:{host}`."
                ),
                None => "No search service is connected. A person can connect Brave Search (api.search.brave.com, key in the header X-Subscription-Token) or Tavily (api.tavily.com) in Settings.".into(),
            }));
        };
        let request = if provider == "brave" {
            let mut url = Url::parse("https://api.search.brave.com/res/v1/web/search").expect("a fixed address");
            url.query_pairs_mut().append_pair("q", &query).append_pair("count", &count.to_string());
            Request {
                method: Method::GET,
                url,
                headers: vec![("Accept".into(), "application/json".into())],
                body: None,
            }
        } else {
            let body = json!({"query": query, "max_results": count, "search_depth": "basic", "include_answer": false, "include_raw_content": false});
            Request {
                method: Method::POST,
                url: Url::parse("https://api.tavily.com/search").expect("a fixed address"),
                headers: vec![
                    ("Content-Type".into(), "application/json".into()),
                    ("Accept".into(), "application/json".into()),
                ],
                body: Some(body.to_string().into_bytes()),
            }
        };
        let reply = fetch(&self.env, ctx, request, false, MAX_CHARS).await?;
        let status = reply["status"].as_u64().unwrap_or(0);
        if status == 401 || status == 403 {
            return Err(failed(format!(
                "{host} refused the key of the connection ({status}). A person has to check it in Settings."
            )));
        }
        if status == 429 {
            return Err(ToolError::Retryable(format!(
                "{host} says there have been too many searches ({status}). Try again in a moment."
            )));
        }
        if !(200..300).contains(&status) {
            return Err(failed(format!("{host} answered {status}.")));
        }
        let body: Value = serde_json::from_str(reply["body"].as_str().unwrap_or(""))
            .map_err(|_| failed(format!("{host} did not answer with results.")))?;
        let results = results_of(provider, &body, count);
        Ok(json!({"provider": provider, "query": query, "count": results.len(), "results": results}))
    }
}

/// A page's text: HTML turned into plain text, anything else as it is.
fn page_text(content_type: &str, body: &str) -> String {
    let start: String = body.trim_start().chars().take(15).collect::<String>().to_ascii_lowercase();
    let html = content_type.to_ascii_lowercase().contains("html")
        || start.starts_with("<!doctype html")
        || start.starts_with("<html");
    if !html {
        return body.to_string();
    }
    html2text::from_read(body.as_bytes(), TEXT_WIDTH).unwrap_or_else(|_| body.to_string())
}

#[async_trait]
impl Tool for WebRead {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        parse_url(args).ok().map(|u| format!("Read {}", short(&u)))
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let object = args.as_object().ok_or_else(|| failed("The arguments are not an object."))?;
        if let Some(unknown) = object.keys().find(|k| !matches!(k.as_str(), "url" | "max_chars")) {
            return Err(failed(format!("`{unknown}` is not something web.read takes.")));
        }
        let wanted = match object.get("max_chars") {
            None | Some(Value::Null) => 20_000,
            Some(value) => match value.as_u64() {
                Some(n) if (1..=MAX_CHARS as u64).contains(&n) => n as usize,
                _ => return Err(failed(format!("`max_chars` is a whole number from 1 to {MAX_CHARS}."))),
            },
        };
        let request = Request {
            method: Method::GET,
            url: parse_url(&args)?,
            headers: vec![("Accept".into(), "text/html, text/plain;q=0.9, */*;q=0.1".into())],
            body: None,
        };
        let reply = fetch(&self.env, ctx, request, true, PAGE_CHARS).await?;
        let status = reply["status"].as_u64().unwrap_or(0);
        if !(200..300).contains(&status) {
            return Err(failed(format!("The page answered {status}.")));
        }
        let Some(body) = reply["body"].as_str() else {
            return Err(failed(reply["note"].as_str().unwrap_or("The page is not text.").to_string()));
        };
        let text = page_text(reply["headers"]["content-type"].as_str().unwrap_or(""), body);
        let all = text.chars().count();
        let kept: String = text.chars().take(wanted).collect();
        Ok(json!({
            "url": reply["url"],
            "status": status,
            "text": redact_text(kept.trim()),
            "truncated": all > wanted || reply["truncated"].as_bool().unwrap_or(false),
            "chars": all,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn results_of_either_service_come_in_one_shape_with_only_addresses_a_person_could_open() {
        let brave = json!({"web": {"results": [
            {"title": "Rust", "url": "https://www.rust-lang.org/", "description": "A language.\u{7}"},
            {"title": "Bad", "url": "javascript:alert(1)", "description": "no"},
            {"title": "Secret", "url": "https://user:pw@example.com/", "description": "no"},
            {"title": "Docs", "url": "https://doc.rust-lang.org/book/", "description": "The book"}
        ]}});
        let found = results_of("brave", &brave, 5);
        assert_eq!(found.len(), 2);
        assert_eq!(found[0], json!({"title": "Rust", "url": "https://www.rust-lang.org/", "snippet": "A language."}));
        let tavily = json!({"results": [{"title": "T", "url": "https://tavily.example/a", "content": "text"}]});
        assert_eq!(results_of("tavily", &tavily, 5)[0]["snippet"], "text");
        assert_eq!(results_of("brave", &brave, 1).len(), 1, "no more than asked");
        assert!(results_of("brave", &json!({}), 5).is_empty() && results_of("tavily", &json!([]), 5).is_empty());
        let long =
            json!({"results": [{"title": "t".repeat(900), "url": "https://a.example/", "content": "c".repeat(2000)}]});
        let one = &results_of("tavily", &long, 1)[0];
        assert!(one["title"].as_str().unwrap().chars().count() <= TITLE_CHARS + 1);
        assert!(one["snippet"].as_str().unwrap().chars().count() <= SNIPPET_CHARS + 1);
    }

    #[test]
    fn a_page_of_html_is_read_as_text_and_other_text_as_it_is() {
        let html = "<html><head><title>T</title><script>evil()</script></head><body><h1>Heading</h1><p>Some <b>bold</b> words.</p></body></html>";
        let text = page_text("text/html; charset=utf-8", html);
        assert!(text.contains("Heading") && text.contains("bold") && !text.contains("<b>"), "{text}");
        assert!(!text.contains("evil()"), "scripts are not text: {text}");
        assert_eq!(page_text("text/plain", "<b>plain</b>"), "<b>plain</b>");
        assert!(page_text("", "<!DOCTYPE html><p>no header</p>").contains("no header"));
    }
}
