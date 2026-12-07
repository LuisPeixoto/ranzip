//! A real build and test through `exec.run`: a small crate, `cargo test` in the operating system's sandbox with no network, caches and
//! build output in the folder of caches and nothing in the copy (ADR-0094). Skipped where there is no `cargo` or no confinement.
#![cfg(any(target_os = "macos", target_os = "linux"))]

use std::path::PathBuf;

use ranzip_core::{ExecutionId, Grants, TenantId, ToolCallId, ToolContext};
use ranzip_sandbox::{ExecConfig, confine::find_program, exec_tools};
use serde_json::json;

fn context(root: PathBuf) -> ToolContext {
    ToolContext {
        execution_id: ExecutionId::new(),
        root: None,
        tenant: TenantId::local(),
        call_id: ToolCallId("c".into()),
        grants: Grants::none(),
        cancel: tokio_util::sync::CancellationToken::new(),
        workspace_root: Some(root),
        conversation: None,
        agent: None,
        host: None,
    }
}

#[tokio::test]
async fn cargo_test_builds_and_runs_a_crate_in_the_sandbox_with_the_network_off() {
    if find_program("cargo", None).is_none() {
        return;
    }
    let dir = tempfile::tempdir().unwrap();
    let base = std::fs::canonicalize(dir.path()).unwrap();
    let data_home = base.join("data");
    let tree = data_home.join("work/1/tree");
    std::fs::create_dir_all(tree.join("src")).unwrap();
    std::fs::write(
        tree.join("Cargo.toml"),
        "[package]\nname = \"demo\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[dependencies]\n",
    )
    .unwrap();
    std::fs::write(
        tree.join("src/lib.rs"),
        "pub fn double(n: u32) -> u32 { n * 2 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn doubles() {\n        assert_eq!(super::double(4), 8);\n    }\n}\n",
    )
    .unwrap();
    let config = ExecConfig { state_dir: data_home.join("exec"), data_home };
    let run = exec_tools(config.clone()).into_iter().find(|t| t.spec().id == "exec.run").unwrap();
    let reply = run
        .call(
            &context(tree.clone()),
            json!({"program": "cargo", "args": ["test", "--offline"], "timeout_seconds": 300}),
        )
        .await
        .unwrap();
    let out = format!("{}\n{}", reply["stdout"].as_str().unwrap(), reply["stderr"].as_str().unwrap());
    assert_eq!(reply["exit_code"], json!(0), "{out}");
    assert!(out.contains("test tests::doubles ... ok"), "{out}");
    assert!(!tree.join("target").exists(), "the build output is in the folder of caches, not in the copy");
    assert!(std::fs::read_dir(config.state_dir).unwrap().next().is_some());
    // A test that fails is a failed command with its words, not an error of the tool.
    std::fs::write(tree.join("src/lib.rs"), "pub fn double(n: u32) -> u32 { n * 3 }\n\n#[cfg(test)]\nmod tests {\n    #[test]\n    fn doubles() {\n        assert_eq!(super::double(4), 8);\n    }\n}\n").unwrap();
    let failing = run
        .call(&context(tree), json!({"program": "cargo", "args": ["test", "--offline"], "timeout_seconds": 300}))
        .await
        .unwrap();
    assert_eq!(failing["exit_code"], json!(101));
    assert!(failing["stdout"].as_str().unwrap().contains("doubles"), "{failing}");
}
