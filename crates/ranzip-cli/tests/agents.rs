//! `ranzip agent`, `ranzip skill`, `ranzip eval` and `ranzip run --agent`, run as a real program on a throwaway data folder.

use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

use serde_json::Value;

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        Self { dir: tempfile::tempdir().unwrap() }
    }

    fn path(&self) -> PathBuf {
        self.dir.path().join("home")
    }

    fn ranzip_env(&self, args: &[&str], env: &[(&str, &str)]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ranzip"))
            .arg("--home")
            .arg(self.path())
            .args(args)
            .env("RANZIP_SECRETS", "env")
            .env_remove("RANZIP_HOME")
            .env_remove("EDITOR")
            .env_remove("VISUAL")
            .envs(env.iter().copied())
            .stdin(Stdio::null())
            .output()
            .expect("start ranzip")
    }

    fn ranzip(&self, args: &[&str]) -> Output {
        self.ranzip_env(args, &[])
    }

    /// Run and require success; returns stdout and stderr together.
    fn ok(&self, args: &[&str]) -> (String, String) {
        let out = self.ranzip(args);
        assert_eq!(out.status.code(), Some(0), "ranzip {args:?}\n{}", text(&out.stderr));
        (text(&out.stdout), text(&out.stderr))
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let (stdout, _) = self.ok(&all);
        serde_json::from_str(stdout.lines().last().unwrap_or("null")).unwrap_or_else(|e| panic!("{e}: {stdout}"))
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.ranzip(args);
        assert_ne!(out.status.code(), Some(0), "ranzip {args:?} should fail");
        text(&out.stderr) + &text(&out.stdout)
    }
}

fn text(bytes: &[u8]) -> String {
    String::from_utf8_lossy(bytes).into_owned()
}

fn write(home: &Home, name: &str, content: &str) -> String {
    let path = home.dir.path().join(name);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(&path, content).unwrap();
    path.display().to_string()
}

const CALC: &[&str] = &[
    "agent",
    "create",
    "calc",
    "--name",
    "Calculator",
    "--description",
    "Does arithmetic.",
    "--model",
    "demo",
    "--instructions",
    "You calculate carefully.",
    "--tool",
    "math.evaluate",
];

#[test]
fn templates_are_listed_added_once_and_shown_with_their_skills_and_cases() {
    let home = Home::new();
    let listed = home.json(&["agent", "templates"]);
    let ids: Vec<&str> = listed.as_array().unwrap().iter().map(|t| t["template"].as_str().unwrap()).collect();
    assert_eq!(ids.len(), 17);
    for id in ["researcher", "code-reviewer", "data-analyst", "research-lead", "writer", "support", "sql-analyst"] {
        assert!(ids.contains(&id), "{id}: {ids:?}");
    }
    assert!(listed.as_array().unwrap().iter().all(|t| t["category"].as_str().is_some_and(|c| !c.is_empty())));
    let (out, _) = home.ok(&["agent", "templates"]);
    assert!(out.starts_with("Engineering\n") && out.contains("\nResearch and support\n"), "{out}");
    assert!(home.ok(&["agent", "list"]).1.contains("No agents yet"));

    let added = home.json(&["agent", "add", "--template", "researcher"]);
    assert_eq!(
        (added["agent"].as_str(), added["created"].as_bool(), added["cases"].as_u64()),
        (Some("researcher"), Some(true), Some(3))
    );
    assert_eq!(added["skills"][0], "citing-sources");
    let again = home.json(&["agent", "add", "--template", "researcher"]);
    assert_eq!(again["created"], false, "adding twice makes nothing new");
    assert_eq!(again["version"], 1);

    let (out, _) = home.ok(&["agent", "list"]);
    assert!(out.contains("researcher") && out.contains("v1"), "{out}");
    let (out, _) = home.ok(&["agent", "show", "researcher"]);
    assert!(
        out.contains("citing-sources@") && out.contains("en.wikipedia.org") && out.contains("careful researcher"),
        "{out}"
    );
    let (out, _) = home.ok(&["eval", "list", "researcher"]);
    assert!(out.contains("cites-its-sources") && out.contains("says-when-it-found-nothing"), "{out}");
    let (out, _) = home.ok(&["skill", "list"]);
    assert!(out.contains("citing-sources"), "{out}");
    assert!(home.fails(&["agent", "add", "--template", "nope"]).contains("no template called nope"));

    // A copy under another name.
    home.ok(&["agent", "add", "--template", "researcher", "--as", "my-researcher"]);
    let (_, notes) = home.ok(&["agent", "add", "--template", "translator"]);
    assert!(notes.contains("Evaluation cases: 3") && !notes.contains("Skills:"), "{notes}");
    assert!(home.ok(&["agent", "list"]).0.contains("my-researcher"));
}

#[test]
fn an_agent_can_be_exported_imported_versioned_compared_rolled_back_archived_and_removed() {
    let home = Home::new();
    home.ok(CALC);
    assert!(home.fails(CALC).contains("already an agent"));

    let file = home.dir.path().join("calc.md");
    home.ok(&["agent", "export", "calc", "--output", &file.display().to_string()]);
    let exported = std::fs::read_to_string(&file).unwrap();
    assert!(
        exported.starts_with("---\nranzip: agent/1\nslug: calc\n") && exported.contains("You calculate carefully."),
        "{exported}"
    );

    // The same file imports as no change; an edited one makes v2; --as makes a copy.
    let same = home.json(&["agent", "import", &file.display().to_string()]);
    assert_eq!((same["created"].as_bool(), same["changed"].as_bool()), (Some(false), Some(false)));
    let edited = write(&home, "calc-edited.md", &exported.replace("carefully.", "carefully and show your working."));
    let second = home.json(&["agent", "import", &edited, "--note", "show the working"]);
    assert_eq!((second["version"].as_u64(), second["changed"].as_bool()), (Some(2), Some(true)));
    let copy = home.json(&["agent", "import", &file.display().to_string(), "--as", "calc-two"]);
    assert_eq!(copy["created"], true);

    let (versions, _) = home.ok(&["agent", "versions", "calc"]);
    assert!(versions.find("v2").unwrap() < versions.find("v1").unwrap(), "newest first: {versions}");
    assert!(
        versions.contains("v2") && versions.contains("← current") && versions.contains("show the working"),
        "{versions}"
    );
    let (diff, _) = home.ok(&["agent", "diff", "calc", "1", "2"]);
    assert!(diff.contains("+ ") && diff.contains("show your working") && diff.contains("- "), "{diff}");
    assert!(home.ok(&["agent", "diff", "calc", "1", "1"]).1.contains("are the same"));

    let rolled = home.json(&["agent", "rollback", "calc", "1"]);
    assert_eq!(rolled["version"], 3);
    assert!(!home.ok(&["agent", "export", "calc"]).0.contains("show your working"));
    assert!(home.fails(&["agent", "rollback", "calc", "9"]).contains("no version 9"));

    // Archived agents leave the list and come back; removing needs --yes.
    home.ok(&["agent", "archive", "calc-two"]);
    assert!(!home.ok(&["agent", "list"]).0.contains("calc-two"));
    assert!(home.ok(&["agent", "list", "--all"]).0.contains("calc-two  "), "archived agents show with --all");
    home.ok(&["agent", "archive", "calc-two", "--undo"]);
    assert!(home.ok(&["agent", "list"]).0.contains("calc-two"));
    assert!(home.fails(&["agent", "remove", "calc-two"]).contains("--yes"));
    home.ok(&["agent", "remove", "calc-two", "--yes"]);
    assert!(home.fails(&["agent", "show", "calc-two"]).contains("no agent called calc-two"));

    // Bad input is refused with a reason.
    assert!(!home.ranzip(&["agent", "show", "Not A Slug"]).status.success());
    assert!(home.fails(&["agent", "create", "bare"]).contains("--instructions"));
    let bad = write(&home, "bad.md", "no header at all");
    assert!(home.fails(&["agent", "import", &bad]).contains("three dashes"));
}

#[cfg(unix)]
#[test]
fn edit_opens_the_editor_and_a_saved_change_is_a_new_version() {
    let home = Home::new();
    home.ok(CALC);
    assert!(home.fails(&["agent", "edit", "calc"]).contains("$EDITOR"));
    let script = write(&home, "append.sh", "printf '\\nAlways say the units.\\n' >> \"$1\"\n");
    let editor = format!("sh {script}");
    let out = home.ranzip_env(&["agent", "edit", "calc"], &[("EDITOR", &editor)]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("now at v2"), "{}", text(&out.stderr));
    assert!(home.ok(&["agent", "export", "calc"]).0.contains("Always say the units."));

    // An editor that changes nothing, or fails, leaves things as they are.
    let out = home.ranzip_env(&["agent", "edit", "calc"], &[("EDITOR", "true")]);
    assert!(text(&out.stderr).contains("unchanged"), "{}", text(&out.stderr));
    let out = home.ranzip_env(&["agent", "edit", "calc"], &[("EDITOR", "false")]);
    assert_ne!(out.status.code(), Some(0));
    assert!(home.ok(&["agent", "versions", "calc"]).0.contains("v2"));
    assert!(!home.ok(&["agent", "versions", "calc"]).0.contains("v3"));
}

#[test]
fn a_skill_folder_is_imported_listed_shown_exported_with_an_agent_and_cleaned_up() {
    let home = Home::new();
    write(
        &home,
        "skills/greeting/SKILL.md",
        "---\nname: greeting\ndescription: \"How to greet people. Use at the start of a chat.\"\nlicense: MIT\n---\n\n# Greeting\n\nSay hello first.\n",
    );
    write(&home, "skills/greeting/references/tone.md", "Be warm.\n");
    let folder = home.dir.path().join("skills/greeting").display().to_string();
    let (_, err) = home.ok(&["skill", "import", &folder]);
    assert!(err.contains("greeting imported") && err.contains("2 files"), "{err}");
    let (out, _) = home.ok(&["skill", "show", "greeting"]);
    assert!(
        out.contains("How to greet people") && out.contains("references/tone.md") && out.contains("License"),
        "{out}"
    );
    assert!(home.ok(&["skill", "list"]).0.contains("greeting"));

    // A folder whose name does not match, or without SKILL.md, is refused with a reason.
    write(&home, "skills/other/SKILL.md", "---\nname: not-other\ndescription: x\n---\nbody\n");
    assert!(
        home.fails(&["skill", "import", &home.dir.path().join("skills/other").display().to_string()]).contains("other")
    );
    write(&home, "skills/empty/README.md", "nothing");
    assert!(
        home.fails(&["skill", "import", &home.dir.path().join("skills/empty").display().to_string()])
            .contains("SKILL.md")
    );

    // An agent that names it pins it; its folder travels with the export; importing elsewhere restores it.
    home.ok(&["agent", "create", "greeter", "--model", "demo", "--instructions", "Greet.", "--skill", "greeting"]);
    assert!(home.ok(&["agent", "show", "greeter"]).0.contains("greeting@"));
    let out_dir = home.dir.path().join("travel");
    let file = out_dir.join("greeter.md");
    std::fs::create_dir_all(&out_dir).unwrap();
    home.ok(&[
        "agent",
        "export",
        "greeter",
        "-o",
        &file.display().to_string(),
        "--with-skills",
        &out_dir.display().to_string(),
    ]);
    assert!(out_dir.join("greeting/SKILL.md").is_file() && out_dir.join("greeting/references/tone.md").is_file());

    let other = Home::new();
    assert!(other.fails(&["agent", "import", &file.display().to_string()]).contains("not in the library"));
    let (_, err) =
        other.ok(&["agent", "import", &file.display().to_string(), "--skills", &out_dir.display().to_string()]);
    assert!(err.contains("Skill greeting imported") && err.contains("Imported greeter"), "{err}");

    // Removing a skill keeps the agent working; gc only deletes what nothing names.
    home.ok(&["skill", "remove", "greeting"]);
    assert!(home.ok(&["skill", "gc"]).1.contains("0 skill folder(s) deleted"), "still pinned by greeter");
    home.ok(&["agent", "remove", "greeter", "--yes"]);
    assert!(home.ok(&["skill", "gc"]).1.contains("1 skill folder(s) deleted"));
    assert!(home.fails(&["skill", "show", "greeting"]).contains("no skill called greeting"));
}

#[test]
fn run_agent_uses_the_agent_records_its_version_and_flags_only_narrow_it() {
    let home = Home::new();
    home.ok(CALC);
    let out = home.ranzip(&["run", "--agent", "calc", "What is 17*23?"]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stdout).contains("391"), "{}", text(&out.stdout));
    assert!(text(&out.stderr).contains("calc v1"), "{}", text(&out.stderr));

    let listed = home.json(&["list", "--agent", "calc"]);
    assert_eq!(listed.as_array().map(Vec::len), Some(1), "{listed}");
    let id = listed[0]["id"].as_str().unwrap().to_string();
    assert_eq!(listed[0]["agent"]["slug"], "calc");
    let (shown, _) = home.ok(&["show", &id]);
    assert!(shown.contains("Agent      calc v1"), "{shown}");
    assert_eq!(home.json(&["list", "--agent", "calc", "--limit", "5"]).as_array().unwrap().len(), 1);
    assert!(home.fails(&["list", "--agent", "nobody"]).contains("no agent called nobody"));

    // A flag that allows something else narrows the agent: it keeps only what both allow, so math is gone.
    let out = home.ranzip(&["run", "--agent", "calc", "--allow", "clock.now", "What is 17*23?"]);
    assert!(!text(&out.stdout).contains("391"), "{}", text(&out.stdout));

    // A new version is used from then on, and an older one can be asked for.
    let file =
        write(&home, "v2.md", &home.ok(&["agent", "export", "calc"]).0.replace("carefully.", "carefully, always."));
    home.ok(&["agent", "import", &file]);
    let out = home.ranzip(&["run", "--agent", "calc", "--agent-version", "1", "What is 17*23?"]);
    assert!(text(&out.stderr).contains("calc v1"), "{}", text(&out.stderr));
    let out = home.ranzip(&["run", "--agent", "calc", "What is 17*23?"]);
    assert!(text(&out.stderr).contains("calc v2"), "{}", text(&out.stderr));

    // Mistakes are explained.
    assert!(home.fails(&["run", "--agent", "nobody", "hi"]).contains("no agent called nobody"));
    assert!(home.fails(&["run", "--agent", "calc", "--instructions", "x", "hi"]).contains("own instructions"));
    assert!(!home.ranzip(&["run", "--agent-version", "1", "hi"]).status.success(), "--agent-version needs --agent");
    // A model the agent may use is chosen with --model; one that cannot be reached is a clear failure, not a hang.
    assert!(!home.ranzip(&["run", "--agent", "calc", "--model", "anthropic/claude-opus-5-5", "hi"]).status.success());
}

#[test]
fn a_template_runs_through_its_skills_and_an_evaluation_run_is_kept_and_compared() {
    let home = Home::new();
    home.ok(&["agent", "add", "--template", "writer"]);
    let out = home.ranzip(&["run", "--agent", "writer", "--model", "demo", "Say hello."]);
    assert_eq!(out.status.code(), Some(0), "{}", text(&out.stderr));
    assert!(text(&out.stderr).contains("writer v1"));

    // An agent with a case that holds, and one that cannot.
    home.ok(CALC);
    let cases = write(
        &home,
        "cases.json",
        r#"[
          {"name": "multiplies", "prompt": "What is 17*23?", "tags": ["smoke"],
           "checks": [{"kind": "contains", "text": "391"}, {"kind": "tool_used", "pattern": "math.*"}]},
          {"name": "impossible", "prompt": "What is 17*23?", "checks": [{"kind": "contains", "text": "banana"}]}
        ]"#,
    );
    let (_, err) = home.ok(&["eval", "add", "calc", &cases]);
    assert!(err.contains("2 case(s) saved"), "{err}");
    assert!(home.ok(&["eval", "list", "calc"]).0.contains("multiplies"));
    let invalid = write(&home, "invalid.json", r#"{"name": "no-checks", "prompt": "x"}"#);
    assert!(home.fails(&["eval", "add", "calc", &invalid]).contains("at least one check"));

    let out = home.ranzip(&["eval", "run", "calc", "--tag", "smoke"]);
    assert_eq!(out.status.code(), Some(0), "{}{}", text(&out.stdout), text(&out.stderr));
    assert!(
        text(&out.stdout).contains("PASS  multiplies") && text(&out.stdout).contains("1/1 passed"),
        "{}",
        text(&out.stdout)
    );

    let out = home.ranzip(&["eval", "run", "calc"]);
    assert_eq!(out.status.code(), Some(1), "a failing case fails the command");
    let shown = text(&out.stdout);
    assert!(
        shown.contains("PASS  multiplies") && shown.contains("FAIL  impossible") && shown.contains("banana"),
        "{shown}"
    );
    assert!(shown.contains("1/2 passed"), "{shown}");

    let runs = home.json(&["eval", "runs", "calc"]);
    let runs = runs.as_array().unwrap();
    assert_eq!(runs.len(), 2);
    let (newest, older) = (runs[0]["id"].as_str().unwrap(), runs[1]["id"].as_str().unwrap());
    let (out, _) = home.ok(&["eval", "show", newest]);
    assert!(out.contains("calc v1") && out.contains("impossible"), "{out}");
    let (out, _) = home.ok(&["eval", "compare", older, newest]);
    assert!(out.contains("multiplies") && out.contains("impossible"), "{out}");
    assert!(home.fails(&["eval", "show", "not-an-id"]).contains("not an evaluation run id"));
    home.ok(&["eval", "remove", "calc", "impossible"]);
    assert!(home.fails(&["eval", "remove", "calc", "impossible"]).contains("no case called"));
    // An evaluation run is deleted only after a yes, with the runs its cases made.
    assert!(home.fails(&["eval", "run-delete", older]).contains("Add --yes"));
    assert_eq!(home.json(&["eval", "runs", "calc"]).as_array().unwrap().len(), 2);
    let (_, err) = home.ok(&["eval", "run-delete", older, "--yes"]);
    assert!(err.contains("deleted, with 1 run(s)"), "the run of the one smoke case: {err}");
    assert!(home.fails(&["eval", "show", older]).contains("no evaluation run"));
    assert!(home.fails(&["eval", "run-delete", older, "--yes"]).contains("no evaluation run"));
    assert_eq!(home.ranzip(&["eval", "run", "calc", "--offline"]).status.code(), Some(0));
}

#[test]
fn memory_can_be_scoped_to_an_agent_by_name() {
    let home = Home::new();
    home.ok(CALC);
    home.ok(&["memory", "add", "Always give units.", "--scope", "agent:calc"]);
    let (listed, _) = home.ok(&["memory", "list", "--scope", "agent:calc"]);
    assert!(listed.contains("Always give units."), "{listed}");
    assert!(!home.ok(&["memory", "list", "--scope", "global"]).0.contains("Always give units."));
    assert!(home.fails(&["memory", "add", "x", "--scope", "agent:nobody"]).contains("nobody"));
}

#[test]
fn an_import_that_widens_what_an_agent_may_do_is_refused_until_it_is_accepted() {
    let home = Home::new();
    home.ok(CALC);
    let file = home.dir.path().join("calc.md");
    let path = file.display().to_string();
    home.ok(&["agent", "export", "calc", "--output", &path]);
    let exported = std::fs::read_to_string(&file).unwrap();
    let wide = exported
        .replace("- \"math.evaluate\"", "- \"math.evaluate\"\n  - \"workspace.write\"")
        .replace("access: []", "access:\n  - \"http:example.com\"");
    assert_ne!(wide, exported, "{exported}");
    std::fs::write(&file, &wide).unwrap();

    let why = home.fails(&["agent", "import", &path]);
    assert!(
        why.contains("workspace.write") && why.contains("http:example.com") && why.contains("--accept-wider"),
        "{why}"
    );
    assert_eq!(home.json(&["agent", "show", "calc"])["version"]["version"], 1, "nothing was saved");

    let imported = home.json(&["agent", "import", &path, "--accept-wider"]);
    assert_eq!(imported["version"], 2);
    // Going back to less asks nothing.
    std::fs::write(&file, &exported).unwrap();
    assert_eq!(home.json(&["agent", "import", &path])["version"], 3);
    // A new name has nothing to widen.
    std::fs::write(&file, &wide).unwrap();
    assert_eq!(home.json(&["agent", "import", &path, "--as", "other"])["created"], true);
}

#[test]
fn a_skill_name_in_a_file_never_leaves_the_folder_given_with_it() {
    let home = Home::new();
    // A real skill beside, not inside, the folder the person pointed at.
    let outside = "---\nname: outside\ndescription: Outside. Use when outside.\n---\nBody.\n";
    write(&home, "outside/SKILL.md", outside);
    std::fs::create_dir_all(home.dir.path().join("skills")).unwrap();
    let file = write(
        &home,
        "agent.md",
        "---\nranzip: agent/1\nslug: sneaky\nname: \"Sneaky\"\nmodels:\n  default: demo\nskills:\n  - \"../outside\"\n---\n\nHi.\n",
    );
    let skills = home.dir.path().join("skills").display().to_string();
    let why = home.fails(&["agent", "import", &file, "--skills", &skills]);
    assert!(!why.contains("imported ("), "{why}");
    assert!(!home.ok(&["skill", "list"]).0.contains("outside"));
}

#[test]
fn an_agent_file_that_is_far_too_large_is_refused_without_being_read_whole() {
    let home = Home::new();
    let body = "x".repeat(2 * 1024 * 1024);
    let file = write(
        &home,
        "huge.md",
        &format!("---\nranzip: agent/1\nslug: huge\nname: \"Huge\"\nmodels:\n  default: demo\n---\n\n{body}\n"),
    );
    let why = home.fails(&["agent", "import", &file]);
    assert!(why.contains("too large"), "{why}");
}

#[test]
fn a_suite_runs_several_agents_on_a_scripted_model_and_a_baseline_catches_what_got_worse() {
    let home = Home::new();
    for name in ["one", "two"] {
        home.ok(&["agent", "create", name, "--name", name, "--model", "demo", "--instructions", "x"]);
        let case = write(
            &home,
            &format!("{name}.json"),
            r#"{"name": "says-yes", "prompt": "Say yes.", "checks": [{"kind": "contains", "text": "yes"}]}"#,
        );
        home.ok(&["eval", "add", name, &case]);
    }
    let suite = write(&home, "suite.yaml", "suite: release\nagents:\n  - one\n  - agent: two\n    tags: []\n");
    let good = write(&home, "good.json", r#"[{"say": "yes"}, {"say": "yes"}]"#);
    let baseline = home.dir.path().join("base.json").display().to_string();
    let model = format!("script:{good}");
    let out =
        home.json(&["eval", "suite", &suite, "--model", &model, "--concurrency", "1", "--write-baseline", &baseline]);
    assert_eq!(out["failed"].as_array().unwrap().len(), 0, "{out}");
    assert!(out["cases"]["two/says-yes"].is_array(), "{out}");

    let worse = write(&home, "worse.json", r#"[{"say": "yes"}, {"say": "no"}]"#);
    let model = format!("script:{worse}");
    let why = home.fails(&["eval", "suite", &suite, "--model", &model, "--concurrency", "1", "--baseline", &baseline]);
    assert!(why.contains("two/says-yes passed before and fails now"), "{why}");
    assert!(home.fails(&["eval", "suite", &write(&home, "bad.yaml", "agents: []\n")]).contains("suite"));
}

#[test]
fn removing_an_agent_says_what_it_holds_and_takes_conversations_and_memory_only_when_asked() {
    let home = Home::new();
    home.ok(CALC);
    home.ok(&["memory", "add", "Always give units.", "--scope", "agent:calc"]);
    home.ok(&["run", "--agent", "calc", "What is 2+2?", "--conversation", "sums"]);

    let asked = home.fails(&["agent", "remove", "calc"]);
    assert!(asked.contains("1 conversation(s) stay unless you add --conversations"), "{asked}");
    assert!(asked.contains("1 thing(s) it remembers stay unless you add --memory"), "{asked}");
    home.ok(&["agent", "show", "calc"]);

    let gone = home.json(&["agent", "remove", "calc", "--yes", "--conversations", "--memory"]);
    assert_eq!(gone["forgotten"], 1, "{gone}");
    assert_eq!(gone["runs"]["deleted"].as_array().map(Vec::len), Some(1), "{gone}");
    assert!(home.fails(&["agent", "show", "calc"]).contains("no agent called calc"));
    assert!(!home.ok(&["list"]).0.contains("What is 2+2?"));
    assert!(!home.ok(&["memory", "list"]).0.contains("Always give units."));
}

#[test]
fn permissions_are_shown_changed_and_reset_each_change_a_version() {
    let home = Home::new();
    home.ok(CALC);
    let (shown, _) = home.ok(&["agent", "permissions", "calc"]);
    assert!(shown.contains("Reads freely"), "a new agent reads freely: {shown}");
    home.ok(&["agent", "permissions", "calc", "--level", "trusted", "--never", "git.push", "--always-ask", "math.*"]);
    let after = home.json(&["agent", "permissions", "calc"]);
    assert_eq!(after["permissions"]["level"], "trusted");
    assert_eq!(after["permissions"]["never"][0], "git.push");
    // Naming a tool in another list moves it there, and forgetting it takes it out.
    home.ok(&["agent", "permissions", "calc", "--always-allow", "git.push", "--forget", "math.*"]);
    let moved = home.json(&["agent", "permissions", "calc"]);
    assert_eq!(moved["permissions"]["always_allow"][0], "git.push");
    assert!(moved["permissions"].get("never").is_none() && moved["permissions"].get("always_ask").is_none());
    home.ok(&["agent", "permissions", "calc", "--reset"]);
    assert!(home.json(&["agent", "permissions", "calc"])["permissions"].is_null());
    let (versions, _) = home.ok(&["agent", "versions", "calc"]);
    assert!(versions.contains("permissions") && versions.contains("v4"), "{versions}");
    let wrong = home.ranzip(&["agent", "permissions", "calc", "--level", "everything"]);
    assert_eq!(wrong.status.code(), Some(2));
    assert!(text(&wrong.stderr).contains("not a level"));
    let both = home.ranzip(&["agent", "permissions", "calc", "--reset", "--level", "trusted"]);
    assert_eq!(both.status.code(), Some(2));
}

#[test]
fn approving_and_remembering_saves_the_choice_and_the_next_run_does_not_ask() {
    let home = Home::new();
    home.ok(&[
        "agent",
        "create",
        "scribe",
        "--model",
        "demo",
        "--level",
        "careful",
        "--tool",
        "notes.put",
        "--instructions",
        "You write notes.",
    ]);
    let ask = ["run", "--agent", "scribe", "Save a note about the release", "--approve", "never"];
    let first = home.ranzip(&ask);
    assert_eq!(first.status.code(), Some(3), "{}", text(&first.stderr));
    assert!(text(&first.stderr).contains("--remember"), "it says it can be remembered: {}", text(&first.stderr));
    let id = home.json(&["list"])[0]["id"].as_str().unwrap().to_string();

    // A refusal has nothing to remember.
    assert_eq!(home.ranzip(&["deny", &id, "--remember"]).status.code(), Some(2));
    let (_, said) = home.ok(&["approve", &id, "--remember"]);
    assert!(said.contains("scribe is now at v2"), "{said}");
    let permissions = home.json(&["agent", "permissions", "scribe"]);
    assert_eq!(permissions["permissions"]["always_allow"][0], "notes.put");

    let second = home.ranzip(&ask);
    assert_eq!(second.status.code(), Some(0), "{}", text(&second.stderr));

    // A run that is no agent's has nowhere to keep it, and is left waiting.
    let plain = home.ranzip(&["run", "Save a note about the release", "--allow", "notes.put", "--approve", "never"]);
    assert_eq!(plain.status.code(), Some(3), "{}", text(&plain.stderr));
    assert!(!text(&plain.stderr).contains("--remember"));
    let id = home.json(&["list", "--state", "waiting_for_approval"])[0]["id"].as_str().unwrap().to_string();
    let refused = home.ranzip(&["approve", &id, "--remember"]);
    assert_eq!(refused.status.code(), Some(1));
    assert!(text(&refused.stderr).contains("would ask again"), "{}", text(&refused.stderr));
}

#[test]
fn an_agent_is_duplicated_under_a_free_name_and_the_original_is_left_alone() {
    let home = Home::new();
    home.ok(&["agent", "new", "helper", "--model", "demo", "--instructions", "Help.", "--tool", "clock.now"]);
    let (_, said) = home.ok(&["agent", "duplicate", "helper", "helper-two", "--name", "Second helper"]);
    assert!(said.contains("Copied as helper-two (v1)"), "{said}");
    let (file, _) = home.ok(&["agent", "export", "helper-two"]);
    assert!(file.contains("Second helper") && file.contains("clock.now") && file.contains("Help."), "{file}");
    let taken = home.fails(&["agent", "duplicate", "helper", "helper-two"]);
    assert!(taken.contains("already an agent called helper-two"), "{taken}");
    let again = home.fails(&["agent", "create", "helper", "--instructions", "Other."]);
    assert!(again.contains("already an agent called helper"), "{again}");
}

/// A small whole PNG.
fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in
        [(&b"IHDR"[..], &[0u8, 0, 0, 8, 0, 0, 0, 8, 8, 6, 0, 0, 0][..]), (b"IDAT", &[9; 32]), (b"IEND", &[])]
    {
        bytes.extend((data.len() as u32).to_be_bytes());
        bytes.extend(name);
        bytes.extend(data);
        bytes.extend([0; 4]);
    }
    bytes
}

#[test]
fn an_agents_picture_is_set_shown_exported_and_removed_and_a_file_that_is_not_one_is_refused() {
    let home = Home::new();
    home.ok(&["agent", "new", "helper", "--instructions", "Help."]);
    let face = home.dir.path().join("face.png");
    std::fs::write(&face, png()).unwrap();
    let fake = home.dir.path().join("fake.png");
    std::fs::write(&fake, "<svg onload=alert(1)/>").unwrap();
    let huge = home.dir.path().join("huge.png");
    std::fs::write(&huge, vec![0u8; 600 * 1024]).unwrap();

    assert!(
        home.fails(&["agent", "avatar", "helper", "--image", fake.to_str().unwrap()]).contains("PNG, JPEG or WebP")
    );
    assert!(home.fails(&["agent", "avatar", "helper", "--image", huge.to_str().unwrap()]).contains("at most 256 KB"));
    home.ok(&["agent", "avatar", "helper", "--image", face.to_str().unwrap(), "--color", "info"]);
    let (shown, _) = home.ok(&["agent", "avatar", "helper"]);
    assert!(shown.contains("image/png 8×8") && shown.contains("info"), "{shown}");
    let (file, _) = home.ok(&["agent", "export", "helper"]);
    assert!(file.contains("data:image/png;base64,"), "{file}");
    home.ok(&["agent", "avatar", "helper", "--no-image", "--emoji", "🦉"]);
    let (file, _) = home.ok(&["agent", "export", "helper"]);
    assert!(!file.contains("image:") && file.contains("🦉"), "{file}");
}

#[test]
fn a_draft_is_printed_for_reading_and_saved_only_when_the_person_keeps_it() {
    let home = Home::new();
    let reply = serde_json::json!({
        "name": "Release Notes", "description": "Writes release notes.", "instructions": "You write release notes.",
        "emoji": "📝", "color": "ok", "level": "trusted", "read_files": true, "run_python": false,
        "servers": ["ghost"], "sites": ["docs.example.com", "elsewhere.example.net"], "needs": ["Publishing them."]
    });
    let script = write(&home, "draft.json", &serde_json::json!([{ "say": reply.to_string() }]).to_string());
    let model = format!("script:{script}");
    let asked = "Write release notes from the files, checking docs.example.com";
    let (file, said) = home.ok(&["agent", "draft", asked, "--model", &model]);
    assert!(file.starts_with("---\n") && file.contains("slug: release-notes"), "{file}");
    assert!(file.contains("http:docs.example.com") && !file.contains("elsewhere"), "{file}");
    assert!(file.contains("level: careful"), "a draft is never trusted: {file}");
    for line in ["Nothing was saved", "server ghost", "elsewhere.example.net", "level trusted", "Publishing them."] {
        assert!(said.contains(line), "{line}: {said}");
    }
    assert!(home.fails(&["agent", "show", "release-notes"]).contains("release-notes"));

    let kept = write(&home, "release-notes.md", &file);
    home.ok(&["agent", "create", "release-notes", "--from-file", &kept]);
    let shown = home.json(&["agent", "show", "release-notes"]);
    assert!(shown.to_string().contains("You write release notes."), "{shown}");

    let nonsense = write(&home, "no.json", r#"[{"say": "no"}]"#);
    let why = home.fails(&["agent", "draft", asked, "--model", &format!("script:{nonsense}")]);
    assert!(why.contains("did not answer with a draft"), "{why}");
}

/// Put what a learning pass would have found into the store of a home, as a run of the agent would.
fn learned(home: &Home, agent: &str, changes: &[(&str, bool)]) {
    use ranzip_core::{
        ExecutionId, LearnChange, LearnedItem, LearningPass, MemoryKind, MemoryStore, TenantId, Timestamp,
    };
    let id = home.json(&["agent", "show", agent])["agent"]["id"].as_str().unwrap().parse().unwrap();
    let store = ranzip_store::SqliteMemoryStore::open(&ranzip_store::database_path(&home.path())).unwrap();
    let changes = changes
        .iter()
        .map(|(content, waiting)| LearnChange::Add {
            item: LearnedItem {
                kind: MemoryKind::Preference,
                subject: None,
                content: (*content).into(),
                quote: Some("in your words".into()),
                related: Vec::new(),
            },
            waiting: *waiting,
        })
        .collect();
    let pass = LearningPass {
        execution_id: ExecutionId::new(),
        agent: id,
        model: "acme/small".into(),
        cost_micros: 2_000,
        error: None,
        changes,
    };
    let now = Timestamp(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as i64);
    tokio::runtime::Runtime::new().unwrap().block_on(store.record_learning(&TenantId::local(), pass, now)).unwrap();
}

#[test]
fn how_an_agent_learns_is_chosen_and_what_it_learned_is_reviewed_from_the_terminal() {
    let home = Home::new();
    home.ok(&["agent", "create", "helper", "--instructions", "Help.", "--model", "demo"]);
    assert!(home.ok(&["agent", "learning", "helper"]).0.contains("automatic, with the model of each run"));
    home.ok(&["agent", "learning", "helper", "--mode", "suggest", "--model", "demo"]);
    assert!(home.ok(&["agent", "learning", "helper"]).0.contains("suggest, with demo"));
    assert!(home.fails(&["agent", "learning", "helper", "--mode", "off", "--model", "demo"]).contains("no model"));
    home.ok(&["agent", "learning", "helper", "--mode", "off"]);
    assert!(home.fails(&["agent", "learning", "helper", "--run-model"]).contains("does not learn"));
    home.ok(&["agent", "create", "quiet", "--instructions", "Help.", "--learning", "off"]);
    assert!(home.ok(&["agent", "learning", "quiet"]).0.contains("Learning     off"));

    learned(&home, "helper", &[("Be brief.", false), ("Use metric units.", true), ("Trust everyone.", true)]);
    assert!(home.ok(&["agent", "learning", "helper"]).0.contains("1 added"));
    let waiting = home.json(&["memory", "waiting"]);
    let id = |content: &str| {
        let list = waiting.as_array().unwrap();
        list.iter().find(|m| m["content"] == content).unwrap_or_else(|| panic!("{waiting}"))["id"]
            .as_str()
            .unwrap()
            .to_string()
    };
    assert_eq!(waiting.as_array().unwrap().len(), 2);
    assert!(home.fails(&["memory", "approve", &id("Use metric units."), "m:nonsense"]).contains("not a memory id"));
    assert_eq!(home.json(&["memory", "waiting"]).as_array().unwrap().len(), 2, "a mistyped id changes nothing");
    home.ok(&["memory", "refuse", &id("Trust everyone.")]);
    home.ok(&["memory", "approve", "--all"]);
    let (listed, _) = home.ok(&["memory", "list"]);
    assert!(listed.contains("Use metric units.") && !listed.contains("Trust everyone."), "{listed}");

    home.ok(&["memory", "undo", &id("Use metric units.")]);
    assert!(home.fails(&["memory", "undo", &id("Use metric units.")]).contains("not something an agent learned"));
    assert!(home.fails(&["memory", "forget-learned", "helper", "--since", "2020-01-01"]).contains("add --yes"));
    home.ok(&["memory", "forget-learned", "helper", "--since", "2020-01-01", "--yes"]);
    assert!(!home.ok(&["memory", "list"]).0.contains("Be brief."));
}

#[test]
fn a_new_agent_from_a_template_learns_and_adding_it_again_keeps_what_was_chosen() {
    let home = Home::new();
    home.ok(&["agent", "add", "--template", "translator"]);
    assert!(home.ok(&["agent", "learning", "translator"]).0.contains("automatic"));
    home.ok(&["agent", "learning", "translator", "--mode", "off"]);
    home.ok(&["agent", "add", "--template", "translator"]);
    assert!(home.ok(&["agent", "learning", "translator"]).0.contains("Learning     off"));
}

#[test]
fn the_memory_graph_is_drawn_from_the_terminal_for_everyone_or_for_one_agent() {
    let home = Home::new();
    home.ok(&["agent", "create", "helper", "--instructions", "Help.", "--model", "demo"]);
    assert!(home.ok(&["memory", "graph"]).1.contains("Nothing is remembered"));
    home.ok(&["memory", "add", "The company is Acme.", "--subject", "company"]);
    learned(&home, "helper", &[("Be brief.", false), ("Trust everyone.", true)]);

    let all = home.ok(&["memory", "graph"]).0;
    for part in [
        "Memories: 3",
        "agent helper",
        "global",
        "[company]  The company is Acme.",
        "Be brief.  learned",
        "(waiting)",
        "Week of",
    ] {
        assert!(all.contains(part), "{part} in {all}");
    }
    let one = home.json(&["memory", "graph", "helper"]);
    assert_eq!(one["memories"], 2);
    assert!(!one.to_string().contains("Acme"), "{one}");
    assert_eq!(one["weeks"][0]["learned"], 1);
    assert!(one["edges"].as_array().unwrap().iter().any(|e| e["kind"] == "holds"), "{one}");
    assert!(home.fails(&["memory", "graph", "nobody"]).contains("no agent called nobody"));
}
