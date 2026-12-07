//! The Claude Code provider against a stand-in program that speaks Claude Code's stream. Unix only (the stand-in is a script).
#![cfg(unix)]

use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use ranzip_core::{
    Effort, ExecutionId, FinishReason, GenerationParams, Message, ModelErrorKind, ModelGateway, ModelRequest,
    ToolDefinition,
};
use ranzip_providers::adapter::Discover;
use ranzip_providers::claude_code::{ClaudeCodeGateway, arguments, valid_command, valid_model};
use ranzip_providers::{Catalog, ProvidersConfig};
use tokio_util::sync::CancellationToken;

fn script(dir: &Path, body: &str) -> PathBuf {
    let path = dir.join("claude");
    std::fs::write(&path, format!("#!/bin/sh\n{body}\n")).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path
}

fn gateway(path: &Path, approved: bool) -> ClaudeCodeGateway {
    let flag = Arc::new(AtomicBool::new(approved));
    ClaudeCodeGateway::new(
        "claude-code",
        path.to_str().unwrap(),
        Arc::new(move |_| flag.load(Ordering::SeqCst)),
        Arc::new(Catalog::empty()),
    )
    .unwrap()
}

fn request(text: &str) -> ModelRequest {
    ModelRequest {
        model: "sonnet".into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::system("Be brief."), Message::user(text)],
        ..ModelRequest::default()
    }
}

const GOOD: &str = r#"cat > "$0.stdin"
printf '%s\n' "$@" > "$0.args"
pwd > "$0.cwd"
env > "$0.env"
echo '{"type":"system","subtype":"init"}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"thinking_delta","thinking":"hmm"}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"Hel"}}}'
echo '{"type":"stream_event","event":{"type":"content_block_delta","index":0,"delta":{"type":"text_delta","text":"lo"}}}'
echo '{"type":"result","subtype":"success","is_error":false,"result":"Hello","stop_reason":"end_turn","total_cost_usd":0.5,"usage":{"input_tokens":7,"output_tokens":3,"cache_read_input_tokens":2,"cache_creation_input_tokens":1,"output_tokens_details":{"thinking_tokens":1}}}'"#;

#[test]
fn what_cannot_be_run_is_refused_when_the_provider_is_made() {
    assert!(!valid_command("claude") && !valid_command("./claude") && !valid_command("") && !valid_command("/a\nb"));
    assert!(valid_command("/usr/local/bin/claude"));
    for bad in ["", "-x", "a b", "a;b", "$(x)", &"m".repeat(81)] {
        assert!(!valid_model(bad), "{bad:?}");
    }
    assert!(valid_model("sonnet") && valid_model("claude-sonnet-5-5") && valid_model("opus[1m]"));
    assert!(ClaudeCodeGateway::new("c", "relative/claude", Arc::new(|_| true), Arc::new(Catalog::empty())).is_err());
    let toml = |extra: &str| format!("[[provider]]\nname = \"c\"\nkind = \"claude-code\"\n{extra}");
    assert!(ProvidersConfig::parse(&toml("")).unwrap_err().contains("needs its command"));
    assert!(ProvidersConfig::parse(&toml("command = \"claude\"\n")).unwrap_err().contains("absolute path"));
    let other = "[[provider]]\nname = \"o\"\nkind = \"openai-chat\"\nbase_url = \"https://x.example/v1\"\ncommand = \"/bin/sh\"\n";
    assert!(ProvidersConfig::parse(other).unwrap_err().contains("only for claude-code"));
    ProvidersConfig::parse(&toml("command = \"/usr/local/bin/claude\"\n")).expect("an absolute path is enough");
}

#[tokio::test]
async fn a_program_that_was_not_approved_is_never_run() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let path = script(dir.path(), &format!("touch {}\necho '{{}}'", marker.display()));
    let error = gateway(&path, false).generate(request("hi"), CancellationToken::new()).await.unwrap_err();
    assert_eq!(error.kind(), ModelErrorKind::Auth);
    assert!(error.to_string().contains("not been approved"), "{error}");
    assert!(!marker.exists(), "nothing ran");
}

#[tokio::test]
async fn requests_that_cannot_be_answered_are_refused_before_anything_runs() {
    let dir = tempfile::tempdir().unwrap();
    let marker = dir.path().join("ran");
    let path = script(dir.path(), &format!("touch {}", marker.display()));
    let gateway = gateway(&path, true);
    let mut bad_model = request("hi");
    bad_model.model = "--dangerously-skip-permissions".into();
    assert_eq!(
        gateway.generate(bad_model, CancellationToken::new()).await.unwrap_err().kind(),
        ModelErrorKind::Invalid
    );
    let mut with_tools = request("hi");
    with_tools.tools = vec![ToolDefinition {
        id: "x".into(),
        description: "x".into(),
        input_schema: serde_json::json!({"type": "object"}),
    }];
    let error = gateway.generate(with_tools, CancellationToken::new()).await.unwrap_err();
    assert!(error.to_string().contains("text only"), "{error}");
    let mut empty = request("");
    empty.messages.truncate(1);
    assert_eq!(gateway.generate(empty, CancellationToken::new()).await.unwrap_err().kind(), ModelErrorKind::Invalid);
    assert!(!marker.exists());
}

#[test]
fn the_arguments_switch_everything_off_and_pass_the_model_and_effort() {
    let args = arguments("opus", "Be brief.", Some(Effort::High));
    let joined = args.join(" ");
    for flag in [
        "-p",
        "--no-session-persistence",
        "--strict-mcp-config",
        "--disable-slash-commands",
        "--include-partial-messages",
    ] {
        assert!(args.iter().any(|a| a == flag), "{flag}");
    }
    let at = |name: &str| args.iter().position(|a| a == name).unwrap();
    assert_eq!(args[at("--tools") + 1], "", "no tools");
    assert_eq!(args[at("--setting-sources") + 1], "", "no settings");
    assert_eq!(args[at("--model") + 1], "opus");
    assert_eq!(args[at("--effort") + 1], "high");
    assert_eq!(args[at("--system-prompt") + 1], "Be brief.");
    assert!(!joined.contains("--dangerously") && !joined.contains("--allowedTools"));
    assert!(
        arguments("opus", " ", None).join(" ").contains("Do not use tools"),
        "a default when there is no system prompt"
    );
}

#[tokio::test]
async fn an_approved_program_answers_in_text_alone_in_an_empty_folder_with_a_minimal_environment() {
    let dir = tempfile::tempdir().unwrap();
    let path = script(dir.path(), GOOD);
    let texts = Arc::new(parking_lot::Mutex::new(Vec::<String>::new()));
    struct Sink(Arc<parking_lot::Mutex<Vec<String>>>);
    impl ranzip_core::TextSink for Sink {
        fn text(&self, piece: &str) {
            self.0.lock().push(piece.to_string());
        }
        fn reasoning(&self, _piece: &str) {}
        fn reset(&self) {}
    }
    let mut asked = request("what is up?");
    asked.params = GenerationParams { max_output_tokens: None, effort: Some(Effort::Low) };
    let response = gateway(&path, true)
        .generate_live(asked, CancellationToken::new(), Arc::new(Sink(texts.clone())))
        .await
        .unwrap();
    assert_eq!(response.text, "Hello");
    assert_eq!(*texts.lock(), ["Hel", "lo"], "the text arrived as it was written");
    assert_eq!(response.reasoning.as_deref(), Some("hmm"));
    assert_eq!(response.finish, FinishReason::Stop);
    assert_eq!(
        (
            response.usage.input_tokens,
            response.usage.output_tokens,
            response.usage.cache_read_tokens,
            response.usage.cache_write_tokens
        ),
        (7, 3, 2, 1)
    );
    assert_eq!(response.usage.cost_micros, 0, "the cost is the subscription's, so no price is known");
    assert!(response.tool_calls.is_empty());

    assert_eq!(
        std::fs::read_to_string(format!("{}.stdin", path.display())).unwrap(),
        "what is up?",
        "the question arrives on stdin"
    );
    let args = std::fs::read_to_string(format!("{}.args", path.display())).unwrap();
    assert!(
        args.contains("--strict-mcp-config")
            && args.contains("--no-session-persistence")
            && args.contains("--effort\nlow"),
        "{args}"
    );
    let cwd = std::fs::read_to_string(format!("{}.cwd", path.display())).unwrap();
    assert!(cwd.trim().contains("ranzip-claude-"), "an empty folder of its own: {cwd}");
    assert!(!Path::new(cwd.trim()).exists(), "and it is gone after the call");
    let env = std::fs::read_to_string(format!("{}.env", path.display())).unwrap();
    assert!(
        !env.contains("CARGO_MANIFEST_DIR") && !env.contains("Ranzip"),
        "nothing of the parent's environment but what it needs:\n{env}"
    );
    assert!(env.contains("PATH="), "it can still find programs");
}

#[tokio::test]
async fn failures_of_the_program_become_errors_of_the_right_kind_without_secrets() {
    let dir = tempfile::tempdir().unwrap();
    let cases = [
        (
            r#"echo '{"type":"result","subtype":"success","is_error":true,"result":"You have reached your usage limit"}'"#,
            ModelErrorKind::RateLimited,
        ),
        (
            r#"echo '{"type":"result","subtype":"success","is_error":true,"result":"Please log in to continue"}'"#,
            ModelErrorKind::Auth,
        ),
        (r#"echo 'not json at all'; echo 'oops sk-abcdefghijklmnopqrstuvwx' >&2; exit 3"#, ModelErrorKind::Unavailable),
    ];
    for (body, kind) in cases {
        let path = script(dir.path(), body);
        let error = gateway(&path, true).generate(request("hi"), CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        assert!(!error.to_string().contains("sk-abcdefghijklmnopqrstuvwx"), "{error}");
    }
}

#[tokio::test]
async fn a_program_that_never_answers_is_stopped_when_the_call_is_cancelled() {
    let dir = tempfile::tempdir().unwrap();
    let path = script(dir.path(), "echo $$ > \"$0.pid\"\nsleep 60");
    let cancel = CancellationToken::new();
    let stopper = cancel.clone();
    tokio::spawn(async move {
        tokio::time::sleep(std::time::Duration::from_millis(400)).await;
        stopper.cancel();
    });
    let started = std::time::Instant::now();
    let error = gateway(&path, true).generate(request("hi"), cancel).await.unwrap_err();
    assert!(matches!(error, ranzip_core::ModelError::Cancelled));
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    let pid = std::fs::read_to_string(format!("{}.pid", path.display())).unwrap().trim().to_string();
    tokio::time::sleep(std::time::Duration::from_millis(300)).await;
    let alive = std::process::Command::new("kill")
        .args(["-0", &pid])
        .stderr(std::process::Stdio::null())
        .status()
        .unwrap()
        .success();
    assert!(!alive, "the program did not outlive the call");
}

#[tokio::test]
async fn a_line_longer_than_ranzip_reads_is_refused() {
    let dir = tempfile::tempdir().unwrap();
    let path = script(dir.path(), "head -c 2000000 /dev/zero | tr '\\0' 'a'; echo");
    let error = gateway(&path, true).generate(request("hi"), CancellationToken::new()).await.unwrap_err();
    assert!(error.to_string().contains("longer than Ranzip reads"), "{error}");
}

#[tokio::test]
async fn the_models_are_aliases_that_cannot_use_tools() {
    let dir = tempfile::tempdir().unwrap();
    let path = script(dir.path(), "true");
    let models = gateway(&path, true).discover(&CancellationToken::new()).await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["haiku", "opus", "sonnet"]);
    assert!(models.iter().all(|m| !m.tools && m.price.is_none()));
}
