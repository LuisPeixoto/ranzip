//! A key printed by a command: what is refused comes first, then what works. These tests use `sh`, so they are Unix-only.
#![cfg(unix)]

use std::sync::Arc;
use std::time::{Duration, Instant};

use ranzip_connect::command::{self, Limits};
use ranzip_connect::{Connect, ConnectError};
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{EnvStore, ProvidersConfig};
use ranzip_store::SqliteAccountStore;

fn argv(parts: &[&str]) -> Vec<String> {
    parts.iter().map(|p| p.to_string()).collect()
}

fn connect() -> Connect {
    Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    )
    .with_command_limits(Limits {
        timeout: Duration::from_millis(1_500),
        max_output: 256,
        keep: Duration::from_secs(60),
    })
}

fn sh(script: &str) -> Vec<String> {
    argv(&["sh", "-c", script])
}

#[test]
fn a_command_line_that_cannot_be_run_is_refused_before_anything_runs() {
    assert!(command::validate(&[]).is_err());
    assert!(command::validate(&argv(&["  "])).is_err());
    assert!(command::validate(&vec!["x".to_string(); 17]).is_err(), "too many arguments");
    assert!(command::validate(&argv(&["x", &"a".repeat(513)])).is_err(), "an argument that is too long");
    assert!(command::validate(&argv(&["x\0y"])).is_err(), "a NUL");
}

#[test]
fn a_command_that_was_not_approved_does_not_run_and_is_shown_for_approval() {
    let marker = tempfile::tempdir().unwrap().keep().join("ran");
    let connect = connect();
    let line = sh(&format!("touch {}; echo sk-test-0123456789", marker.display()));
    let error = connect.connect_command("anthropic", "vault", &line, false, true).unwrap_err();
    match error {
        ConnectError::NeedsApproval { command, hash } => {
            assert!(command.contains("touch"), "the person is shown the command: {command}");
            assert_eq!(hash, command::hash(&line));
        }
        other => panic!("expected an approval to be asked, got {other}"),
    }
    assert!(!marker.exists(), "asking for approval ran nothing");
    assert!(connect.list(None).unwrap().is_empty(), "and made no account");
}

#[test]
fn changing_one_argument_asks_again_and_an_approval_is_for_one_provider() {
    let connect = connect();
    let first = sh("echo sk-test-0123456789");
    connect.connect_command("anthropic", "a", &first, true, true).unwrap();
    // The same command again needs no new approval for the same provider...
    connect.connect_command("anthropic", "b", &first, false, false).unwrap();
    // ...but another provider does not inherit it, and neither does a changed command.
    assert!(matches!(
        connect.connect_command("openai", "a", &first, false, true),
        Err(ConnectError::NeedsApproval { .. })
    ));
    let changed = sh("echo sk-test-0123456780");
    assert!(matches!(
        connect.connect_command("anthropic", "c", &changed, false, false),
        Err(ConnectError::NeedsApproval { .. })
    ));
    assert_ne!(command::hash(&argv(&["a b"])), command::hash(&argv(&["a", "b"])), "the split of the words matters");
}

#[test]
fn a_revoked_command_stops_working_until_it_is_approved_again() {
    let connect = connect();
    let account = connect.connect_command("anthropic", "vault", &sh("echo sk-test-0123456789"), true, true).unwrap();
    let secrets = connect.secrets();
    assert!(secrets.present("anthropic").unwrap());
    connect.revoke_command(&account.id).unwrap();
    let error = secrets.get("anthropic").unwrap_err();
    assert!(error.to_string().contains("not approved"), "{error}");
    assert!(secrets.present("anthropic").is_err());
}

#[test]
fn a_slow_command_is_stopped_and_does_not_outlive_the_call() {
    let started = Instant::now();
    let error = command::run(
        &sh("sleep 30; echo sk-test-0123456789"),
        &Limits { timeout: Duration::from_millis(300), ..Limits::default() },
    )
    .unwrap_err();
    assert!(error.to_string().contains("did not print a key within"), "{error}");
    assert!(started.elapsed() < Duration::from_secs(5), "it did not wait for the command to finish");
}

#[test]
fn output_that_is_too_large_empty_or_not_a_key_is_refused_without_printing_it() {
    let limits = Limits { timeout: Duration::from_secs(3), max_output: 64, ..Limits::default() };
    let big = command::run(&sh("yes sk-test-0123456789 | head -c 100000"), &limits).unwrap_err();
    assert!(big.to_string().contains("printed more than 64 bytes"), "{big}");
    let empty = command::run(&sh("echo; echo"), &limits).unwrap_err();
    assert!(empty.to_string().contains("printed no key"), "{empty}");
    let spaced = command::run(&sh("echo 'my secret value with spaces'"), &limits).unwrap_err();
    assert!(spaced.to_string().contains("is not a key"), "{spaced}");
    assert!(!spaced.to_string().contains("spaces"), "what it printed stays out of the error: {spaced}");
    let missing = command::run(&argv(&["/no/such/program-ranzip"]), &limits).unwrap_err();
    assert!(missing.to_string().contains("could not be started"), "{missing}");
}

#[test]
fn the_command_gets_a_minimal_environment_and_no_input() {
    // Whatever the parent had is not passed on: only the few variables a program needs to find itself.
    let limits = Limits { timeout: Duration::from_secs(3), max_output: 256, ..Limits::default() };
    let count = command::run(&sh("env | wc -l | tr -d ' '"), &limits).unwrap();
    assert!(count.expose().parse::<u32>().unwrap() <= 12, "only a handful of variables: {}", count.expose());
    let input = command::run(&sh("cat >/dev/null; echo sk-test-0123456789"), &limits).unwrap();
    assert_eq!(input.expose(), "sk-test-0123456789", "reading input ends at once: there is none");
}

#[test]
fn the_first_line_is_the_key_and_it_is_kept_for_a_while() {
    let counter = tempfile::tempdir().unwrap().keep().join("count");
    let connect = connect();
    let line = sh(&format!("echo x >> {}; echo sk-test-0123456789; echo ignored", counter.display()));
    connect.connect_command("anthropic", "vault", &line, true, true).unwrap();
    let secrets = connect.secrets();
    assert_eq!(secrets.get("anthropic").unwrap().unwrap().expose(), "sk-test-0123456789");
    assert_eq!(secrets.get("anthropic").unwrap().unwrap().expose(), "sk-test-0123456789");
    let runs = std::fs::read_to_string(&counter).unwrap().lines().count();
    assert_eq!(runs, 1, "the second call used the key kept in memory");
}

#[test]
fn providers_toml_has_no_place_for_a_command() {
    let error = ProvidersConfig::parse(
        "[[provider]]\nname = \"p\"\nkind = \"openai-chat\"\napi_key_command = [\"echo\", \"x\"]\n",
    )
    .unwrap_err();
    assert!(error.contains("unknown field"), "{error}");
}
