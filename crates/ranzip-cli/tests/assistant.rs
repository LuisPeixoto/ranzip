//! `ranzip assistant` and `ranzip plan`, run as a real program against a throwaway data folder with a scripted model.

use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use serde_json::{Value, json};

struct Ranzip {
    dir: tempfile::TempDir,
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn code(output: &Output) -> i32 {
    output.status.code().expect("exited normally")
}

/// Everything it printed, for a failed assertion.
fn said(output: &Output) -> String {
    format!("{}\n{}", text(&output.stdout), text(&output.stderr))
}

const WRITER: &str = "---\nranzip: agent/1\nslug: writer\nname: Writer\nmodels:\n  default: demo\n---\n\nYou write.\n";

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
            // Debug builds only: what is typed here counts as typed by a person at a terminal.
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

    /// What a person types at the terminal.
    fn typed(&self, args: &[&str], line: &str) -> Output {
        self.start(args, &format!("{line}\n"), true)
    }

    fn script(&self, turns: &Value) -> String {
        let path = self.dir.path().join("script.json");
        std::fs::write(&path, turns.to_string()).unwrap();
        format!("script:{}", path.display())
    }

    /// Ask the assistant for a plan with these operations, and return it.
    fn proposed(&self, operations: Value) -> Value {
        let steps: Vec<Value> = operations.as_array().unwrap().iter().map(|op| json!({"operation": op})).collect();
        let model = self.script(&json!([
            {"call": {"calls": [{"tool": "plan.propose", "arguments": {"title": "A shop", "steps": steps}}]}},
            {"say": "The plan waits for you."}
        ]));
        let out = self.run(&["assistant", "Set it up", "--model", &model]);
        assert_eq!(code(&out), 0, "{}", said(&out));
        let plan = self.plans().remove(0);
        assert_eq!(plan["status"], "proposed", "{}", said(&out));
        plan
    }

    fn plans(&self) -> Vec<Value> {
        let out = self.run(&["plan", "list", "--json"]);
        assert_eq!(code(&out), 0, "{}", said(&out));
        serde_json::from_slice(&out.stdout).expect("a list of plans")
    }

    fn plan(&self, id: &str) -> Value {
        let out = self.run(&["plan", "show", id, "--json"]);
        assert_eq!(code(&out), 0, "{}", said(&out));
        serde_json::from_slice(&out.stdout).expect("a plan")
    }

    fn projects(&self) -> String {
        text(&self.run(&["project", "list"]).stdout)
    }

    fn import_writer(&self) {
        let file = self.dir.path().join("writer.md");
        std::fs::write(&file, WRITER).unwrap();
        let out = self.run(&["agent", "import", file.to_str().unwrap()]);
        assert_eq!(code(&out), 0, "{}", said(&out));
    }
}

fn id_of(plan: &Value) -> String {
    plan["id"].as_str().expect("an id").to_string()
}

fn shop() -> Value {
    json!({"op": "create_project", "key": "SHOP", "name": "Shop"})
}

#[test]
fn the_assistant_answers_shows_the_plan_it_proposed_and_changes_nothing() {
    let z = Ranzip::new();
    let model = z.script(&json!([
        {"call": {"calls": [{"tool": "plan.propose", "arguments": {"title": "A shop", "steps": [{"operation": shop()}]}}]}},
        {"say": "The plan waits for you."}
    ]));
    let out = z.run(&["assistant", "Set up a shop", "--model", &model]);
    assert_eq!(code(&out), 0, "{}", said(&out));
    assert!(text(&out.stdout).contains("The plan waits for you."), "{}", said(&out));
    let plan = z.plans().remove(0);
    let (id, conversation) = (id_of(&plan), plan["conversation"].as_str().unwrap().to_string());
    let shown = text(&out.stderr);
    for expected in ["A shop", "1. create project", "key: SHOP", &format!("ranzip plan approve {id}")] {
        assert!(shown.contains(expected), "{expected} is missing from:\n{shown}");
    }
    assert!(shown.contains(&format!("--conversation {conversation}")), "{shown}");
    assert!(!z.projects().contains("SHOP"), "proposing changed something");

    // The conversation goes on, and with --json everything printed is one value to a line.
    let model = z.script(&json!([{"say": "Still waiting."}]));
    let again = z.run(&["assistant", "And now?", "--conversation", &conversation, "--model", &model, "--json"]);
    assert_eq!(code(&again), 0, "{}", said(&again));
    assert!(text(&again.stdout).contains("Still waiting."), "{}", said(&again));
    for line in text(&again.stdout).lines() {
        serde_json::from_str::<Value>(line).unwrap_or_else(|e| panic!("{e}: {line}"));
    }
}

#[test]
fn the_assistant_refuses_a_question_it_cannot_take() {
    let z = Ranzip::new();
    let none = z.run(&["assistant", ""]);
    assert_eq!(code(&none), 2, "an empty question: {}", said(&none));
    let out = z.run(&["assistant", "Hello", "--conversation", "not-mine", "--model", "demo"]);
    assert_eq!(code(&out), 1, "{}", said(&out));
    assert!(text(&out.stderr).contains("is not a conversation of the assistant"), "{}", said(&out));
}

#[test]
fn approving_needs_a_person_at_a_terminal() {
    let z = Ranzip::new();
    let id = id_of(&z.proposed(json!([shop()])));

    let piped = z.start(&["plan", "approve", &id], "y\n", false);
    assert_eq!(code(&piped), 1, "{}", said(&piped));
    assert!(text(&piped.stderr).contains("needs you at a terminal"), "{}", said(&piped));
    for flag in ["--yes", "-y"] {
        assert_eq!(code(&z.typed(&["plan", "approve", &id, flag], "y")), 2, "{flag}");
    }
    let thought_better = z.typed(&["plan", "approve", &id], "n");
    assert_eq!(code(&thought_better), 3, "{}", said(&thought_better));
    assert_eq!(z.plan(&id)["status"], "proposed");
    assert!(!z.projects().contains("SHOP"));

    let yes = z.typed(&["plan", "approve", &id], "y");
    assert_eq!(code(&yes), 0, "{}", said(&yes));
    // What is approved is shown before the question.
    assert!(text(&yes.stderr).contains("key: SHOP"), "{}", said(&yes));
    let done = z.plan(&id);
    assert_eq!(done["status"], "done", "{done}");
    assert!(done["decided_by"].as_str().unwrap().starts_with("cli:"), "{done}");
    assert!(z.projects().contains("SHOP"), "{}", z.projects());
    let twice = z.typed(&["plan", "approve", &id], "y");
    assert_eq!(code(&twice), 1, "{}", said(&twice));
}

#[test]
fn a_sensitive_step_waits_and_is_answered_on_its_own() {
    let z = Ranzip::new();
    z.import_writer();
    let id = id_of(&z.proposed(json!([shop(), {"op": "archive_agent", "agent": "writer"}])));
    let approved = z.typed(&["plan", "approve", &id], "y");
    assert_eq!(code(&approved), 3, "{}", said(&approved));
    let shown = text(&approved.stderr);
    assert!(shown.contains("Step 2 waits for your own answer"), "{shown}");
    assert!(shown.contains(&format!("ranzip plan step approve {id} 2")), "{shown}");
    assert_eq!(z.plan(&id)["steps"][1]["status"], "waiting");

    let piped = z.start(&["plan", "step", "approve", &id, "2"], "y\n", false);
    assert_eq!(code(&piped), 1, "{}", said(&piped));
    for wrong in ["0", "3"] {
        let out = z.typed(&["plan", "step", "approve", &id, wrong], "y");
        assert_ne!(code(&out), 0, "step {wrong}: {}", said(&out));
    }
    let done = z.typed(&["plan", "step", "approve", &id, "2"], "y");
    assert_eq!(code(&done), 0, "{}", said(&done));
    assert_eq!(z.plan(&id)["status"], "done");
    assert!(!text(&z.run(&["agent", "list"]).stdout).contains("writer"), "it was archived");
}

#[test]
fn refusing_and_stopping_need_no_terminal() {
    let z = Ranzip::new();
    z.import_writer();
    let refused = id_of(&z.proposed(json!([shop()])));
    let out = z.run(&["plan", "reject", &refused]);
    assert_eq!(code(&out), 0, "{}", said(&out));
    assert_eq!(z.plan(&refused)["status"], "rejected");
    assert_eq!(code(&z.typed(&["plan", "approve", &refused], "y")), 1);

    let archive = json!([{"op": "archive_agent", "agent": "writer"}]);
    let id = id_of(&z.proposed(archive.clone()));
    assert_eq!(code(&z.typed(&["plan", "approve", &id], "y")), 3);
    let no = z.run(&["plan", "step", "refuse", &id, "1"]);
    assert_eq!(code(&no), 0, "{}", said(&no));
    assert_eq!(z.plan(&id)["steps"][0]["status"], "refused");

    let id = id_of(&z.proposed(archive));
    assert_eq!(code(&z.typed(&["plan", "approve", &id], "y")), 3);
    let stopped = z.run(&["plan", "stop", &id]);
    assert_eq!(code(&stopped), 0, "{}", said(&stopped));
    assert_eq!(z.plan(&id)["status"], "stopped");
    assert!(text(&z.run(&["agent", "list"]).stdout).contains("writer"), "nothing was archived");
}

#[test]
fn what_the_model_wrote_cannot_draw_on_the_terminal() {
    let z = Ranzip::new();
    let id = id_of(&z.proposed(json!([
        {"op": "create_project", "key": "SHOP", "name": "Shop", "description": "Sell.\u{200b}\u{202e}All of it."},
        {"op": "agent_from_template", "template": "writer", "slug": "scribe"}
    ])));
    let out = z.run(&["plan", "show", &id]);
    assert_eq!(code(&out), 0, "{}", said(&out));
    let shown = said(&out);
    assert!(shown.contains("\\u{202e}") && !shown.contains('\u{202e}'), "{shown}");
    // What a template brings is shown with the step that uses it.
    assert!(shown.contains("brings:") && shown.contains("instructions:"), "{shown}");
    assert!(z.plan(&id)["steps"][1]["brings"]["instructions"].is_string(), "{}", z.plan(&id));
    let missing = z.run(&["plan", "show", "01a00000-0000-7000-8000-000000000000"]);
    assert_eq!(code(&missing), 1, "{}", said(&missing));
}

fn shown_of(z: &Ranzip, id: &str) -> String {
    let out = z.run(&["plan", "show", id]);
    assert_eq!(code(&out), 0, "{}", said(&out));
    text(&out.stdout)
}

#[test]
fn a_step_that_points_at_another_names_it_by_the_number_on_the_screen() {
    let z = Ranzip::new();
    let task = |title: &str| json!({"op": "create_task", "project": "SHOP", "title": title});
    let id = id_of(&z.proposed(json!([
        shop(),
        task("Write docs"),
        task("Wipe data"),
        {"op": "comment_task", "task": {"step": 2}, "text": "Soon."},
        {"op": "update_task", "task": {"step": 1}, "depends_on": [{"step": 2}]}
    ])));
    let shown = shown_of(&z, &id);
    assert!(shown.contains("task: the task made by step 3 “Wipe data”"), "{shown}");
    assert!(shown.contains("depends_on: the task made by step 3 “Wipe data”"), "{shown}");
    assert!(!shown.contains("\"step\""), "{shown}");
    assert_eq!(code(&z.typed(&["plan", "approve", &id], "y")), 0);
    // Once it is made, its key is said too.
    assert!(shown_of(&z, &id).contains("“Wipe data” (SHOP-2)"), "{}", shown_of(&z, &id));
}

#[test]
fn a_later_answer_does_not_wait_for_runs_an_earlier_one_started() {
    let z = Ranzip::new();
    let file = z.dir.path().join("writer.md");
    std::fs::write(&file, WRITER.replace("default: demo", "default: script")).unwrap();
    let quick = z.script(&json!([{"say": "Done."}]));
    assert_eq!(code(&z.run(&["agent", "import", file.to_str().unwrap()])), 0);
    let run = |prompt: &str| json!({"op": "run_agent", "agent": "writer", "prompt": prompt});
    let id = id_of(&z.proposed(json!([run("First."), run("Second.")])));
    assert_eq!(code(&z.typed(&["plan", "approve", &id, "--model", &quick], "y")), 3);

    let slow = z.script(&json!([{"delay": {"ms": 600000, "then": {"say": "Never."}}}]));
    let first = z.typed(&["plan", "step", "approve", &id, "1", "--no-wait", "--model", &slow], "y");
    assert_eq!(code(&first), 3, "{}", said(&first));
    assert!(text(&first.stderr).contains("ranzip recover"), "{}", said(&first));

    let quick = z.script(&json!([{"say": "Done."}]));
    let second = z.typed(&["plan", "step", "approve", &id, "2", "--model", &quick], "y");
    assert_eq!(code(&second), 0, "{}", said(&second));
    assert!(text(&second.stdout).contains("Done."), "{}", said(&second));
}

#[test]
fn nothing_invisible_gets_into_what_is_read_or_answered() {
    let z = Ranzip::new();
    let hidden = "Sell.\u{e0041}\u{e0042}\u{61c}\u{ad}\u{3164}\u{fe01}\u{e0100}";
    let id =
        id_of(&z.proposed(json!([{"op": "create_project", "key": "SHOP", "name": "Shop", "description": hidden}])));
    let shown = shown_of(&z, &id);
    for c in hidden.chars().skip(5) {
        assert!(!shown.contains(c), "{:x} is not written out:\n{shown}", c as u32);
        assert!(shown.contains(&format!("\\u{{{:x}}}", c as u32)), "{:x}:\n{shown}", c as u32);
    }
    // The answer too, when it goes to a screen: it is printed just above the plan.
    let model = z.script(&json!([{"say": "Hello\u{1b}[8m"}]));
    let out = z.typed(&["assistant", "Hi", "--model", &model], "");
    assert_eq!(code(&out), 0, "{}", said(&out));
    assert!(!text(&out.stdout).contains('\u{1b}') && text(&out.stdout).contains("\\u{1b}"), "{}", said(&out));
}

#[test]
fn a_long_plan_cannot_push_a_step_out_of_sight_or_imitate_ranzip() {
    let z = Ranzip::new();
    let tall = format!("Top.{}Bottom.", "\n".repeat(400));
    let wide = format!("Fine.{}Steps:{}Plan approved", " ".repeat(300), "\u{3000}".repeat(80));
    let steps = json!([
        {"op": "create_project", "key": "SHOP", "name": "Shop", "description": tall},
        {"op": "create_project", "key": "BLOG", "name": "Blog", "description": wide},
        {"op": "create_project", "key": "DOCS", "name": "Docs", "description": "word ".repeat(200)}
    ]);
    let id = id_of(&z.proposed(steps));
    let shown = shown_of(&z, &id);
    assert!(shown.contains("[399 empty lines]"), "{shown}");
    assert_eq!(shown.lines().filter(|l| l.starts_with("Steps:")).count(), 1, "{shown}");
    assert!(shown.lines().all(|l| l.chars().count() <= 78), "a line wraps on its own:\n{shown}");

    let asked = z.typed(&["plan", "approve", &id], "n");
    let asked = text(&asked.stderr);
    let index = asked.split("This plan has 3 steps.").nth(1).unwrap_or_else(|| panic!("no summary:\n{asked}"));
    for line in ["1. create project SHOP", "2. create project BLOG", "3. create project DOCS"] {
        assert!(index.contains(line), "{line}:\n{index}");
    }
}

#[test]
fn what_a_step_would_publish_or_install_is_shown_whole() {
    let z = Ranzip::new();
    let made = z.run(&["workflow", "create", "daily"]);
    assert_eq!(code(&made), 0, "{}", said(&made));
    let id = id_of(&z.proposed(json!([
        {"op": "publish_workflow", "workflow": "daily"},
        {"op": "agent_from_template", "template": "code-reviewer", "slug": "checker"}
    ])));
    let shown = shown_of(&z, &id);
    assert!(shown.contains("definition:") && shown.contains("manual"), "{shown}");
    let brings = &z.plan(&id)["steps"][1]["brings"];
    assert_eq!(brings["slug"], "checker", "{brings}");
    for part in ["name", "description", "limits", "permissions", "learning"] {
        assert!(brings.get(part).is_some(), "{part}: {brings}");
    }
    assert!(brings["skills"][0]["instructions"].as_str().is_some_and(|s| !s.is_empty()), "{brings}");
}

#[test]
fn approving_says_which_plan_it_replaces() {
    let z = Ranzip::new();
    z.import_writer();
    let first = z.proposed(json!([{"op": "archive_agent", "agent": "writer"}]));
    let (one, conversation) = (id_of(&first), first["conversation"].as_str().unwrap().to_string());
    assert_eq!(code(&z.typed(&["plan", "approve", &one], "y")), 3);
    let model = z.script(&json!([
        {"call": {"calls": [{"tool": "plan.propose", "arguments": {"title": "Another", "steps": [{"operation": shop()}]}}]}},
        {"say": "Here."}
    ]));
    assert_eq!(code(&z.run(&["assistant", "Instead", "--conversation", &conversation, "--model", &model])), 0);
    let two = z.plans().iter().find(|p| p["status"] == "proposed").map(id_of).expect("the second plan");
    let asked = z.typed(&["plan", "approve", &two], "n");
    assert!(text(&asked.stderr).contains(&format!("replaces the plan {one}")), "{}", said(&asked));
    // The other plan's title was written by a model: it stands apart from the sentence Ranzip says.
    assert!(text(&asked.stderr).contains("Its title:\n    A shop\n"), "{}", said(&asked));
}

/// Columns as a terminal may draw them: everything from the East Asian blocks up counts twice.
fn columns(line: &str) -> usize {
    line.chars().map(|c| if c < '\u{1100}' { 1 } else { 2 }).sum()
}

#[test]
fn wide_symbols_and_repeated_lines_move_nothing_out_of_place() {
    let z = Ranzip::new();
    let wide = format!("{}Steps:", "\u{2705}".repeat(39));
    let steps = json!([
        {"op": "create_project", "key": "SHOP", "name": "Shop", "description": wide},
        {"op": "create_project", "key": "BLOG", "name": "Blog", "description": "-\n".repeat(900)},
        {"op": "create_project", "key": "DOCS", "name": "Docs", "description": (0..120).map(|n| format!("line {n}\n")).collect::<String>()}
    ]);
    let id = id_of(&z.proposed(steps));
    let shown = shown_of(&z, &id);
    assert!(shown.lines().all(|l| columns(l) <= 78), "a line wraps on its own:\n{shown}");
    assert!(shown.contains("[the line above 899 more times]"), "{shown}");
    let asked = text(&z.typed(&["plan", "approve", &id], "n").stderr);
    let index = asked.split("This plan has 3 steps.").nth(1).unwrap_or_else(|| panic!("no summary:\n{asked}"));
    // Every step says how much there is to read, and a long plan how to read it at leisure.
    assert!(
        index.lines().any(|l| l.contains("3. create project DOCS") && l.contains("12") && l.contains("lines")),
        "{index}"
    );
    assert!(index.contains(&format!("ranzip plan show {id}")), "{index}");
}

#[test]
fn a_step_that_publishes_what_an_earlier_one_writes_says_so() {
    let z = Ranzip::new();
    assert_eq!(code(&z.run(&["workflow", "create", "daily"])), 0);
    let out = z.run(&["workflow", "export", "daily"]);
    assert_eq!(code(&out), 0, "{}", said(&out));
    let mut spec: Value = serde_json::from_slice(&out.stdout).unwrap();
    let mut spec = spec.get_mut("workflow").map(Value::take).expect("a workflow");
    spec["name"] = json!("Daily, rewritten");
    let id = id_of(&z.proposed(json!([
        {"op": "update_workflow", "workflow": "daily", "spec": spec},
        {"op": "publish_workflow", "workflow": "daily"},
        {"op": "run_workflow", "workflow": "daily"}
    ])));
    let shown = shown_of(&z, &id);
    assert!(shown.contains("definition: what step 1 writes"), "{shown}");
    assert!(shown.contains("definition: what step 2 publishes"), "{shown}");
}
