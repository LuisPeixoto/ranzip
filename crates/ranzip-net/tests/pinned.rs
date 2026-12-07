//! The pinned download keeps only exactly what was asked for, and nothing else, whatever the server does.

use std::sync::Arc;
use std::time::Duration;

use ranzip_net::pinned::{self, Fetch, PinError, Size};
use sha2::{Digest, Sha256};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn sha(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

async fn server(route: &str, answer: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET")).and(path(route)).respond_with(answer).mount(&server).await;
    server
}

fn want<'a>(url: &'a str, sha256: &'a str, size: Size) -> Fetch<'a> {
    Fetch { url, sha256, size, follow: Arc::new(|_| false), timeout: Duration::from_secs(10) }
}

fn files_in(dir: &std::path::Path) -> Vec<String> {
    std::fs::read_dir(dir).map_or_else(
        |_| Vec::new(),
        |entries| entries.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect(),
    )
}

#[tokio::test]
async fn the_file_that_matches_is_kept_and_checked_again_later() {
    let body = b"exactly this".to_vec();
    let server = server("/a", ResponseTemplate::new(200).set_body_bytes(body.clone())).await;
    let dir = tempfile::tempdir().unwrap();
    let dest = dir.path().join("a.bin");
    let url = format!("{}/a", server.uri());
    let hash = sha(&body);
    pinned::fetch(&want(&url, &hash, Size::Exact(body.len() as u64)), &dest, &|_| {}).await.unwrap();
    assert_eq!(std::fs::read(&dest).unwrap(), body);
    assert_eq!(files_in(dir.path()), ["a.bin"], "no partial file is left");
    assert!(pinned::matches(&dest, &hash, body.len() as u64));
    std::fs::write(&dest, b"exactly that").unwrap();
    assert!(!pinned::matches(&dest, &hash, body.len() as u64), "a file changed on disk no longer matches");
}

#[tokio::test]
async fn anything_else_is_refused_and_nothing_is_kept() {
    let body = b"0123456789".to_vec();
    let dir = tempfile::tempdir().unwrap();
    let hash = sha(&body);
    let other = sha(b"something else");
    let cases: [(&str, ResponseTemplate, &str, Size); 5] = [
        ("wrong hash", ResponseTemplate::new(200).set_body_bytes(body.clone()), &other, Size::Exact(10)),
        ("declared size", ResponseTemplate::new(200).set_body_bytes(body.clone()), &hash, Size::Exact(9)),
        ("over the limit", ResponseTemplate::new(200).set_body_bytes(body.clone()), &hash, Size::AtMost(9)),
        ("a status", ResponseTemplate::new(503), &hash, Size::Exact(10)),
        (
            "a redirect that is not allowed",
            ResponseTemplate::new(302).insert_header("Location", "http://example.com/a"),
            &hash,
            Size::Exact(10),
        ),
    ];
    for (name, answer, sha256, size) in cases {
        let server = server("/a", answer).await;
        let url = format!("{}/a", server.uri());
        let error = pinned::fetch(&want(&url, sha256, size), &dir.path().join("a.bin"), &|_| {}).await.unwrap_err();
        let expected = match name {
            "wrong hash" => matches!(error, PinError::WrongHash),
            "declared size" => matches!(error, PinError::WrongSize),
            "over the limit" => matches!(error, PinError::TooLarge),
            "a status" => matches!(error, PinError::Status(503)),
            _ => matches!(error, PinError::Request { reason: "it was sent somewhere that is not allowed", .. }),
        };
        assert!(expected, "{name}: {error:?}");
        assert!(files_in(dir.path()).is_empty(), "{name}: {:?}", files_in(dir.path()));
    }
}

#[tokio::test]
async fn a_redirect_the_caller_allows_is_followed() {
    let body = b"moved".to_vec();
    let target = server("/b", ResponseTemplate::new(200).set_body_bytes(body.clone())).await;
    let location = format!("{}/b", target.uri());
    let first = server("/a", ResponseTemplate::new(302).insert_header("Location", location.as_str())).await;
    let dir = tempfile::tempdir().unwrap();
    let url = format!("{}/a", first.uri());
    let hash = sha(&body);
    let mut fetch = want(&url, &hash, Size::Exact(5));
    fetch.follow = Arc::new(|u| u.host_str() == Some("127.0.0.1"));
    pinned::fetch(&fetch, &dir.path().join("b.bin"), &|_| {}).await.unwrap();
    assert_eq!(std::fs::read(dir.path().join("b.bin")).unwrap(), body);
}

#[tokio::test]
async fn a_server_that_is_not_there_is_said_without_its_address() {
    let dir = tempfile::tempdir().unwrap();
    let error = pinned::fetch(&want("http://127.0.0.1:9/a", &sha(b""), Size::Exact(0)), &dir.path().join("a"), &|_| {})
        .await
        .unwrap_err();
    let PinError::Request { reason, detail } = &error else { panic!("{error:?}") };
    assert_eq!(*reason, "the server could not be reached");
    assert!(!detail.contains("127.0.0.1"), "{detail}");
}

#[tokio::test]
async fn a_download_is_bounded() {
    let server = server("/a", ResponseTemplate::new(200).set_body_bytes(vec![7u8; 100])).await;
    let url = format!("{}/a", server.uri());
    let none: pinned::Follow = Arc::new(|_| false);
    assert_eq!(pinned::download(&url, none.clone(), 100).await.unwrap().len(), 100);
    assert!(matches!(pinned::download(&url, none, 99).await.unwrap_err(), PinError::TooLarge));
}
