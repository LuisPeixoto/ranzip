//! A program in a container tries to get out (ADR-0064). Needs Docker or Podman and pulls a pinned image, so it runs only when
//! `RANZIP_TEST_CONTAINER=1` (CI sets it on Linux).
#![cfg(unix)]

use std::time::Duration;

use ranzip_sandbox::container::{
    ContainerRun, PYTHON_IMAGE, container_arch, container_runtime, ensure_image, run_container,
};
use ranzip_sandbox::{Limits, StopReason};
use tokio_util::sync::CancellationToken;

fn wanted() -> bool {
    std::env::var("RANZIP_TEST_CONTAINER").is_ok_and(|v| v == "1")
}

const PROBE: &str = r#"
import socket, sys
print("read", open("/skill/data.txt").read())
for target in ["/skill/data.txt", "/etc/new"]:
    try:
        open(target, "w").write("x"); print("wrote", target)
    except OSError:
        print("refused", target)
try:
    socket.create_connection(("1.1.1.1", 443), timeout=3); print("network")
except OSError:
    print("no network")
print("args", sys.argv[1:], "stdin", sys.stdin.read())
"#;

#[tokio::test]
async fn a_program_reads_its_folder_and_nothing_gets_out_and_it_is_stopped_in_time() {
    if !wanted() {
        return;
    }
    let runtime = container_runtime().expect("docker or podman");
    assert!(["x86_64", "aarch64"].contains(&container_arch(&runtime).await.unwrap()));
    ensure_image(&runtime, PYTHON_IMAGE).await.unwrap();
    let dir = tempfile::tempdir().unwrap();
    // Given through a link, as macOS's temporary folder is: the container still sees the files.
    let real = dir.path().join("real");
    std::fs::create_dir(&real).unwrap();
    let skill = dir.path().join("link");
    std::os::unix::fs::symlink(&real, &skill).unwrap();
    std::fs::write(skill.join("data.txt"), "given").unwrap();
    std::fs::write(skill.join("probe.py"), PROBE).unwrap();
    let run = |command: &[&str], stdin: &str| ContainerRun {
        image: PYTHON_IMAGE.into(),
        command: command.iter().map(|s| s.to_string()).collect(),
        mounts: vec![(skill.clone(), "/skill".into())],
        env: vec![],
        stdin: Some(stdin.into()),
    };
    let limits = Limits { time: Duration::from_secs(60), ..Limits::default() };
    let cancel = CancellationToken::new();
    let out = run_container(&runtime, run(&["python", "/skill/probe.py", "a b"], "in"), limits, &cancel).await.unwrap();
    assert_eq!(out.exit_code, 0, "{}", out.stderr);
    for line in ["read given", "refused /skill/data.txt", "refused /etc/new", "no network", "args ['a b'] stdin in"] {
        assert!(out.stdout.contains(line), "{line}: {}", out.stdout);
    }
    assert_eq!(std::fs::read_to_string(skill.join("data.txt")).unwrap(), "given");

    let short = Limits { time: Duration::from_secs(3), ..Limits::default() };
    let out = run_container(&runtime, run(&["python", "-c", "import time; time.sleep(60)"], ""), short, &cancel)
        .await
        .unwrap();
    assert_eq!(out.stopped, Some(StopReason::Time));
    assert!(out.elapsed < Duration::from_secs(30), "{:?}", out.elapsed);
    let left = std::process::Command::new(&runtime).args(["ps", "-a", "--format", "{{.Names}}"]).output().unwrap();
    let left = String::from_utf8_lossy(&left.stdout);
    assert!(!left.contains(&format!("ranzip-run-{}-", std::process::id())), "no container is left: {left}");
}
