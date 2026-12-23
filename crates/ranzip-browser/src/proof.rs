//! Running the proofs of a work (ADR-0109): start the system, open it in the confined browser, do what a person would, and say whether
//! it held. Each run starts its own application and browser and ends them, so a proof never depends on what an agent left running.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ranzip_core::{AppSpec, PageWords, ProofStep, compare_screen, describe_screen_check};
use ranzip_sandbox::service::{Service, ServiceSpec, free_port};
use ranzip_sandbox::trial::Trial;
use ranzip_sandbox::{ExecConfig, plan_trial};
use serde_json::{Value, json};

use crate::session::{Browser, Launch, PageReport, Viewport, browser_dir};

/// What a walk through the system found.
#[derive(Debug)]
pub struct WalkOutcome {
    /// It did everything and the system was not broken at any point.
    pub passed: bool,
    /// What happened, in words.
    pub detail: String,
    /// What the page looked like at the end, PNG.
    pub picture: Option<Vec<u8>>,
}

/// What the check of a screen found.
#[derive(Debug)]
pub struct ScreenOutcome {
    /// The built page is the approved screen and was not broken.
    pub passed: bool,
    /// What matched and what did not.
    pub detail: String,
    /// The built page, PNG.
    pub built: Option<Vec<u8>>,
    /// The approved screen drawn the same way, PNG.
    pub approved: Option<Vec<u8>>,
}

/// An application and a browser looking at it, for one proof.
struct Run {
    service: Service,
    browser: Browser,
    /// The browser's profile folder, which only this proof uses.
    own_dir: PathBuf,
    /// The throwaway copy the application runs in (ADR-0114).
    trial: Trial,
}

impl Run {
    async fn start(config: &ExecConfig, root: &Path, app: &AppSpec, viewport: Viewport) -> Result<Run, String> {
        let port = free_port().map_err(|e| format!("No port could be chosen: {e}"))?;
        let mut args = json!({"program": app.program, "args": app.args});
        if let Some(cwd) = &app.cwd {
            args["cwd"] = json!(cwd);
        }
        if let Some(seconds) = app.ready_seconds {
            args["ready_seconds"] = json!(seconds);
        }
        let root = std::fs::canonicalize(root).map_err(|e| format!("The workspace folder cannot be used: {e}"))?;
        let trial = Trial::make(config, &root, &format!("proof-{port}"))
            .map_err(|e| format!("No copy to try the system in could be made: {e}"))?;
        let plan = plan_trial(config, &root, &trial.tree, &args, port).map_err(|e| match e {
            ranzip_core::ToolError::Failed(t) | ranzip_core::ToolError::Retryable(t) => t,
        })?;
        let ready = plan.ready_seconds.map_or(Duration::from_secs(30), Duration::from_secs);
        let service = Service::start(
            &plan.native,
            ServiceSpec {
                program: plan.program.clone(),
                args: plan.args.clone(),
                cwd: plan.cwd.clone(),
                env: plan.env.clone(),
                port,
                ready_within: ready,
            },
        )
        .await
        .map_err(|e| ranzip_core::redact_text(&e.0))?;
        let mut service = service;
        let chrome = crate::chrome::find_chrome().ok_or_else(|| {
            "No browser was found. Install Google Chrome, Chromium or Edge, or set RANZIP_CHROME to the file of one.".to_string()
        })?;
        let state = ranzip_sandbox::exec_state_dir(config, &root);
        let own_dir = browser_dir(&state).join(format!("proof-{port}"));
        let _ = std::fs::remove_dir_all(&own_dir);
        let launched = Browser::launch(Launch {
            chrome,
            own_dir: own_dir.clone(),
            data_home: config.data_home.clone(),
            port,
            viewport,
        })
        .await;
        match launched {
            Ok(browser) => Ok(Run { service, browser, own_dir, trial }),
            Err(e) => {
                service.stop().await;
                let _ = std::fs::remove_dir_all(&own_dir);
                Err(e)
            }
        }
    }

    async fn end(mut self) {
        self.browser.close().await;
        self.service.stop().await;
        // A profile is a few hundred megabytes of cache after a walk, and every hand-over runs every proof again.
        let _ = std::fs::remove_dir_all(&self.own_dir);
        // A copy that cannot be counted now is left there, and counted when the list is next read.
        if let Err(e) = self.trial.end() {
            tracing::warn!("the copy a proof ran in was not counted: {e}");
        }
    }
}

fn viewport_of(word: Option<&str>) -> Viewport {
    word.and_then(Viewport::parse).unwrap_or(Viewport::Desktop)
}

/// What a page offers a person, as words.
pub fn words_of(report: &PageReport) -> PageWords {
    let mut controls: Vec<String> = Vec::new();
    for control in &report.controls {
        for key in ["label", "placeholder"] {
            if let Some(text) = control.get(key).and_then(Value::as_str)
                && !text.trim().is_empty()
                && !controls.iter().any(|c| c == text)
            {
                controls.push(text.to_string());
            }
        }
    }
    PageWords { headings: report.headings.clone(), controls }
}

fn normal(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ").to_lowercase()
}

/// The control a person means by the words on it: the one whose label or placeholder is those words, or else the first that holds them.
pub fn find_control(controls: &[Value], wanted: &str) -> Result<u32, String> {
    let wanted_n = normal(wanted);
    let texts = |c: &Value| -> Vec<String> {
        ["label", "placeholder"].iter().filter_map(|k| c.get(*k).and_then(Value::as_str)).map(normal).collect()
    };
    let number = |c: &Value| c.get("ref").and_then(Value::as_u64).map(|n| n as u32);
    let exact = controls.iter().find(|c| texts(c).contains(&wanted_n));
    let partial = || controls.iter().find(|c| texts(c).iter().any(|t| t.contains(&wanted_n)));
    match exact.or_else(partial).and_then(number) {
        Some(n) => Ok(n),
        None => {
            let shown: Vec<String> = controls
                .iter()
                .filter_map(|c| c.get("label").and_then(Value::as_str).filter(|l| !l.is_empty()).map(str::to_string))
                .take(12)
                .collect();
            Err(format!("There is no control “{wanted}” on the page. What is there: {}.", shown.join("; ")))
        }
    }
}

/// Walk through the system the way a person would and say whether it held: nothing broke on the way, every step could be done, and the
/// words that had to be there are there.
pub async fn run_walk(
    config: &ExecConfig,
    root: &Path,
    app: &AppSpec,
    path: &str,
    viewport: Option<&str>,
    steps: &[ProofStep],
    expect: &[String],
) -> Result<WalkOutcome, String> {
    let viewport = viewport_of(viewport);
    let run = Run::start(config, root, app, viewport).await?;
    let outcome = walk(&run.browser, path, viewport, steps, expect).await;
    run.end().await;
    outcome
}

/// What a walk did and found on the way.
#[derive(Default)]
struct Walked {
    /// Each step, as words.
    said: Vec<String>,
    /// What broke.
    problems: Vec<String>,
    /// The step that could not be done, after which none was tried: the proof did not fit the page, which by itself breaks nothing.
    stopped: Option<String>,
    /// Requests that were refused.
    blocked: Vec<String>,
    /// Answers that refused what a step sent (400, 401, 403, 409, 422): a system doing its job, said but not held against it.
    refused_input: Vec<String>,
}

/// Whether a problem the browser noted is the system refusing what it was sent: `/path returned` 400 or 422 (bad input), 401 (a wrong
/// password), 403 (not allowed) or 409 (a conflict). Opening a page is never sending something, so a page that opens like that is
/// broken; a missing page or a failing server is broken either way; and what the page logged itself is not this.
fn is_refused_input(problem: &str) -> bool {
    problem.starts_with('/')
        && [400, 401, 403, 409, 422].iter().any(|status| problem.ends_with(&format!(" returned {status}")))
}

/// Take from what was refused what a walk with no expected words cannot let pass: 401, 403 and 409 are how a sign-in or a permission
/// that does not work answers too, and only the words the person should then see tell the two apart.
fn unexplained_refusals(refused: &mut Vec<String>, expect: &[String]) -> Vec<String> {
    if !expect.is_empty() {
        return Vec::new();
    }
    let (held, said): (Vec<_>, Vec<_>) = std::mem::take(refused)
        .into_iter()
        .partition(|p| [401, 403, 409].iter().any(|status| p.ends_with(&format!(" returned {status}"))));
    *refused = said;
    held
}

/// Do the steps on the page `start` shows, one after the other, until one cannot be done.
async fn take_steps(browser: &Browser, start: &PageReport, steps: &[ProofStep]) -> Result<Walked, String> {
    let mut walked = Walked::default();
    let mut report = start.clone();
    for (n, step) in steps.iter().enumerate() {
        let reference = match step.action.as_str() {
            "press" => None,
            _ => match find_control(&report.controls, step.label.as_deref().unwrap_or_default()) {
                Ok(r) => Some(r),
                Err(why) => {
                    walked.stopped = Some(format!("step {}: {why}", n + 1));
                    break;
                }
            },
        };
        if let Err(why) = browser.act(&step.action, reference, step.value.as_deref()).await {
            walked.stopped = Some(format!("step {}: {why}", n + 1));
            break;
        }
        walked.said.push(match (&step.label, &step.value) {
            (Some(l), Some(v)) if step.action == "type" => format!("typed “{v}” in {l}"),
            (Some(l), _) => format!("{} {l}", step.action),
            (None, Some(v)) => format!("pressed {v}"),
            _ => step.action.clone(),
        });
        let mut now = browser.look(false).await?;
        for problem in now.problems.drain(..) {
            // What the page answers to what was just typed or clicked may rightly be a refusal of the input.
            if is_refused_input(&problem) {
                walked.refused_input.push(problem);
            } else {
                walked.problems.push(problem);
            }
        }
        walked.blocked.append(&mut now.blocked);
        report = now;
    }
    Ok(walked)
}

async fn walk(
    browser: &Browser,
    path: &str,
    viewport: Viewport,
    steps: &[ProofStep],
    expect: &[String],
) -> Result<WalkOutcome, String> {
    let mut problems: Vec<String> = Vec::new();
    let mut refused: Vec<String> = Vec::new();
    let mut said: Vec<String> = vec![format!("opened {path}")];
    let mut report = browser.open(path, viewport).await?;
    problems.append(&mut report.problems);
    let mut walked = take_steps(browser, &report, steps).await?;
    problems.append(&mut walked.problems);
    problems.extend(walked.stopped.take());
    problems.extend(unexplained_refusals(&mut walked.refused_input, expect));
    refused.append(&mut walked.blocked);
    said.append(&mut walked.said);
    said.append(&mut walked.refused_input);
    let mut last = browser.look(true).await?;
    problems.append(&mut last.problems);
    refused.append(&mut last.blocked);
    refused.dedup();
    let shown = normal(&format!("{} {} {}", last.title, last.headings.join(" "), last.text));
    let missing: Vec<&String> = expect.iter().filter(|e| !shown.contains(&normal(e))).collect();
    problems.dedup();
    let mut detail = said.join(", then ");
    // The page asked something other than its own application: refused, and said, though it does not fail the proof by itself.
    if !refused.is_empty() {
        detail.push_str(&format!("; refused (not the application): {}", refused.join(", ")));
    }
    if problems.is_empty() && missing.is_empty() {
        if !expect.is_empty() {
            detail.push_str(&format!("; found: {}", expect.join("; ")));
        }
        return Ok(WalkOutcome { passed: true, detail, picture: last.screenshot });
    }
    if !problems.is_empty() {
        detail.push_str(&format!("; BROKEN: {}", problems.join(" | ")));
    }
    if !missing.is_empty() {
        detail.push_str(&format!(
            "; not on the page: {}",
            missing.iter().map(|m| format!("“{m}”")).collect::<Vec<_>>().join(", ")
        ));
    }
    Ok(WalkOutcome { passed: false, detail, picture: last.screenshot })
}

/// Open the built page and the approved screen in the same browser and compare what a person would find on each (ADR-0109): every
/// heading and four of five controls of the approved screen have to be on the built page, and the built page must not be broken.
pub async fn run_screen(
    config: &ExecConfig,
    root: &Path,
    app: &AppSpec,
    path: &str,
    viewport: Option<&str>,
    steps: &[ProofStep],
    approved_html: &str,
) -> Result<ScreenOutcome, String> {
    let viewport = viewport_of(viewport);
    let run = Run::start(config, root, app, viewport).await?;
    let outcome = screen(&run.browser, path, viewport, steps, approved_html).await;
    run.end().await;
    outcome
}

async fn screen(
    browser: &Browser,
    path: &str,
    viewport: Viewport,
    steps: &[ProofStep],
    approved_html: &str,
) -> Result<ScreenOutcome, String> {
    let opened = browser.open(path, viewport).await?;
    let walked = take_steps(browser, &opened, steps).await?;
    let built = browser.look(true).await?;
    let mut problems = opened.problems;
    problems.extend(walked.problems);
    problems.extend(built.problems.clone());
    problems.dedup();
    let approved = browser.show_html(approved_html, viewport).await?;
    let check = compare_screen(&words_of(&approved), &words_of(&built));
    let mut detail = String::new();
    if !walked.said.is_empty() {
        detail.push_str(&format!("after {}: ", walked.said.join(", then ")));
    }
    if !walked.refused_input.is_empty() {
        detail.push_str(&format!("({}) ", walked.refused_input.join(", ")));
    }
    if check.matches {
        detail.push_str("the built page has the headings and controls of the approved screen");
    } else {
        detail.push_str(&describe_screen_check(&check));
        if steps.is_empty() {
            detail.push_str(". If the approved screen shows a state reached by using the page (an error, a confirmation), say how to reach it in `steps`");
        }
    }
    // Said before what is broken: a person who accepts the screen by name is held back by a broken page, not by this.
    if let Some(stopped) = &walked.stopped {
        detail.push_str(&format!("; the steps stopped at {stopped}"));
    }
    if !problems.is_empty() {
        detail.push_str(&format!("; BROKEN: {}", problems.join(" | ")));
    }
    Ok(ScreenOutcome {
        passed: check.matches && problems.is_empty() && walked.stopped.is_none(),
        detail,
        built: built.screenshot,
        approved: approved.screenshot,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn controls() -> Vec<Value> {
        vec![
            json!({"ref": 1, "kind": "text", "label": "Title", "placeholder": "Ticket title"}),
            json!({"ref": 2, "kind": "button", "label": "Save"}),
            json!({"ref": 3, "kind": "button", "label": "Save and close"}),
            json!({"ref": 4, "kind": "link", "label": "Back to tickets"}),
        ]
    }

    #[test]
    fn a_control_is_found_by_the_words_a_person_reads_on_it_the_exact_ones_first() {
        assert_eq!(find_control(&controls(), "Save"), Ok(2), "the exact words, not the first that holds them");
        assert_eq!(find_control(&controls(), "save and close"), Ok(3));
        assert_eq!(
            find_control(&controls(), "  ticket   TITLE "),
            Ok(1),
            "by placeholder, whatever the case and spaces"
        );
        assert_eq!(find_control(&controls(), "back"), Ok(4), "a part of the words when nothing is exact");
        let missing = find_control(&controls(), "Delete").unwrap_err();
        assert!(missing.contains("“Delete”") && missing.contains("Save"), "it says what is there: {missing}");
        assert!(find_control(&[], "x").is_err());
    }

    #[test]
    fn what_the_system_refuses_after_a_step_is_said_and_what_it_fails_is_broken() {
        for status in [400, 401, 403, 409, 422] {
            let problem = format!("/api/sign-in returned {status}");
            assert!(is_refused_input(&problem), "{problem}");
        }
        for problem in [
            "/style.css returned 404",
            "/api/tickets returned 500",
            "/api/tickets returned 429",
            "console.error: POST /api/sign-in returned 401",
            "Uncaught exception: it returned 403",
        ] {
            assert!(!is_refused_input(problem), "{problem}");
        }
    }

    #[test]
    fn a_walk_that_expects_no_words_holds_a_refused_sign_in_against_the_system() {
        let refused = || {
            vec!["/api/a returned 400".to_string(), "/api/b returned 401".to_string(), "/c returned 403".to_string()]
        };
        let mut said = refused();
        assert_eq!(unexplained_refusals(&mut said, &[]), ["/api/b returned 401", "/c returned 403"]);
        assert_eq!(said, ["/api/a returned 400"], "a refused input is said all the same, as before");
        let mut said = refused();
        assert!(unexplained_refusals(&mut said, &["Wrong password".to_string()]).is_empty());
        assert_eq!(said.len(), 3);
    }

    #[test]
    fn what_a_page_offers_is_its_headings_and_the_labels_and_placeholders_of_its_controls_once_each() {
        let report = PageReport { headings: vec!["Tickets".into()], controls: controls(), ..PageReport::default() };
        let words = words_of(&report);
        assert_eq!(words.headings, ["Tickets"]);
        assert_eq!(words.controls, ["Title", "Ticket title", "Save", "Save and close", "Back to tickets"]);
    }
}
