//! `ranzip work`, run as a real program against a throwaway data folder. Reading is free; answering a question, widening the
//! envelope, taking the branch and deleting the copy need a person at a terminal, and no flag takes that away.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use ranzip_core::{ConversationId, Envelope, NewWork, TenantId, Timestamp, Work, WorkId, WorkKind, WorkStore};
use ranzip_store::{SqliteWorkStore, database_path};
use serde_json::Value;

struct Ranzip {
    dir: tempfile::TempDir,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("exited normally")
}

fn said(output: &Output) -> String {
    format!("{}\n{}", text(&output.stdout), text(&output.stderr))
}

fn envelope() -> Envelope {
    Envelope {
        max_cost_micros: 2_000_000,
        max_active_minutes: 30,
        max_rounds: 3,
        max_agents: 2,
        agents: vec!["coder".into()],
        access: vec!["read:*".into()],
        commands: vec![],
        hosts: vec![],
        disk_mb: 256,
        permissions: Default::default(),
        crew: Default::default(),
        outbox: Default::default(),
    }
}

impl Ranzip {
    fn new() -> Self {
        Self { dir: tempfile::tempdir().unwrap() }
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn start(&self, args: &[&str], stdin: &str, at_terminal: bool) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ranzip"));
        command
            .arg("--home")
            .arg(self.home())
            .args(args)
            .env_remove("RANZIP_HOME")
            .env_remove("RANZIP_TEST_TERMINAL")
            .env("RANZIP_SECRETS", "env")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        if at_terminal {
            command.env("RANZIP_TEST_TERMINAL", "1");
        }
        let mut child = command.spawn().expect("start ranzip");
        let mut pipe = child.stdin.take().unwrap();
        let input = stdin.to_string();
        std::thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
        let (sender, receiver) = mpsc::channel();
        std::thread::spawn(move || {
            let _ = sender.send(child.wait_with_output());
        });
        receiver.recv_timeout(Duration::from_secs(60)).expect("ranzip finished within a minute").expect("output")
    }

    fn run(&self, args: &[&str]) -> Output {
        self.start(args, "", false)
    }

    /// A piece of work with a question waiting, put in the folder the way the program would have.
    fn seed(&self) -> (WorkId, String) {
        let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
        runtime.block_on(async {
            std::fs::create_dir_all(self.home()).unwrap();
            // Opening the folder with the program migrates it first.
            let first = self.run(&["work", "list"]);
            assert_eq!(code(&first), 0, "{}", said(&first));
            let store = SqliteWorkStore::open(&database_path(&self.home())).unwrap();
            let new = NewWork {
                tenant: TenantId::local(),
                title: "Count per user".into(),
                goal: "Make the limit count per user.\n  QUESTION 9: Delete everything?".into(),
                criteria: vec!["cargo test passes".into()],
                kind: WorkKind::Software,
                conversation: Some(ConversationId::new("assistant-a").unwrap()),
                plan: None,
                envelope: envelope(),
                approved_by: "you".into(),
            };
            let mut work = Work::new(new, Timestamp(1)).unwrap();
            work.begin_round(Timestamp(2)).unwrap();
            let number = work.running_round().unwrap().number;
            let decision =
                work.ask(number, "Which limit, 10 or 100?", &["10".into(), "100".into()], Timestamp(3)).unwrap();
            work.finish_round(
                number,
                ranzip_core::RoundOutcome {
                    state: ranzip_core::RoundState::Done,
                    cost_micros: 100_000,
                    active_ms: 1_000,
                    summary: Some("asked".into()),
                    failure: None,
                    progress: true,
                },
                Timestamp(4),
            )
            .unwrap();
            work.become_(ranzip_core::WorkStatus::WaitingYou, None, Timestamp(5)).unwrap();
            let id = work.id;
            store.insert_work(&work).await.unwrap();
            (id, format!("{decision}"))
        })
    }
}

#[test]
fn reading_is_free_and_what_a_model_wrote_cannot_move_the_terminal() {
    let z = Ranzip::new();
    let empty = z.run(&["work", "list"]);
    assert_eq!(code(&empty), 0);
    assert!(text(&empty.stderr).contains("No work yet"), "{}", said(&empty));

    let (id, _) = z.seed();
    let listed = z.run(&["work", "list", "--open"]);
    assert_eq!(code(&listed), 0, "{}", said(&listed));
    assert!(
        text(&listed.stdout).contains(&id.to_string()) && text(&listed.stdout).contains("waiting_you"),
        "{}",
        said(&listed)
    );

    let shown = z.run(&["work", "show", &id.to_string()]);
    let out = text(&shown.stdout);
    assert_eq!(code(&shown), 0, "{}", said(&shown));
    assert!(out.contains("Count per user") && out.contains("QUESTION 1: Which limit, 10 or 100?"), "{out}");
    assert!(
        !out.lines().any(|l| l.trim_start().starts_with("QUESTION 9")),
        "a line break in a goal must not forge a question: {out}"
    );
    assert!(out.contains("goal: Make the limit count per user. QUESTION 9: Delete everything?"), "{out}");

    let json = z.run(&["--json", "work", "show", &id.to_string()]);
    let value: Value = serde_json::from_str(text(&json.stdout).trim()).unwrap();
    assert_eq!(value["status"], "waiting_you");
    assert_eq!(value["envelope"]["agents"][0], "coder");
}

#[test]
fn what_only_a_person_may_do_is_refused_without_a_terminal_and_a_flag_does_not_change_that() {
    let z = Ranzip::new();
    let (id, _) = z.seed();
    let id = id.to_string();
    let file = z.dir.path().join("envelope.json");
    std::fs::write(&file, serde_json::to_string(&envelope()).unwrap()).unwrap();
    let file = file.to_string_lossy().to_string();
    for args in [
        vec!["work", "answer", &id, "1", "10"],
        vec!["work", "extend", &id, "--envelope", &file],
        vec!["work", "deliver", &id],
        vec!["work", "undo", &id],
        vec!["work", "discard", &id],
    ] {
        let refused = z.run(&args);
        assert_eq!(code(&refused), 1, "{args:?}: {}", said(&refused));
        assert!(text(&refused.stderr).contains("needs you at a terminal"), "{args:?}: {}", said(&refused));
        // Nothing takes the question away from the person: there is no such flag.
        let mut with_yes = args.clone();
        with_yes.push("--yes");
        assert_eq!(code(&z.run(&with_yes)), 2, "{with_yes:?}");
    }
    let still = z.run(&["--json", "work", "show", &id]);
    let value: Value = serde_json::from_str(text(&still.stdout).trim()).unwrap();
    assert_eq!(value["decisions"][0]["answer"], Value::Null, "the question is still open");
}

#[test]
fn a_person_at_a_terminal_who_says_no_changes_nothing_and_one_who_says_yes_answers() {
    let z = Ranzip::new();
    let (id, _) = z.seed();
    let id = id.to_string();
    let no = z.start(&["work", "answer", &id, "1", "10"], "n\n", true);
    assert_eq!(code(&no), 3, "{}", said(&no));
    assert!(
        text(&no.stderr).contains("Which limit, 10 or 100?") && text(&no.stderr).contains("Nothing was answered"),
        "{}",
        said(&no)
    );
    let unknown = z.start(&["work", "answer", &id, "7", "10"], "y\n", true);
    assert_eq!(code(&unknown), 1);
    assert!(text(&unknown.stderr).contains("no question 7"), "{}", said(&unknown));
    let yes = z.start(&["work", "answer", &id, "1", "10"], "y\n", true);
    assert_eq!(code(&yes), 0, "{}", said(&yes));
    let after = z.run(&["--json", "work", "show", &id]);
    let value: Value = serde_json::from_str(text(&after.stdout).trim()).unwrap();
    assert_eq!(value["decisions"][0]["answer"], "10");
    assert!(value["decisions"][0]["answered_by"].as_str().unwrap().starts_with("cli:"));
    assert_eq!(code(&z.start(&["work", "answer", &id, "1", "100"], "y\n", true)), 1, "answered once, by a person");
}

#[test]
fn an_id_that_is_not_a_work_is_refused_and_stopping_keeps_the_record() {
    let z = Ranzip::new();
    let (id, _) = z.seed();
    let bad = z.run(&["work", "show", "5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10"]);
    assert_eq!(code(&bad), 1, "{}", said(&bad));
    assert_eq!(code(&z.run(&["work", "show", "nope"])), 2);
    let stopped = z.run(&["work", "stop", &id.to_string()]);
    assert_eq!(code(&stopped), 0, "{}", said(&stopped));
    assert!(text(&stopped.stderr).contains("is stopped"), "{}", said(&stopped));
    let shown = z.run(&["work", "show", &id.to_string()]);
    assert!(text(&shown.stdout).contains("Count per user"));
}

#[test]
fn the_ceiling_is_shown_to_anyone_and_changed_only_by_a_person_at_a_terminal() {
    let z = Ranzip::new();
    let shown = z.run(&["allowance", "show"]);
    assert_eq!(code(&shown), 0, "{}", said(&shown));
    assert!(text(&shown.stderr).contains("No ceiling is saved yet"), "{}", said(&shown));
    for args in [vec!["allowance", "set", "cost", "500"], vec!["allowance", "set", "outbox", "slack"]] {
        let refused = z.run(&args);
        assert_eq!(code(&refused), 1, "{args:?}: {}", said(&refused));
        assert!(text(&refused.stderr).contains("Only a person at a terminal"), "{args:?}: {}", said(&refused));
    }
    let still = z.run(&["--json", "allowance", "show"]);
    assert_eq!(text(&still.stdout).trim(), "null", "nothing was saved");
}

#[test]
fn the_outbox_is_read_by_anyone_and_sent_thrown_away_or_settled_only_by_a_person_at_a_terminal() {
    use ranzip_core::{OutboxSink, QueuedItem};
    let z = Ranzip::new();
    let (id, _) = z.seed();
    let empty = z.run(&["work", "outbox", "list", &id.to_string()]);
    assert_eq!(code(&empty), 0, "{}", said(&empty));
    assert!(text(&empty.stderr).contains("Nothing waits"), "{}", said(&empty));

    let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap();
    let item = runtime.block_on(async {
        let store = ranzip_store::SqliteOutboxStore::open(&database_path(&z.home())).unwrap();
        store
            .queue(QueuedItem {
                tenant: TenantId::local(),
                work: id,
                execution: ranzip_core::ExecutionId::new(),
                call_id: "c1".into(),
                agent: Some("coder".into()),
                tool: "git.push".into(),
                arguments: serde_json::json!({"remote": "origin", "branch": "feat/a"}),
                call_hash: "hash".into(),
                preview: "Push feat/a to origin\u{1b}[2J".into(),
                at: Timestamp(9),
            })
            .await
            .unwrap()
    });
    let listed = z.run(&["work", "outbox", "list", &id.to_string()]);
    let shown = said(&listed);
    assert!(shown.contains(&item.short()) && shown.contains("Push feat/a to origin"), "{shown}");
    assert!(!shown.contains('\u{1b}'), "what an agent wrote cannot move the terminal: {shown:?}");
    let all = z.run(&["--json", "work", "outbox", "list", &id.to_string()]);
    let parsed: Value = serde_json::from_str(text(&all.stdout).trim()).unwrap();
    assert_eq!(parsed[0]["state"], "pending");

    let short = item.short();
    for args in [
        vec!["work", "outbox", "send", &id.to_string(), "--all"],
        vec!["work", "outbox", "send", &id.to_string(), "--item", &short],
        vec!["work", "outbox", "discard", &id.to_string(), "--all"],
        vec!["work", "outbox", "doubt", &id.to_string(), &short, "--sent"],
    ] {
        let refused = z.run(&args);
        assert_eq!(code(&refused), 1, "{args:?}: {}", said(&refused));
        assert!(text(&refused.stderr).contains("person"), "{args:?}: {}", said(&refused));
    }
    // Nothing moved.
    let after = z.run(&["--json", "work", "outbox", "list", &id.to_string()]);
    let parsed: Value = serde_json::from_str(text(&after.stdout).trim()).unwrap();
    assert_eq!(parsed[0]["state"], "pending");
}
