//! `ranzip provider connect` and the commands around it, run as the real program against a throwaway data folder and a
//! throwaway secrets file. What is refused comes first.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

struct Ranzip {
    dir: tempfile::TempDir,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn code(out: &Output) -> i32 {
    out.status.code().unwrap_or(-1)
}

impl Ranzip {
    fn new() -> Self {
        Self { dir: tempfile::tempdir().unwrap() }
    }

    fn home(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn secrets(&self) -> PathBuf {
        self.dir.path().join("secrets.json")
    }

    fn file(&self) -> String {
        std::fs::read_to_string(self.home().join("providers.toml")).unwrap_or_default()
    }

    fn run(&self, args: &[&str], stdin: &str) -> Output {
        let mut command = Command::new(env!("CARGO_BIN_EXE_ranzip"));
        command
            .arg("--home")
            .arg(self.home())
            .args(args)
            .env_remove("RANZIP_HOME")
            .env("RANZIP_TEST_SECRETS_FILE", self.secrets())
            .env_remove("ANTHROPIC_API_KEY")
            .env_remove("OPENAI_API_KEY")
            .env_remove("GEMINI_API_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped());
        let mut child = command.spawn().expect("start ranzip");
        let mut pipe = child.stdin.take().unwrap();
        let input = stdin.to_string();
        std::thread::spawn(move || {
            let _ = pipe.write_all(input.as_bytes());
        });
        child.wait_with_output().expect("output")
    }
}

#[test]
fn what_cannot_be_connected_is_refused_and_nothing_is_written() {
    let z = Ranzip::new();
    let out = z.run(&["provider", "connect", "no-such-service", "--stdin"], "sk-abcdef0123456789\n");
    assert_eq!(code(&out), 1);
    assert!(text(&out.stderr).contains("There is no service called"), "{}", text(&out.stderr));

    let out = z.run(&["provider", "connect", "groq", "--set", "foo=bar", "--stdin"], "sk-abcdef0123456789\n");
    assert!(text(&out.stderr).contains("has no setting called"), "{}", text(&out.stderr));
    let out = z.run(&["provider", "connect", "groq", "--set", "no-equals", "--stdin"], "x\n");
    assert!(text(&out.stderr).contains("not key=value"), "{}", text(&out.stderr));

    for hostile in ["evil.com/x", "a b", "../x", "a@b"] {
        let out = z.run(
            &[
                "provider",
                "connect",
                "cloudflare-workers-ai",
                "--set",
                &format!("cloudflare_account_id={hostile}"),
                "--stdin",
            ],
            "sk-abcdef0123456789\n",
        );
        assert_eq!(code(&out), 1, "{hostile}");
    }
    // A service that cannot be reached in this version says why.
    let out = z.run(&["provider", "connect", "watsonx", "--stdin"], "x\n");
    assert!(text(&out.stderr).contains("watsonx"), "{}", text(&out.stderr));
    // A secret that is not a key, and no terminal to ask on.
    let out = z.run(&["provider", "connect", "groq", "--stdin"], "two words\n");
    assert_eq!(code(&out), 1);
    assert!(!text(&out.stderr).contains("two words"));
    let out = z.run(&["provider", "connect", "groq"], "");
    assert!(text(&out.stderr).contains("no terminal"), "{}", text(&out.stderr));

    assert_eq!(z.file(), "", "no provider was written");
    assert!(!z.secrets().exists(), "no secret was stored");
}

#[test]
fn a_command_that_prints_a_key_is_shown_and_runs_only_when_approved() {
    let z = Ranzip::new();
    let out = z.run(&["provider", "connect", "groq", "--method", "command"], "");
    assert!(text(&out.stderr).contains("needs the command"), "{}", text(&out.stderr));
    // Without a terminal the question cannot be asked, so the answer is no.
    let out = z.run(&["provider", "connect", "groq", "--method", "command", "--", "echo", "sk-abcdef0123456789"], "");
    assert_eq!(code(&out), 1);
    let err = text(&out.stderr);
    assert!(err.contains("echo sk-abcdef0123456789") && err.contains("Not approved"), "{err}");
    assert_eq!(z.file(), "");
    // Approved with --yes: the account exists, and the key is never in the file or on the screen.
    let out = z
        .run(&["provider", "connect", "groq", "--method", "command", "--yes", "--", "echo", "sk-abcdef0123456789"], "");
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    assert!(!text(&out.stdout).contains("sk-abcdef") && !z.file().contains("sk-abcdef"));
    let accounts = z.run(&["provider", "accounts", "--json"], "");
    let list: Value = serde_json::from_slice(&accounts.stdout).unwrap();
    assert_eq!(list[0]["method"], "command");
}

#[test]
fn a_key_makes_a_provider_and_an_account_and_never_appears_in_a_file_or_on_the_screen() {
    let z = Ranzip::new();
    let out = z.run(&["provider", "connect", "groq", "--label", "work", "--stdin"], "sk-groq-secret-0123456789\n");
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    let file = z.file();
    assert!(file.contains("name = \"groq\"") && file.contains("https://api.groq.com/openai/v1"), "{file}");
    assert!(
        !file.contains("secret-0123")
            && !text(&out.stderr).contains("secret-0123")
            && !text(&out.stdout).contains("secret-0123")
    );
    let secrets = std::fs::read_to_string(z.secrets()).unwrap();
    assert!(
        secrets.contains("acct-") && !secrets.contains("\"groq\":"),
        "the secret is under the account's id: {secrets}"
    );

    let listing = z.run(&["provider", "list"], "");
    assert!(
        text(&listing.stdout).lines().any(|l| l.starts_with("groq") && l.contains("key stored")),
        "{}",
        text(&listing.stdout)
    );
    assert!(text(&z.run(&["provider", "accounts"], "").stdout).contains("groq/work"));
}

#[test]
fn accounts_can_be_added_switched_renamed_and_removed_by_label() {
    let z = Ranzip::new();
    for label in ["work", "home"] {
        let out = z.run(
            &["provider", "connect", "groq", "--label", label, "--stdin"],
            &format!("sk-groq-{label}-0123456789\n"),
        );
        assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    }
    let active = |z: &Ranzip| -> String {
        let out = z.run(&["provider", "accounts"], "");
        text(&out.stdout).lines().find(|l| l.starts_with('*')).unwrap_or("").to_string()
    };
    assert!(active(&z).contains("groq/work"), "the first account is the active one");
    assert_eq!(code(&z.run(&["provider", "use", "groq/home"], "")), 0);
    assert!(active(&z).contains("groq/home"));
    assert_eq!(code(&z.run(&["provider", "rename", "groq/home", "personal"], "")), 0);
    assert!(active(&z).contains("groq/personal"));
    let out = z.run(&["provider", "use", "groq/ghost"], "");
    assert_eq!(code(&out), 1);
    assert!(text(&out.stderr).contains("There is no account"), "{}", text(&out.stderr));
    assert_eq!(code(&z.run(&["provider", "disconnect", "groq/personal"], "")), 0);
    assert!(active(&z).contains("groq/work"), "the other account took over");
}

#[test]
fn providers_and_models_are_turned_off_and_on() {
    let z = Ranzip::new();
    assert_eq!(code(&z.run(&["provider", "disable", "openai"], "")), 0);
    assert!(
        text(&z.run(&["provider", "list"], "").stdout).lines().any(|l| l.starts_with("openai") && l.contains("(off)"))
    );
    assert_eq!(code(&z.run(&["provider", "enable", "openai"], "")), 0);
    assert!(
        !text(&z.run(&["provider", "list"], "").stdout).lines().any(|l| l.starts_with("openai") && l.contains("(off)"))
    );
    assert_eq!(code(&z.run(&["provider", "disable", "nobody"], "")), 1);

    assert_eq!(code(&z.run(&["models", "disable", "anthropic/claude-opus-5-5"], "")), 0);
    assert!(z.file().contains("disabled = true"), "{}", z.file());
    assert_eq!(code(&z.run(&["models", "enable", "anthropic/claude-opus-5-5"], "")), 0);
    assert!(!z.file().contains("disabled = true"));
    let out = z.run(&["models", "disable", "anthropic/not-a-model"], "");
    assert_eq!(code(&out), 1);
    assert!(text(&out.stderr).contains("does not know the model"), "{}", text(&out.stderr));
    assert_eq!(code(&z.run(&["models", "disable", "nope"], "")), 1);
}

#[test]
fn the_catalogue_is_searched_and_update_flags_need_update() {
    let z = Ranzip::new();
    let out = z.run(&["provider", "catalogue", "groq"], "");
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
    assert!(text(&out.stdout).lines().any(|l| l.starts_with("groq")), "{}", text(&out.stdout));
    let json = z.run(&["--json", "provider", "catalogue", "watsonx"], "");
    let rows: Value = serde_json::from_slice(&json.stdout).unwrap();
    assert_eq!(rows[0]["supported"], false);
    assert!(rows[0]["reason"].as_str().unwrap().contains("watsonx"));
    assert_eq!(code(&z.run(&["provider", "catalogue", "zzzz-nothing"], "")), 0);
    assert_eq!(
        code(&z.run(&["provider", "catalogue", "--check"], "")),
        2,
        "--check only means something with --update"
    );
}

#[test]
fn detect_answers_even_when_no_server_is_there() {
    let z = Ranzip::new();
    let out = z.run(&["provider", "detect"], "");
    assert_eq!(code(&out), 0, "{}", text(&out.stderr));
}
