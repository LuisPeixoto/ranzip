//! What proves that a piece of software does what was approved (ADR-0109).
//!
//! A criterion of the requirements (`R1.1`) is proved by a command that exits 0 or by a short walk through the built system in a browser;
//! a screen of the approved set is proved by opening the built page and finding in it what the approved screen has. Ranzip runs every
//! proof itself, on the tree as it stands, and keeps the result: a model never writes one. At hand-over Ranzip runs them all again.

use serde::{Deserialize, Serialize};

use crate::error::{Error, Result};
use crate::image::ImageRef;
use crate::time::Timestamp;

/// The most proofs of criteria a work keeps.
pub const MAX_PROOFS: usize = 400;
/// The most proofs of screens a work keeps.
pub const MAX_SCREEN_PROOFS: usize = 150;
/// The most steps a walk through the system has.
pub const MAX_STEPS: usize = 30;
/// The most pictures one run keeps.
pub const MAX_RUN_IMAGES: usize = 4;
/// The most text a run keeps of what happened.
pub const MAX_DETAIL: usize = 4_000;
/// The share of an approved screen's controls that must be on the built page.
pub const SCREEN_CONTROLS_SHARE: f64 = 0.8;

fn invalid<T>(message: impl Into<String>) -> Result<T> {
    Err(Error::InvalidInput(message.into()))
}

/// How the application of the work is started, so a proof can start it again by itself.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct AppSpec {
    /// The program.
    pub program: String,
    /// Its arguments.
    #[serde(default)]
    pub args: Vec<String>,
    /// The folder of the copy it runs in, relative to its top.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cwd: Option<String>,
    /// How long it has to start listening.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ready_seconds: Option<u64>,
}

/// One thing a person would do to the page. Controls are named by what a person reads on them, never by a number, which changes from one
/// look to the next.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProofStep {
    /// `click`, `check`, `type`, `select` or `press`.
    pub action: String,
    /// The text on the control, its placeholder or its label.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// What to type, the option to select, or the key to press.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<String>,
}

/// What a proof does.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum ProofKind {
    /// A command in the copy that has to exit 0.
    Command {
        /// The program.
        program: String,
        /// Its arguments.
        #[serde(default)]
        args: Vec<String>,
        /// The folder it runs in.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        cwd: Option<String>,
    },
    /// A walk through the built system: start it, open a page, do the steps, and find the words that show it worked.
    Browser {
        /// How to start the system.
        app: AppSpec,
        /// The page to open.
        path: String,
        /// `desktop` or `mobile`.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        viewport: Option<String>,
        /// What to do there.
        #[serde(default)]
        steps: Vec<ProofStep>,
        /// Words that have to be on the page at the end.
        #[serde(default)]
        expect: Vec<String>,
    },
}

/// One run of a proof.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProofRun {
    /// Whether it held.
    pub passed: bool,
    /// The commit of the copy it ran on.
    pub tree: String,
    /// When.
    pub at: Timestamp,
    /// What happened, in words: what failed, or what was seen.
    pub detail: String,
    /// What it looked like.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub images: Vec<ImageRef>,
}

/// A proof of one or more criteria.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct CriterionProof {
    /// The criteria it proves: `R1.1` …
    pub criteria: Vec<String>,
    /// What it does.
    pub kind: ProofKind,
    /// The latest run.
    #[serde(default)]
    pub last: Option<ProofRun>,
}

/// A proof that a built page has what the approved screen shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ScreenProof {
    /// The approved screen, relative to `docs/screens/`.
    pub screen: String,
    /// How to start the system.
    pub app: AppSpec,
    /// The page of the system that is that screen.
    pub path: String,
    /// `desktop` or `mobile`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub viewport: Option<String>,
    /// What to do on the page before it is compared, when the approved screen shows a state no address opens (an error, a result).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub steps: Vec<ProofStep>,
    /// The latest run.
    #[serde(default)]
    pub last: Option<ProofRun>,
}

/// A criterion no machine can prove, or a screen no comparison can settle, accepted by a person by name.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Acceptance {
    /// The criterion.
    pub criterion: String,
    /// Who accepted it.
    pub by: String,
    /// When.
    pub at: Timestamp,
}

/// Whether `text` is the name of a screen: a file of `docs/screens/`, with no folder in it.
pub fn is_screen_name(text: &str) -> bool {
    text.len() > ".html".len()
        && text.len() <= 200
        && text.to_ascii_lowercase().ends_with(".html")
        && !text.contains(['/', '\\'])
        && !text.contains("..")
}

/// Whether `text` is an acceptance criterion name: `R` and a number, a dot and a number.
pub fn is_criterion_id(text: &str) -> bool {
    let Some(rest) = text.strip_prefix('R') else { return false };
    let Some((a, b)) = rest.split_once('.') else { return false };
    let number = |s: &str| !s.is_empty() && s.len() <= 3 && s.bytes().all(|c| c.is_ascii_digit());
    number(a) && number(b)
}

/// Whether an interpreter is given its program on the command line (`node -e`, `python -c`, `sh -c` …). Only its own options are
/// looked at: what follows the script's name belongs to the script.
fn runs_inline_code(program: &str, args: &[String]) -> bool {
    let name = program.strip_suffix(".exe").unwrap_or(program);
    // The options that take the program, and those that take a value which is not the script's name.
    let (short, long, valued): (&[char], &[&str], &[&str]) = match name {
        "node" | "nodejs" | "bun" => {
            (&['e', 'p'], &["--eval", "--print"], &["-r", "--require", "--import", "--loader"])
        }
        "python" | "python3" | "pypy" | "pypy3" => (&['c'], &[], &["-W", "-X"]),
        "sh" | "bash" | "zsh" | "dash" | "ksh" => (&['c'], &[], &["-o"]),
        "ruby" => (&['e'], &[], &["-r", "-I"]),
        "perl" => (&['e', 'E'], &[], &["-I", "-M"]),
        "php" => (&['r'], &["--run"], &["-c", "-d"]),
        "deno" => return args.first().is_some_and(|a| a == "eval"),
        _ => return false,
    };
    let mut rest = args.iter();
    while let Some(arg) = rest.next() {
        // The module or the script ends the interpreter's own options.
        if arg == "--" || arg == "-m" || !arg.starts_with('-') {
            return false;
        }
        if let Some(word) = arg.strip_prefix("--") {
            let option = format!("--{}", word.split('=').next().unwrap_or(word));
            if long.contains(&option.as_str()) {
                return true;
            }
        } else if arg[1..].chars().any(|c| short.contains(&c)) && !valued.contains(&arg.as_str()) {
            return true;
        }
        if valued.contains(&arg.as_str()) {
            rest.next();
        }
    }
    false
}

impl ProofKind {
    /// Check what a proof asks before anything runs.
    pub fn validate(&self) -> Result<()> {
        match self {
            ProofKind::Command { program, args, .. } => {
                if program.trim().is_empty() || program.len() > 1_000 || args.len() > 128 {
                    return invalid("A command proof has a program and at most 128 arguments.");
                }
                // A program that only says something, or nothing, proves nothing: it exits 0 whatever the system does.
                let name = program.rsplit(['/', '\\']).next().unwrap_or(program).to_ascii_lowercase();
                if matches!(name.as_str(), "echo" | "true" | "printf" | "sleep" | "yes" | ":" | "cat" | "date") {
                    return invalid(format!(
                        "`{name}` proves nothing, because it succeeds whatever the system does. Run the tests, the build or a check of the system."
                    ));
                }
                if name == "env" {
                    return invalid("Run the program itself, not through `env`.");
                }
                if runs_inline_code(&name, args) {
                    return invalid(format!(
                        "A proof runs something that is in the work, not code written on the command line: nobody reads that in the diff. Put the check in a test file and run `{name}` on it."
                    ));
                }
            }
            ProofKind::Browser { path, steps, expect, viewport, app } => {
                if app.program.trim().is_empty() {
                    return invalid("A browser proof says how to start the system: its program and arguments.");
                }
                if !path.starts_with('/') || path.starts_with("//") || path.len() > 512 {
                    return invalid("A page is a path of the system starting with /, such as /tickets.");
                }
                if steps.len() > MAX_STEPS || expect.len() > 20 {
                    return invalid(format!("A walk has at most {MAX_STEPS} steps and 20 expected texts."));
                }
                if !matches!(viewport.as_deref(), None | Some("desktop") | Some("mobile")) {
                    return invalid("The window is desktop or mobile.");
                }
                for step in steps {
                    let needs_label = matches!(step.action.as_str(), "click" | "check" | "type" | "select");
                    let needs_value = matches!(step.action.as_str(), "type" | "select" | "press");
                    if !matches!(step.action.as_str(), "click" | "check" | "type" | "select" | "press") {
                        return invalid(format!(
                            "`{}` is not a step: use click, type, select, check or press.",
                            step.action
                        ));
                    }
                    if needs_label && step.label.as_deref().is_none_or(|l| l.trim().is_empty()) {
                        return invalid(format!(
                            "A `{}` step names the control by the words on it (`label`).",
                            step.action
                        ));
                    }
                    if needs_value && step.value.is_none() {
                        return invalid(format!("A `{}` step needs a `value`.", step.action));
                    }
                }
                if expect.iter().any(|e| e.trim().is_empty() || e.len() > 300) {
                    return invalid("An expected text is a few words.");
                }
                if steps.is_empty() && expect.is_empty() {
                    return invalid("A walk has to show something: give steps, or the words that must be on the page.");
                }
            }
        }
        Ok(())
    }
}

/// What a page shows, as words: enough to tell whether a built page is the approved one.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PageWords {
    /// The headings.
    pub headings: Vec<String>,
    /// What a person can use: the text of buttons and links, the labels and placeholders of fields.
    pub controls: Vec<String>,
}

/// What a comparison of the built page with the approved one found.
#[derive(Clone, Debug, PartialEq)]
pub struct ScreenCheck {
    /// Headings of the approved screen the built page does not have.
    pub missing_headings: Vec<String>,
    /// Controls of the approved screen the built page does not have.
    pub missing_controls: Vec<String>,
    /// How many controls the approved screen has.
    pub controls: usize,
    /// Whether the built page is the approved screen: every heading and at least [`SCREEN_CONTROLS_SHARE`] of the controls are there.
    pub matches: bool,
}

fn normal(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// Compare a built page with the approved screen: every heading and four of five controls of the approved screen have to be on the built
/// page, whatever the case or the spacing. What the screens say as data (a name, a date) is never compared, only what is the screen's own.
pub fn compare_screen(approved: &PageWords, built: &PageWords) -> ScreenCheck {
    let on_page = |wanted: &str, found: &[String]| {
        let wanted = normal(wanted);
        // The built text holds the approved words ("Save changes" holds "Save"); the other way round would let any short word match.
        found.iter().map(|f| normal(f)).any(|f| f.contains(&wanted))
    };
    let missing_headings: Vec<String> =
        approved.headings.iter().filter(|h| !normal(h).is_empty() && !on_page(h, &built.headings)).cloned().collect();
    let wanted: Vec<&String> = approved.controls.iter().filter(|c| !normal(c).is_empty()).collect();
    let mut all_built = built.controls.clone();
    all_built.extend(built.headings.iter().cloned());
    let missing_controls: Vec<String> =
        wanted.iter().filter(|c| !on_page(c, &all_built)).map(|c| (*c).clone()).collect();
    let found = wanted.len() - missing_controls.len();
    let enough = wanted.is_empty() || (found as f64) / (wanted.len() as f64) >= SCREEN_CONTROLS_SHARE;
    let has_something = !approved.headings.is_empty() || !wanted.is_empty();
    ScreenCheck {
        matches: has_something && missing_headings.is_empty() && enough,
        missing_headings,
        missing_controls,
        controls: wanted.len(),
    }
}

/// What a person reads of a check that failed.
pub fn describe_screen_check(check: &ScreenCheck) -> String {
    let mut parts = Vec::new();
    if !check.missing_headings.is_empty() {
        parts.push(format!("headings missing: {}", check.missing_headings.join("; ")));
    }
    if !check.missing_controls.is_empty() {
        parts.push(format!(
            "{} of {} controls missing: {}",
            check.missing_controls.len(),
            check.controls,
            check.missing_controls.join("; ")
        ));
    }
    if parts.is_empty() && !check.matches {
        parts.push("the approved screen shows nothing to compare with".to_string());
    }
    parts.join(". ")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn words(headings: &[&str], controls: &[&str]) -> PageWords {
        PageWords {
            headings: headings.iter().map(|s| s.to_string()).collect(),
            controls: controls.iter().map(|s| s.to_string()).collect(),
        }
    }

    #[test]
    fn a_criterion_is_named_the_way_the_requirements_name_it() {
        for ok in ["R1.1", "R12.30", "R999.999"] {
            assert!(is_criterion_id(ok), "{ok}");
        }
        for bad in ["R1", "r1.1", "R1.", "R.1", "R1.1.1", "R1000.1", "R1.a", "", "1.1", "R1.1 "] {
            assert!(!is_criterion_id(bad), "{bad:?}");
        }
    }

    #[test]
    fn the_built_page_is_the_approved_screen_when_every_heading_and_four_of_five_controls_are_there() {
        let approved =
            words(&["Tickets", "New ticket"], &["Save", "Cancel", "Ticket title", "Priority", "Search tickets"]);
        let same =
            words(&["tickets", "NEW  ticket"], &["Save", "Cancel", "Ticket title", "Priority", "Search tickets"]);
        assert!(compare_screen(&approved, &same).matches);
        // One control of five missing is 80 %: still the screen. Two are not.
        let four = words(&["Tickets", "New ticket"], &["Save", "Cancel", "Ticket title", "Priority"]);
        assert!(compare_screen(&approved, &four).matches);
        let three = words(&["Tickets", "New ticket"], &["Save", "Cancel", "Ticket title"]);
        let check = compare_screen(&approved, &three);
        assert!(!check.matches && check.missing_controls == ["Priority", "Search tickets"], "{check:?}");
        // A heading missing is never enough, whatever the controls.
        let no_heading = words(&["Tickets"], &["Save", "Cancel", "Ticket title", "Priority", "Search tickets"]);
        let check = compare_screen(&approved, &no_heading);
        assert!(!check.matches && check.missing_headings == ["New ticket"]);
        assert!(describe_screen_check(&check).contains("New ticket"));
        // A blank built page is not any screen; an approved screen with nothing in it proves nothing.
        assert!(!compare_screen(&approved, &PageWords::default()).matches);
        assert!(!compare_screen(&PageWords::default(), &same).matches);
        // The text of a control can sit in a heading of the built page (a card title that is also the link): it counts.
        let heading_only =
            words(&["Tickets", "New ticket", "Save"], &["Cancel", "Ticket title", "Priority", "Search tickets"]);
        assert!(compare_screen(&approved, &heading_only).matches);
    }

    #[test]
    fn a_proof_says_what_it_does_before_anything_runs() {
        let app = AppSpec { program: "node".into(), args: vec!["server.js".into()], cwd: None, ready_seconds: None };
        let step = |action: &str, label: Option<&str>, value: Option<&str>| ProofStep {
            action: action.into(),
            label: label.map(str::to_string),
            value: value.map(str::to_string),
        };
        let walk = |steps: Vec<ProofStep>, expect: Vec<&str>, path: &str| ProofKind::Browser {
            app: app.clone(),
            path: path.into(),
            viewport: None,
            steps,
            expect: expect.into_iter().map(str::to_string).collect(),
        };
        assert!(walk(vec![step("click", Some("Save"), None)], vec!["saved"], "/").validate().is_ok());
        assert!(walk(vec![], vec!["Welcome"], "/").validate().is_ok());
        for bad in [
            walk(vec![], vec![], "/"),
            walk(vec![step("click", None, None)], vec![], "/"),
            walk(vec![step("type", Some("Name"), None)], vec![], "/"),
            walk(vec![step("evaluate", Some("x"), Some("alert(1)"))], vec![], "/"),
            walk(vec![], vec!["x"], "tickets"),
            walk(vec![], vec!["x"], "//evil.example/"),
            walk((0..=MAX_STEPS).map(|_| step("press", None, Some("Enter"))).collect(), vec![], "/"),
        ] {
            assert!(bad.validate().is_err(), "{bad:?}");
        }
        assert!(ProofKind::Command { program: "npm".into(), args: vec!["test".into()], cwd: None }.validate().is_ok());
        assert!(ProofKind::Command { program: " ".into(), args: vec![], cwd: None }.validate().is_err());
        for trivial in ["echo", "true", "/bin/echo", "printf", "sleep", "ECHO"] {
            let kind = ProofKind::Command { program: trivial.into(), args: vec!["ok".into()], cwd: None };
            assert!(kind.validate().unwrap_err().to_string().contains("proves nothing"), "{trivial}");
        }
        // Code written on the command line is not in the work: nobody reads it in the diff, and it can be written so that it does
        // nothing and still exits 0 (seen in a real run: the whole script in quotes, which the interpreter reads as a string).
        for (program, args) in [
            ("node", vec!["-e", "\"process.exit(1)\""]),
            ("/usr/local/bin/node", vec!["--eval=1"]),
            ("node", vec!["--require", "./x.js", "-p", "1"]),
            ("python3", vec!["-I", "-c", "pass"]),
            ("python", vec!["-cpass"]),
            ("sh", vec!["-ec", "exit 0"]),
            ("ruby", vec!["-e", "1"]),
            ("perl", vec!["-E", "1"]),
            ("php", vec!["-r", "1;"]),
            ("deno", vec!["eval", "1"]),
            ("env", vec!["node", "test.js"]),
        ] {
            let args = args.into_iter().map(str::to_string).collect();
            let kind = ProofKind::Command { program: program.into(), args, cwd: None };
            assert!(kind.validate().is_err(), "{program} {kind:?}");
        }
        for (program, args) in [
            ("node", vec!["--test"]),
            ("node", vec!["test/run.js", "-e", "x"]),
            ("python3", vec!["-m", "pytest", "-c", "pytest.ini"]),
            ("sh", vec!["check.sh"]),
            ("cargo", vec!["test", "-p", "app"]),
        ] {
            let args = args.into_iter().map(str::to_string).collect();
            let kind = ProofKind::Command { program: program.into(), args, cwd: None };
            assert_eq!(kind.validate(), Ok(()), "{kind:?}");
        }
        // What is kept reads back the same.
        let kept = serde_json::to_string(&walk(vec![step("click", Some("Save"), None)], vec!["ok"], "/")).unwrap();
        assert!(kept.contains(r#""kind":"browser""#));
        assert_eq!(serde_json::from_str::<ProofKind>(&kept).unwrap().validate(), Ok(()));
    }
}
