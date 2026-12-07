//! A sign-in to a server on this computer does not go through a proxy. Its own test binary, because it sets the proxy
//! variables for the whole process.

use std::sync::Arc;
use std::time::Duration;

use ranzip_core::{ManualClock, Timestamp};
use ranzip_mcp::{BrowserOpener, OAuthClient, OAuthSettings, Vault};
use ranzip_providers::MemoryStore;
use reqwest::Url;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

struct NoBrowser;

impl BrowserOpener for NoBrowser {
    fn open(&self, _url: &str) -> Result<(), String> {
        Err("no browser in this test".into())
    }
}

#[tokio::test]
async fn the_challenge_of_a_server_on_this_computer_is_asked_directly() {
    // SAFETY: this binary has this one test, and the variables are set before any client reads them.
    unsafe {
        // Nothing listens there: a request sent to this proxy never arrives.
        std::env::set_var("HTTP_PROXY", "http://127.0.0.1:9");
        std::env::set_var("ALL_PROXY", "http://127.0.0.1:9");
        std::env::remove_var("NO_PROXY");
        std::env::remove_var("no_proxy");
    }
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/mcp"))
        .respond_with(ResponseTemplate::new(401).insert_header("WWW-Authenticate", "Bearer"))
        .mount(&server)
        .await;
    let vault = Vault::new(Arc::new(MemoryStore::new()), "mcp.proxy");
    let client = OAuthClient::new(vault, Arc::new(ManualClock::new(Timestamp(1)))).unwrap();
    let url = Url::parse(&format!("{}/mcp", server.uri())).unwrap();
    // The sign-in fails later (this server publishes no metadata); what matters is where its first request went.
    let _ = tokio::time::timeout(
        Duration::from_secs(30),
        client.login(&url, &OAuthSettings::default(), &NoBrowser, &CancellationToken::new()),
    )
    .await;
    let received = server.received_requests().await.unwrap();
    assert!(received.iter().any(|r| r.url.path() == "/mcp"), "the challenge went to the server, not to the proxy");
}
