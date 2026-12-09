//! `ranzip org policy`, `ranzip worker edit --rank/--class/--model` and `ranzip usage`, run as a real program on a throwaway data folder
//! (ADR-0097, ADR-0098, ADR-0099).

use std::process::{Command, Output, Stdio};

use serde_json::Value;

struct Home {
    dir: tempfile::TempDir,
}

impl Home {
    fn new() -> Self {
        Self { dir: tempfile::tempdir().unwrap() }
    }

    fn ranzip(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_ranzip"))
            .arg("--home")
            .arg(self.dir.path().join("home"))
            .args(args)
            .env("RANZIP_SECRETS", "env")
            .env_remove("RANZIP_HOME")
            .stdin(Stdio::null())
            .output()
            .expect("start ranzip")
    }

    fn ok(&self, args: &[&str]) -> String {
        let out = self.ranzip(args);
        assert_eq!(out.status.code(), Some(0), "ranzip {args:?}\n{}", String::from_utf8_lossy(&out.stderr));
        String::from_utf8_lossy(&out.stdout).into_owned()
    }

    fn json(&self, args: &[&str]) -> Value {
        let mut all = vec!["--json"];
        all.extend_from_slice(args);
        let out = self.ok(&all);
        serde_json::from_str(out.lines().last().unwrap_or("null")).unwrap_or_else(|e| panic!("{e}: {out}"))
    }

    fn fails(&self, args: &[&str]) -> String {
        let out = self.ranzip(args);
        assert_ne!(out.status.code(), Some(0), "ranzip {args:?} should fail");
        String::from_utf8_lossy(&out.stderr).into_owned() + &String::from_utf8_lossy(&out.stdout)
    }

    fn hire(&self, name: &str) {
        self.ok(&["agent", "create", name, "--name", name, "--model", "demo", "--instructions", "Work."]);
        self.ok(&["org", "dept", "add", "eng", "Engineering"]);
        self.ok(&["worker", "hire", name, "--role", "Engineer", "--dept", "eng"]);
    }
}

#[test]
fn the_policy_is_shown_changed_a_piece_at_a_time_and_refused_when_it_makes_no_sense() {
    let home = Home::new();
    let shown = home.json(&["org", "policy"]);
    assert_eq!(shown["enabled"], true);
    assert_eq!(shown["escalation"], true);
    assert_eq!(shown["max_escalations"], 2);
    assert!(home.ok(&["org", "policy"]).contains("Ranzip chooses the model of delegated work"));

    let changed = home.json(&[
        "org",
        "policy",
        "--max-class",
        "standard",
        "--advanced-cap",
        "12.5",
        "--max-escalations",
        "1",
        "--class",
        "economy=local/small,local/tiny",
    ]);
    assert_eq!(changed["max_class"], "standard");
    assert_eq!(changed["advanced_weekly_cap_micros"], 12_500_000);
    assert_eq!(changed["max_escalations"], 1);
    assert_eq!(changed["class_models"]["economy"], serde_json::json!(["local/small", "local/tiny"]));
    // It was kept, and only what was said changed.
    let kept = home.json(&["org", "policy"]);
    assert_eq!((kept["max_class"].clone(), kept["escalation"].clone()), ("standard".into(), true.into()));

    let off = home.json(&[
        "org",
        "policy",
        "--off",
        "--escalation",
        "off",
        "--advanced-cap",
        "none",
        "--class",
        "economy=none",
    ]);
    assert_eq!((off["enabled"].clone(), off["escalation"].clone()), (false.into(), false.into()));
    assert!(off.get("advanced_weekly_cap_micros").is_none() && off.get("class_models").is_none(), "{off}");

    assert!(home.fails(&["org", "policy", "--max-class", "huge"]).contains("huge"));
    assert!(home.fails(&["org", "policy", "--class", "economy"]).contains("CLASS=MODELS"));
    assert!(home.fails(&["org", "policy", "--advanced-cap", "0"]).contains("above zero"));
    assert!(home.fails(&["org", "policy", "--max-escalations", "200"]).contains("4 times at most"));
    assert!(home.fails(&["org", "policy", "--escalation", "maybe"]).contains("on or off"));
}

#[test]
fn a_worker_gets_a_rank_a_class_and_a_model_and_loses_them_when_told_none() {
    let home = Home::new();
    home.hire("coder");
    let shown =
        home.json(&["worker", "edit", "coder", "--rank", "operational", "--class", "economy", "--model", "demo"]);
    assert_eq!(
        (shown["rank"].clone(), shown["class"].clone(), shown["model"].clone()),
        ("operational".into(), "economy".into(), "demo".into())
    );
    // Other edits leave them alone.
    let still = home.json(&["worker", "edit", "coder", "--role", "Senior engineer"]);
    assert_eq!(still["rank"], "operational");
    let cleared = home.json(&["worker", "edit", "coder", "--rank", "none", "--class", "none", "--model", "none"]);
    assert!(cleared.get("rank").is_none_or(Value::is_null), "{cleared}");
    assert!(
        cleared.get("class").is_none_or(Value::is_null) && cleared.get("model").is_none_or(Value::is_null),
        "{cleared}"
    );

    assert!(home.fails(&["worker", "edit", "coder", "--rank", "boss"]).contains("boss"));
    assert!(home.fails(&["worker", "edit", "coder", "--class", "gigantic"]).contains("gigantic"));
    // A model that is not a selector is refused when written.
    assert!(!home.fails(&["worker", "edit", "coder", "--model", "has spaces and \u{7}"]).is_empty());
}

#[test]
fn a_report_of_an_empty_ledger_says_so_and_a_way_that_is_not_one_is_refused() {
    let home = Home::new();
    let usage = home.json(&["usage", "--by", "agent", "--days", "7"]);
    assert_eq!(
        (usage["by"].clone(), usage["days"].clone(), usage["total"]["cost_micros"].clone()),
        ("agent".into(), 7.into(), 0.into())
    );
    assert!(usage["rows"].as_array().unwrap().is_empty());
    assert!(home.ok(&["usage"]).contains("Nothing was spent"));
    assert!(home.ok(&["usage", "quality"]).contains("No delegated task"));
    assert!(home.ok(&["usage", "savings"]).contains("Nothing to suggest yet"));
    assert!(home.ok(&["usage", "estimate", "code"]).contains("nothing to estimate from"));
    assert_eq!(home.json(&["usage", "estimate", "code", "--complexity", "high"]), serde_json::json!([]));

    assert!(home.fails(&["usage", "--by", "everything"]).contains("not a way to group"));
    assert!(home.fails(&["usage", "--days", "0"]).contains("1 to 365"));
    assert!(home.fails(&["usage", "--days", "4000"]).contains("1 to 365"));
    assert!(home.fails(&["usage", "estimate", "dancing"]).contains("dancing"));
}
