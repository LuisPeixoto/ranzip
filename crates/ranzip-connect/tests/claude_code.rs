//! Approving a Claude Code program: the approval is for one exact path. Unix only (the stand-in is a script).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::sync::Arc;

use ranzip_connect::Connect;
use ranzip_core::{ExecutionId, Message, ModelGateway, ModelRequest};
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{EnvStore, ProviderKind, ProvidersConfig};
use ranzip_store::SqliteAccountStore;
use tokio_util::sync::CancellationToken;

fn new_connect() -> Connect {
    Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    )
}

fn program(dir: &Path, name: &str, mode: u32, body: &str) -> std::path::PathBuf {
    let path = dir.join(name);
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(mode)).unwrap();
    path
}

#[test]
fn what_is_not_a_program_is_refused_and_nothing_is_approved() {
    let dir = tempfile::tempdir().unwrap();
    let connect = new_connect();
    let plain = program(dir.path(), "plain", 0o644, "true");
    for path in [Path::new("claude"), Path::new("./claude"), Path::new("/no/such/claude"), dir.path(), plain.as_path()]
    {
        assert!(connect.approve_claude_code(path).is_err(), "{}", path.display());
    }
    let check = connect.executable_check();
    assert!(!check(plain.to_str().unwrap()));
}

#[test]
fn the_approval_is_for_one_path_and_can_be_taken_back() {
    let dir = tempfile::tempdir().unwrap();
    let connect = new_connect();
    let one = program(dir.path(), "one", 0o755, "true");
    let two = program(dir.path(), "two", 0o755, "true");
    let config = connect.approve_claude_code(&one).unwrap();
    assert_eq!(config.kind, ProviderKind::ClaudeCode);
    let approved = config.command.clone().unwrap();
    let check = connect.executable_check();
    assert!(check(&approved));
    assert!(!check(two.to_str().unwrap()), "another program is another approval");
    assert!(!check("/bin/sh"));
    connect.revoke_executable(&approved).unwrap();
    assert!(!check(&approved));
}

#[tokio::test]
async fn a_router_built_through_connect_runs_only_what_was_approved() {
    let dir = tempfile::tempdir().unwrap();
    let path = program(
        dir.path(),
        "claude",
        0o755,
        r#"cat >/dev/null
echo '{"type":"result","subtype":"success","is_error":false,"result":"hi from the stand-in","usage":{"input_tokens":1,"output_tokens":1}}'"#,
    );
    let connect = new_connect();
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"claude-code\"\nkind = \"claude-code\"\ncommand = \"{}\"\n",
        std::fs::canonicalize(&path).unwrap().display()
    ))
    .unwrap();
    let request = || ModelRequest {
        model: "claude-code/sonnet".into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hello")],
        ..ModelRequest::default()
    };
    let router = ranzip_connect::build_router(&config, &connect, None, false).unwrap();
    let refused = router.generate(request(), CancellationToken::new()).await.unwrap_err();
    assert!(refused.to_string().contains("not been approved"), "{refused}");

    connect.approve_claude_code(&path).unwrap();
    let answer = router.generate(request(), CancellationToken::new()).await.unwrap();
    assert_eq!(answer.text, "hi from the stand-in");
    assert_eq!(answer.provider.as_deref(), Some("claude-code"));
}
