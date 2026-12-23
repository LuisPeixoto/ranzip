//! Proof at hand-over (ADR-0109): the coordinator adds proofs of the acceptance criteria and of the approved screens; Ranzip runs them in
//! the sandbox, keeps what happened, and runs every one of them again on the tree being handed over. A work built from approved
//! requirements is handed over, and delivered, only when each criterion has a proof that held on that tree (or a person accepted it by
//! name) and each approved screen was found in the built system.

use std::time::{Duration, Instant};

use ranzip_core::{
    AppSpec, CriterionProof, HeldFile, HeldWhy, Image, ImageRef, ProofKind, ProofRun, ProofStep, ScreenProof,
    holds_accounts,
};
use serde::Serialize;

use super::*;

/// The longest all the proofs of a work take, run together at hand-over.
const ALL_PROOFS_WITHIN: Duration = Duration::from_secs(20 * 60);

/// How one criterion stands, for a person and for the command line.
#[derive(Clone, Debug, Serialize)]
pub struct CriterionState {
    /// `R1.1`
    pub criterion: String,
    /// `proved`, `failed`, `stale` (it held on an earlier tree), `accepted` (by a person) or `unproved`.
    pub status: &'static str,
    /// What the latest run found.
    pub detail: Option<String>,
    /// The person who accepted it by name.
    pub accepted_by: Option<String>,
    /// What the proof looked like.
    pub images: Vec<ImageRef>,
}

/// How one approved screen stands.
#[derive(Clone, Debug, Serialize)]
pub struct ScreenState {
    /// The file in `docs/screens/`.
    pub screen: String,
    /// `proved`, `failed`, `stale`, `accepted` (by a person) or `unproved`.
    pub status: &'static str,
    /// What the check found.
    pub detail: Option<String>,
    /// Who accepted it, when a person did.
    pub accepted_by: Option<String>,
    /// The built page and the approved screen, in that order, when it was checked.
    pub images: Vec<ImageRef>,
}

/// Where a work stands on proof.
#[derive(Clone, Debug, Serialize)]
pub struct ProofsView {
    /// The work is built from approved requirements, so hand-over asks for proof.
    pub required: bool,
    /// A browser can be run here, so the screens are compared; where it cannot they are not.
    pub browser: bool,
    /// The commit of the copy the states are about.
    pub tip: Option<String>,
    /// Each criterion of the requirements.
    pub criteria: Vec<CriterionState>,
    /// Each screen of the approved set.
    pub screens: Vec<ScreenState>,
}

impl ProofsView {
    /// Whether each criterion and each screen is proved on this commit or was accepted by a person.
    pub fn all_hold(&self) -> bool {
        let holds = |status: &str| matches!(status, "proved" | "accepted");
        self.criteria.iter().all(|c| holds(c.status)) && self.screens.iter().all(|s| holds(s.status))
    }
}

/// Whether what a screen proof found is a broken interface. The one thing that is not: the page of the proof itself not being there,
/// and nothing else wrong, which is a proof left pointing at a page the system no longer has.
fn breaks(detail: &str, path: &str) -> bool {
    detail.split_once("; BROKEN: ").is_some_and(|(_, broken)| broken != format!("{path} returned 404"))
}

/// Whether `dir` is inside `root`, both as the file system resolves them: a stored path and the data folder as it was named differ
/// behind a link, and on Windows in how a path is written.
fn is_within(dir: &Path, root: &Path) -> bool {
    matches!((std::fs::canonicalize(dir), std::fs::canonicalize(root)), (Ok(dir), Ok(root)) if dir.starts_with(&root))
}

fn tool_text(error: ToolError) -> String {
    match error {
        ToolError::Failed(t) | ToolError::Retryable(t) => t,
    }
}

fn tail(text: &str, keep: usize) -> String {
    let text = text.trim();
    if text.chars().count() <= keep {
        return text.to_string();
    }
    let skip = text.chars().count() - keep;
    format!("…{}", text.chars().skip(skip).collect::<String>())
}

impl WorkService {
    fn proofs_dir(&self, id: WorkId) -> PathBuf {
        self.copies_dir().join(id.to_string()).join("proofs")
    }

    /// Keep a picture a proof made, under its hash, and say what it is. `None` when it is not a picture Ranzip accepts.
    fn keep_picture(&self, id: WorkId, png: Option<Vec<u8>>, alt: &str) -> Option<ImageRef> {
        let image = Image::read(png?).ok()?;
        let dir = self.proofs_dir(id);
        std::fs::create_dir_all(&dir).ok()?;
        let path = dir.join(format!("{}.{}", image.hash(), image.kind().extension()));
        std::fs::write(path, image.bytes()).ok()?;
        Some(image.reference(alt))
    }

    /// The bytes of a picture a proof kept, for the screen that shows it.
    pub fn proof_picture(&self, id: WorkId, hash: &str) -> Result<Vec<u8>> {
        if !ranzip_core::picture::is_picture_hash(hash) {
            return Err(Error::InvalidInput("That is not the name of a picture.".into()));
        }
        let dir = self.proofs_dir(id);
        for extension in ["png", "jpg", "webp", "gif"] {
            if let Ok(bytes) = std::fs::read(dir.join(format!("{hash}.{extension}"))) {
                return Ok(bytes);
            }
        }
        Err(Error::Missing("That picture is not kept.".into()))
    }

    /// The copy of the work and the commit it is at. With `commit`, what is in the copy is committed first, so the commit is what a
    /// proof ran on.
    pub(super) async fn tip_of(&self, work: &Work, commit: bool) -> Result<(PathBuf, String)> {
        let space = work.workspace.as_ref().ok_or_else(|| {
            Error::InvalidInput("This work has no copy of a repository, so nothing can be proved in it.".into())
        })?;
        let dir = PathBuf::from(&space.copy);
        let cancel = CancellationToken::new();
        if commit {
            let message = format!("Before hand-over: {}", work.title);
            if copy::checkpoint(&dir, &space.branch, &message, &cancel).await.map_err(tool_error)?.is_some() {
                self.update(work.id, |w| {
                    w.round_changed_the_copy();
                    Ok(())
                })
                .await?;
            }
        }
        let tip = copy::branch_tip(&dir, &space.branch, &cancel).await.map_err(tool_error)?;
        Ok((dir, tip))
    }

    /// Throw away what a proof wrote in the copy. A system that keeps its data in its own folder changed it on every proof, and the next
    /// hand-over committed it: the tree handed over was never the one reviewed, and one proof started from what another left.
    async fn after_a_proof(&self, work: &Work, dir: &Path) -> Result<()> {
        let Some(space) = &work.workspace else { return Ok(()) };
        // Nothing is ever thrown away outside the copies Ranzip made.
        if !is_within(dir, &self.copies_dir()) {
            return Err(Error::Internal("A proof ran outside the copies of the works.".into()));
        }
        copy::put_back(dir, &space.branch, &CancellationToken::new()).await.map_err(tool_error)
    }

    /// Refuse the commit `tip` while it adds or changes a file that running the system wrote, or a data file that holds accounts,
    /// and keep what was found for a person to read (ADR-0114).
    pub(crate) async fn data_gate(&self, work: &Work, tip: &str) -> Result<()> {
        let Some(space) = &work.workspace else { return Ok(()) };
        let dir = PathBuf::from(&space.copy);
        let cancel = CancellationToken::new();
        let written = ranzip_sandbox::trial::written(&self.exec, &dir)
            .map_err(|e| Error::Internal(format!("What the running system wrote could not be read: {e}")))?;
        let now = self.now();
        let mut found = Vec::new();
        for (path, object) in copy::added_or_changed(&dir, &space.base, tip, &cancel).await.map_err(tool_error)? {
            let why = if written.contains(&path) {
                Some(HeldWhy::Written)
            } else {
                holds_accounts(&path, &copy::content(&dir, &object, &cancel).await.map_err(tool_error)?)
            };
            if let Some(why) = why {
                found.push(HeldFile { path, why, object, accepted_by: None, accepted_at: None });
            }
        }
        if found.is_empty() && work.held_back.iter().all(|f| f.accepted_by.is_some()) {
            return Ok(());
        }
        let (_, open) = self.update(work.id, |w| Ok(w.hold_back(found.clone(), now))).await?;
        if open.is_empty() {
            return Ok(());
        }
        let listed: Vec<String> = open.iter().take(20).map(|f| format!("{} ({})", f.path, f.why.said())).collect();
        Err(Error::InvalidInput(format!(
            "These files look like test data, which is not handed over: {}. Take them out of the copy (name them in .gitignore, or have the system make them when it starts). A person may accept one by name if it is meant to be delivered.",
            listed.join("; ")
        )))
    }

    /// A person lets a file that was held back be handed over, by name.
    pub async fn accept_held_file(&self, id: WorkId, path: &str, by: &str) -> Result<()> {
        let now = self.now();
        self.update(id, |w| w.accept_file(path, by, now)).await?;
        self.note(id, WorkEventKind::Note, &format!("{by} accepted {path} to be handed over.")).await;
        Ok(())
    }

    /// The criteria and the screens a hand-over has to find proved: those of the approved requirements and screens, for a work that was
    /// approved with them. Empty for a work that was not. What is required comes from what the person approved (the hashes of the
    /// review), never from the copy alone: the team writes in the copy, so a requirement it deleted or a screen it rewrote must not
    /// shrink what is asked. A document that is no longer what was approved, or that cannot be read, is refused.
    pub(crate) fn proof_targets(&self, work: &Work) -> Result<(Vec<String>, Vec<String>)> {
        let Some(space) = &work.workspace else { return Ok((Vec::new(), Vec::new())) };
        let Some(review) = &work.review else { return Ok((Vec::new(), Vec::new())) };
        let docs = documents::read_documents(Path::new(&space.copy));
        if !docs.problems.is_empty() {
            return Err(Error::InvalidInput(format!(
                "The approved documents cannot be read from the copy, so nothing can be proved against them: {}",
                docs.problems.join(" ")
            )));
        }
        let approved = |path: &str| review.files.iter().find(|f| f.path == path).map(|f| f.sha256.as_str());
        let changed = |path: &str| {
            Error::InvalidInput(format!(
                "{path} is no longer what the person approved. The approved documents are not changed during the build: put the file back as it was reviewed."
            ))
        };
        let mut criteria = Vec::new();
        if let Some(want) = approved("docs/requirements.md") {
            let Some(text) = docs.requirements.as_deref() else { return Err(changed("docs/requirements.md")) };
            if documents::sha256(text.as_bytes()) != want {
                return Err(changed("docs/requirements.md"));
            }
            criteria = documents::criteria_ids(text);
        }
        let mut screens = Vec::new();
        for file in &review.files {
            let Some(name) =
                file.path.strip_prefix("docs/screens/").filter(|n| n.to_ascii_lowercase().ends_with(".html"))
            else {
                continue;
            };
            let holds = docs.screens.get(name).is_some_and(|bytes| documents::sha256(bytes) == file.sha256);
            if !holds {
                return Err(changed(&file.path));
            }
            screens.push(name.to_string());
        }
        // Where no browser can be run confined to the system, the screens cannot be looked for in it: the hand-over says so.
        if !ranzip_browser::available() {
            screens.clear();
        }
        Ok((criteria, screens))
    }

    /// Whether the approved screens were left out of the proof for want of a browser that can run confined to the system.
    pub(crate) fn screens_not_compared(&self, work: &Work) -> bool {
        !ranzip_browser::available()
            && work.review.as_ref().is_some_and(|r| r.files.iter().any(|f| f.path.starts_with("docs/screens/")))
    }

    async fn run_command(&self, dir: &Path, program: &str, args: &[String], cwd: Option<&str>) -> (bool, String) {
        // A proof runs a program of the work without anyone asking, so it only runs where the system confines it to the copy.
        if !ranzip_sandbox::confine::enforced().files {
            return (
                false,
                "Commands only run as proofs where the system can keep them to the copy of the work; this one cannot."
                    .into(),
            );
        }
        let tools = ranzip_sandbox::exec_tools(self.exec.clone());
        let Some(tool) = tools.iter().find(|t| t.spec().id == ranzip_core::EXEC_TOOL) else {
            return (false, "The tool that runs commands is not there.".into());
        };
        let mut call = json!({"program": program, "args": args, "timeout_seconds": 600});
        if let Some(cwd) = cwd {
            call["cwd"] = json!(cwd);
        }
        let ctx = ranzip_core::ToolContext {
            execution_id: ranzip_core::ExecutionId::new(),
            root: None,
            tenant: self.tenant.clone(),
            call_id: ranzip_core::ToolCallId("proof".into()),
            grants: ranzip_core::Grants::none(),
            cancel: CancellationToken::new(),
            workspace_root: Some(dir.to_path_buf()),
            conversation: None,
            agent: None,
            host: None,
        };
        match tool.call(&ctx, call).await {
            Ok(out) => {
                let exit = out.get("exit_code").and_then(Value::as_i64);
                let timed_out = out.get("timed_out").and_then(Value::as_bool).unwrap_or(false);
                let said = |key: &str| out.get(key).and_then(Value::as_str).unwrap_or_default().to_string();
                let output = format!("{}\n{}", said("stdout"), said("stderr"));
                let line = ranzip_core::redact_text(&tail(&output, 600));
                match (exit, timed_out) {
                    (Some(0), false) => (true, format!("exit 0: {line}")),
                    (_, true) => (false, format!("it did not end in time: {line}")),
                    (Some(code), _) => (false, format!("exit {code}: {line}")),
                    (None, _) => (false, format!("it did not end by itself: {line}")),
                }
            }
            Err(e) => (false, tool_text(e)),
        }
    }

    async fn run_kind(&self, work: &Work, dir: &Path, kind: &ProofKind) -> (bool, String, Vec<ImageRef>) {
        match kind {
            ProofKind::Command { program, args, cwd } => {
                let (passed, detail) = self.run_command(dir, program, args, cwd.as_deref()).await;
                (passed, detail, Vec::new())
            }
            ProofKind::Browser { app, path, viewport, steps, expect } => {
                match ranzip_browser::run_walk(&self.exec, dir, app, path, viewport.as_deref(), steps, expect).await {
                    Ok(out) => {
                        let image = self.keep_picture(work.id, out.picture, &format!("the page {path}"));
                        (out.passed, ranzip_core::redact_text(&out.detail), image.into_iter().collect())
                    }
                    Err(why) => (false, ranzip_core::redact_text(&why), Vec::new()),
                }
            }
        }
    }

    async fn run_screen_of(&self, work: &Work, dir: &Path, proof: &ScreenProof) -> (bool, String, Vec<ImageRef>) {
        let docs = documents::read_documents(dir);
        let Some(bytes) = docs.screens.get(&proof.screen) else {
            return (false, format!("The approved screen {} is not in docs/screens/.", proof.screen), Vec::new());
        };
        let html = String::from_utf8_lossy(bytes).into_owned();
        let outcome = ranzip_browser::run_screen(
            &self.exec,
            dir,
            &proof.app,
            &proof.path,
            proof.viewport.as_deref(),
            &proof.steps,
            &html,
        )
        .await;
        match outcome {
            Ok(out) => {
                let mut images = Vec::new();
                images.extend(self.keep_picture(work.id, out.built, &format!("{} as built", proof.screen)));
                images.extend(self.keep_picture(work.id, out.approved, &format!("{} as approved", proof.screen)));
                (out.passed, ranzip_core::redact_text(&out.detail), images)
            }
            Err(why) => (false, ranzip_core::redact_text(&why), Vec::new()),
        }
    }

    fn run_record(&self, passed: bool, tip: &str, detail: String, images: Vec<ImageRef>) -> ProofRun {
        ProofRun { passed, tree: tip.to_string(), at: self.now(), detail, images }
    }

    /// A proof runs a program of the work, and a browser walk starts its application: the person gave the work those rights in the
    /// envelope or they are not used for a proof either.
    fn may_prove_with(&self, work: &Work, kind: &ProofKind) -> Result<()> {
        let has = |access: &str| work.envelope.access.iter().any(|a| a == access);
        match kind {
            ProofKind::Command { .. } if !has("exec:workspace") => Err(Error::InvalidInput(
                "This work was not given the right to run commands (exec:workspace), so a command cannot be a proof."
                    .into(),
            )),
            ProofKind::Browser { .. } => self.may_prove_screens(work),
            _ => Ok(()),
        }
    }

    fn may_prove_screens(&self, work: &Work) -> Result<()> {
        if !work.envelope.access.iter().any(|a| a == ranzip_core::BROWSER_ACCESS) {
            return Err(Error::InvalidInput(
                "This work was not given the right to run its application and a browser (exec:browser), so a page cannot be a proof.".into(),
            ));
        }
        if !ranzip_browser::available() {
            return Err(Error::InvalidInput(
                "No browser can be run here confined to the system, so a page cannot be a proof.".into(),
            ));
        }
        Ok(())
    }

    /// The coordinator adds a proof of some criteria and Ranzip runs it now.
    pub async fn prove(&self, id: WorkId, criteria: Vec<String>, kind: ProofKind) -> Result<Value> {
        let (work, _) = self.running_round(id).await?;
        if work.stage.is_design() {
            return Err(Error::InvalidInput("Proofs are for the build: the documents are still being written.".into()));
        }
        // What a proof proves is in the approved requirements: a criterion that is not there is not worth a proof.
        let (known, _) = self.proof_targets(&work)?;
        if let Some(unknown) = criteria.iter().find(|c| !known.is_empty() && !known.contains(c)) {
            return Err(Error::InvalidInput(format!(
                "{unknown} is not a criterion of docs/requirements.md. The criteria are: {}.",
                known.join(", ")
            )));
        }
        self.may_prove_with(&work, &kind)?;
        let now = self.now();
        let (saved, index) = self.update(id, |w| w.put_proof(criteria.clone(), kind.clone(), now)).await?;
        // Committed first, so that what the proof writes can be told from what the team did, and thrown away.
        let (dir, tip) = self.tip_of(&saved, true).await?;
        let (passed, detail, images) = self.run_kind(&saved, &dir, &kind).await;
        self.after_a_proof(&saved, &dir).await?;
        let run = self.run_record(passed, &tip, detail.clone(), images);
        self.update(id, |w| w.record_run(index, run.clone(), now)).await?;
        Ok(json!({"proof": index + 1, "criteria": saved.proofs[index].criteria, "passed": passed, "detail": detail,
                  "next": if passed { "It held. Ranzip runs it again on the tree you hand over." } else { "It did not hold. Fix the system, not the proof, and prove it again." }}))
    }

    /// The coordinator adds the proof that a screen of the approved set is in the built system, and Ranzip runs it now.
    pub async fn prove_screen(
        &self,
        id: WorkId,
        screen: String,
        app: AppSpec,
        path: String,
        viewport: Option<String>,
        steps: Vec<ProofStep>,
    ) -> Result<Value> {
        let (work, _) = self.running_round(id).await?;
        if work.stage.is_design() {
            return Err(Error::InvalidInput("Proofs are for the build: the documents are still being written.".into()));
        }
        // A screen a person accepted asks for nothing more: said here, where a failing comparison would invite a change to the product.
        if let Some(accepted) = work.acceptances.iter().find(|a| a.criterion == screen) {
            return Ok(json!({"screen": screen, "accepted_by": accepted.by,
                  "next": "A person accepted this screen. Nothing more is asked of it: do not change the system to make it match."}));
        }
        self.may_prove_screens(&work)?;
        let (dir, _) = self.tip_of(&work, false).await?;
        if !self.proof_targets(&work)?.1.contains(&screen) {
            return Err(Error::InvalidInput(format!(
                "{screen} is not one of the approved screens (docs/screens/*.html)."
            )));
        }
        let now = self.now();
        let wanted = ScreenProof { screen: screen.clone(), app, path, viewport, steps, last: None };
        let (saved, index) = self.update(id, |w| w.put_screen_proof(wanted.clone(), now)).await?;
        let (_, tip) = self.tip_of(&saved, true).await?;
        let (passed, detail, images) = self.run_screen_of(&saved, &dir, &saved.screen_proofs[index]).await;
        self.after_a_proof(&saved, &dir).await?;
        let run = self.run_record(passed, &tip, detail.clone(), images);
        self.update(id, |w| w.record_screen_run(index, run.clone(), now)).await?;
        Ok(json!({"screen": screen, "passed": passed, "detail": detail,
                  "next": if passed { "The screen is in the built system." } else { "The built page is not that screen. Fix the system and prove it again." }}))
    }

    /// Run every proof again on `tip` and say which did not hold. Stops with what it has when the time is up.
    pub(crate) async fn run_all_proofs(&self, id: WorkId, dir: &Path, tip: &str) -> Result<Vec<String>> {
        let started = Instant::now();
        let mut failures: Vec<String> = Vec::new();
        let work = self.get(id).await?;
        for (index, proof) in work.proofs.clone().iter().enumerate() {
            if started.elapsed() > ALL_PROOFS_WITHIN {
                failures.push("the time for the proofs ran out before all had run".into());
                break;
            }
            let (passed, detail, images) = self.run_kind(&work, dir, &proof.kind).await;
            self.after_a_proof(&work, dir).await?;
            let run = self.run_record(passed, tip, detail.clone(), images);
            let now = self.now();
            self.update(id, |w| w.record_run(index, run.clone(), now)).await?;
            // A proof whose every criterion a person accepted no longer decides anything.
            let by_hand = proof.criteria.iter().all(|c| work.acceptances.iter().any(|a| &a.criterion == c));
            if !passed && !by_hand {
                failures.push(format!("{}: {detail}", proof.criteria.join(", ")));
            }
        }
        for (index, proof) in work.screen_proofs.clone().iter().enumerate() {
            if started.elapsed() > ALL_PROOFS_WITHIN {
                failures.push("the time for the proofs ran out before all had run".into());
                break;
            }
            let (passed, detail, images) = self.run_screen_of(&work, dir, proof).await;
            self.after_a_proof(&work, dir).await?;
            let run = self.run_record(passed, tip, detail.clone(), images);
            let now = self.now();
            self.update(id, |w| w.record_screen_run(index, run.clone(), now)).await?;
            // A person who accepted the screen accepted how it looks and what it holds, never a page that is broken.
            let by_hand = work.acceptances.iter().any(|a| a.criterion == proof.screen) && !breaks(&detail, &proof.path);
            if !passed && !by_hand {
                failures.push(format!("screen {}: {detail}", proof.screen));
            }
        }
        Ok(failures)
    }

    /// The gate of a hand-over: for a work approved with requirements and screens, commit the copy, run every proof again on that commit
    /// and refuse unless each criterion is proved (or accepted by a person) and each screen is found in the built system.
    pub(crate) async fn proof_gate(&self, id: WorkId) -> Result<()> {
        let work = self.get(id).await?;
        let (criteria, screens) = self.proof_targets(&work)?;
        if self.screens_not_compared(&work) {
            self.note(
                id,
                WorkEventKind::Problem,
                "The approved screens were not compared with the built system: no browser can be run here confined to it.",
            )
            .await;
        }
        if criteria.is_empty() && screens.is_empty() {
            return Ok(());
        }
        let (dir, tip) = self.tip_of(&work, true).await?;
        let failures = self.run_all_proofs(id, &dir, &tip).await?;
        let fresh = self.get(id).await?;
        let gaps = fresh.proof_gaps(&criteria, &screens, &tip);
        if failures.is_empty() && gaps.is_empty() {
            return Ok(());
        }
        let mut lines: Vec<String> = failures.iter().map(|f| format!("failed: {f}")).collect();
        // A proof that failed is said once, with what it found.
        lines.extend(
            gaps.iter()
                .filter(|g| !g.contains("does not hold") && !g.contains("was not found"))
                .map(|g| format!("missing: {g}")),
        );
        Err(Error::InvalidInput(format!(
            "The work cannot be handed over: its proofs do not hold on the tree being handed over.\n- {}\nFix the system (not the proofs), add the proofs that are missing with work.prove and work.prove_screen, and hand it over again.",
            lines.join("\n- ")
        )))
    }

    /// Before the branch goes into the person's repository: what was proved has to be what is delivered.
    pub(crate) async fn proofs_hold_on(&self, work: &Work, tip: &str) -> Result<()> {
        let (criteria, screens) = self.proof_targets(work)?;
        if criteria.is_empty() && screens.is_empty() {
            return Ok(());
        }
        let gaps = work.proof_gaps(&criteria, &screens, tip);
        if gaps.is_empty() {
            return Ok(());
        }
        Err(Error::InvalidInput(format!(
            "The commit to deliver was not proved: {}. Run the proofs again before delivering.",
            gaps.join("; ")
        )))
    }

    /// Run all the proofs of a work now, on the copy as it stands, and say what each found. Never hands anything over.
    pub async fn run_proofs(&self, id: WorkId) -> Result<ProofsView> {
        let work = self.get(id).await?;
        let (dir, tip) = self.tip_of(&work, true).await?;
        self.run_all_proofs(id, &dir, &tip).await?;
        self.proofs_view(id).await
    }

    /// A person accepts a criterion no machine can prove, by name.
    pub async fn accept_criterion(&self, id: WorkId, criterion: &str, by: &str) -> Result<()> {
        let by = by.trim();
        if by.is_empty() || by.chars().count() > 128 || ranzip_core::access_request::claims_to_be_an_agent(by) {
            return Err(Error::InvalidInput(
                "Only a person accepts a criterion: say who, in 1 to 128 characters.".into(),
            ));
        }
        let work = self.get(id).await?;
        let (criteria, screens) = self.proof_targets(&work)?;
        if !criteria.iter().chain(screens.iter()).any(|c| c == criterion) {
            return Err(Error::InvalidInput(format!(
                "{criterion} is not a criterion of the approved requirements, nor one of the approved screens."
            )));
        }
        let now = self.now();
        self.update(id, |w| w.accept(criterion, by, now)).await?;
        self.note(id, WorkEventKind::Delivered, &format!("{by} accepted {criterion} by name.")).await;
        Ok(())
    }

    /// Where the work stands on proof, for a screen and for the command line.
    pub async fn proofs_view(&self, id: WorkId) -> Result<ProofsView> {
        let work = self.get(id).await?;
        let (criteria, screens) = self.proof_targets(&work)?;
        let tip = match self.tip_of(&work, false).await {
            Ok((_, tip)) => Some(tip),
            Err(_) => None,
        };
        let status_of = |run: &Option<ProofRun>| match (run, &tip) {
            (None, _) => "unproved",
            (Some(r), Some(t)) if r.passed && &r.tree == t => "proved",
            (Some(r), _) if r.passed => "stale",
            (Some(_), _) => "failed",
        };
        let criteria_states = criteria
            .iter()
            .map(|criterion| {
                let accepted = work.acceptances.iter().find(|a| &a.criterion == criterion);
                let proofs: Vec<&CriterionProof> =
                    work.proofs.iter().filter(|p| p.criteria.contains(criterion)).collect();
                let best = proofs.iter().map(|p| (status_of(&p.last), p)).min_by_key(|(status, _)| {
                    ["proved", "stale", "failed", "unproved"].iter().position(|s| s == status)
                });
                let (status, detail, images) = match best {
                    Some((status, proof)) => (
                        status,
                        proof.last.as_ref().map(|r| r.detail.clone()),
                        proof.last.as_ref().map(|r| r.images.clone()).unwrap_or_default(),
                    ),
                    None => ("unproved", None, Vec::new()),
                };
                let status = if accepted.is_some() && status != "proved" { "accepted" } else { status };
                CriterionState {
                    criterion: criterion.clone(),
                    status,
                    detail,
                    accepted_by: accepted.map(|a| a.by.clone()),
                    images,
                }
            })
            .collect();
        let screen_states = screens
            .iter()
            .map(|screen| {
                let accepted = work.acceptances.iter().find(|a| &a.criterion == screen);
                let proof = work.screen_proofs.iter().find(|p| &p.screen == screen);
                let status = proof.map_or("unproved", |p| status_of(&p.last));
                ScreenState {
                    screen: screen.clone(),
                    status: if accepted.is_some() && status != "proved" { "accepted" } else { status },
                    detail: proof.and_then(|p| p.last.as_ref()).map(|r| r.detail.clone()),
                    accepted_by: accepted.map(|a| a.by.clone()),
                    images: proof.and_then(|p| p.last.as_ref()).map(|r| r.images.clone()).unwrap_or_default(),
                }
            })
            .collect();
        let required = !criteria.is_empty() || !screens.is_empty();
        Ok(ProofsView {
            required,
            browser: ranzip_browser::available(),
            tip,
            criteria: criteria_states,
            screens: screen_states,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    #[test]
    fn a_copy_reached_through_a_link_is_still_inside_the_copies() {
        let at = std::env::temp_dir().join(format!("ranzip-within-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&at);
        std::fs::create_dir_all(at.join("real/work/tree")).unwrap();
        std::fs::create_dir_all(at.join("elsewhere")).unwrap();
        std::os::unix::fs::symlink(at.join("real"), at.join("link")).unwrap();
        // The stored path of a copy is resolved; the data folder is as the person named it.
        assert!(is_within(&at.join("real/work/tree"), &at.join("link/work")));
        assert!(!is_within(&at.join("elsewhere"), &at.join("link/work")));
        assert!(!is_within(&at.join("real/work/gone"), &at.join("link/work")), "what is not there is not inside");
        std::fs::remove_dir_all(&at).unwrap();
    }

    #[test]
    fn everything_holds_when_each_criterion_and_screen_is_proved_or_accepted() {
        let criterion = |status| CriterionState {
            criterion: "R1.1".into(),
            status,
            detail: None,
            accepted_by: None,
            images: Vec::new(),
        };
        let screen = |status| ScreenState {
            screen: "a.html".into(),
            status,
            detail: None,
            accepted_by: None,
            images: Vec::new(),
        };
        let view = |criteria, screens| ProofsView { required: true, browser: true, tip: None, criteria, screens };
        assert!(
            view(vec![criterion("proved"), criterion("accepted")], vec![screen("proved"), screen("accepted")])
                .all_hold()
        );
        for wrong in ["failed", "stale", "unproved"] {
            assert!(!view(vec![criterion(wrong)], vec![]).all_hold(), "{wrong}");
            assert!(!view(vec![], vec![screen(wrong)]).all_hold(), "{wrong}");
        }
    }

    #[test]
    fn a_page_that_is_not_there_is_not_a_broken_interface() {
        // A proof left pointing at a page the person asked to remove: the screen they then accept has nothing broken in it.
        assert!(!breaks("headings missing: X; BROKEN: /list.html returned 404", "/list.html"));
        assert!(!breaks("headings missing: X", "/list.html"));
        assert!(breaks("x; BROKEN: /list.html returned 500", "/list.html"));
        assert!(breaks("x; BROKEN: /list.html returned 404 | Uncaught exception: boom", "/list.html"));
        assert!(breaks("x; BROKEN: /style.css returned 404", "/list.html"));
        assert!(breaks("x; BROKEN: console.error: boom", "/"));
    }
}
