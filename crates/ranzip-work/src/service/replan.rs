//! Changing the plan after Start (ADR-0112): a person asks, the architects plan it without running anything, only the tasks it
//! touches wait, and the person approves exactly what they were shown.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ranzip_core::{Error, Result, TaskPlan, Work, WorkEventKind, WorkId, WorkStage, WorkStatus};

use super::WorkService;
use crate::architecture::{API, DATA_MODEL, DECISIONS, TASKS};
use crate::design::{self as documents, Documents};

/// The states a work may be in for a new round to start after a decision about its plan.
const RESUMES: [WorkStatus; 5] =
    [WorkStatus::Planned, WorkStatus::WaitingYou, WorkStatus::Paused, WorkStatus::Stopped, WorkStatus::Done];

/// The files of the architecture that the copy holds.
fn architecture_files(docs: &Documents) -> BTreeMap<String, String> {
    let files = &docs.architecture;
    [(DECISIONS, &files.decisions), (API, &files.api), (DATA_MODEL, &files.data_model), (TASKS, &files.tasks)]
        .into_iter()
        .filter_map(|(path, text)| Some((path.to_string(), text.clone()?)))
        .collect()
}

/// What an approval of a change names: the plan and the files it was read from.
fn change_hash(docs: &Documents, plan: &TaskPlan) -> String {
    let mut text = plan.hash();
    for (path, content) in architecture_files(docs) {
        text.push_str(&format!("\n{path} {}", documents::sha256(content.as_bytes())));
    }
    documents::sha256(text.as_bytes())
}

impl WorkService {
    /// A person asks for a change to what is being built. The next round is the architects'.
    pub async fn replan(&self, id: WorkId, request: &str, by: &str, automatic: bool) -> Result<Work> {
        let work = self.get(id).await?;
        let before = architecture_files(&self.documents(&work).await?);
        let now = self.now();
        let (work, ()) = self
            .update(id, |w| {
                w.request_replan(request, by, automatic, now)?;
                if let Some(change) = &mut w.replan {
                    change.before.clone_from(&before);
                }
                Ok(())
            })
            .await?;
        self.note(id, WorkEventKind::Revision, &format!("{by} asked for a change to the plan.")).await;
        self.go_on(work).await
    }

    /// The architects ended their round: what they wrote is checked, and only then kept as the change to approve.
    pub(super) async fn replan_done(&self, work: Work) -> Result<WorkStage> {
        let docs = self.documents(&work).await?;
        let interface = work.brief.as_ref().is_some_and(|b| b.interface);
        let mut problems = documents::check_documents(&docs, true, interface);
        let mut plan = None;
        if problems.is_empty() {
            match self.checked_plan(&work, &docs).await? {
                Ok((found, _)) => plan = Some(found),
                Err(found) => problems = found,
            }
        }
        let Some(plan) = plan else {
            return Err(Error::InvalidInput(format!(
                "The change cannot be kept yet. Fix these, then call work.stage_done again: {}",
                problems.iter().take(40).cloned().collect::<Vec<_>>().join(" ")
            )));
        };
        let hash = change_hash(&docs, &plan);
        let now = self.now();
        let (work, (diff, in_force)) = self.update(work.id, |w| w.propose_replan(plan.clone(), &hash, now)).await?;
        let touched = diff.affected.join(", ");
        let said = if in_force {
            self.keep_review(&work, &docs).await?;
            format!("A task was split in {touched}: the same work, so it is in force.")
        } else {
            format!("The change to the plan touches {touched} and waits for the person.")
        };
        self.note(work.id, WorkEventKind::Stage, &said).await;
        Ok(WorkStage::Building)
    }

    /// The person approves the change they were shown, under its hash.
    pub async fn approve_replan(&self, id: WorkId, hash: &str, by: &str, automatic: bool) -> Result<Work> {
        let work = self.get(id).await?;
        let docs = self.documents(&work).await?;
        // The files are read again: what is approved is what the copy holds now.
        let shown = match self.checked_plan(&work, &docs).await? {
            Ok((plan, _)) => change_hash(&docs, &plan),
            Err(problems) => {
                return Err(Error::InvalidInput(format!(
                    "The change no longer holds: {}",
                    problems.iter().take(10).cloned().collect::<Vec<_>>().join(" ")
                )));
            }
        };
        if shown != hash {
            return Err(Error::InvalidInput(
                "What the copy holds is not the change you read: look at it again.".into(),
            ));
        }
        let now = self.now();
        let (work, diff) = self.update(id, |w| w.approve_replan(hash, by, automatic, now)).await?;
        self.keep_review(&work, &docs).await?;
        let said = format!("{by} approved the change to the plan ({}).", diff.affected.join(", "));
        self.note(id, WorkEventKind::Stage, &said).await;
        self.sync_board(id).await;
        let work = self.get(id).await?;
        self.go_on(work).await
    }

    /// The person drops a change they asked for: the plan stays, and the files of the architecture go back to what they were.
    pub async fn drop_replan(&self, id: WorkId, by: &str, automatic: bool) -> Result<Work> {
        let work = self.get(id).await?;
        if work.is_replanning() && work.running_round().is_some() {
            return Err(Error::InvalidInput(
                "The architects are planning it now: wait for their round to end, or stop the work.".into(),
            ));
        }
        let before = work.replan.as_ref().map(|r| r.before.clone()).unwrap_or_default();
        let now = self.now();
        let (work, ()) = self.update(id, |w| w.drop_replan(by, automatic, now)).await?;
        self.put_back(&work, &before)?;
        self.note(id, WorkEventKind::Revision, &format!("{by} dropped the change to the plan.")).await;
        self.go_on(work).await
    }

    /// Write the files of the architecture back, only these four and never through a link.
    fn put_back(&self, work: &Work, before: &BTreeMap<String, String>) -> Result<()> {
        let root: PathBuf = self.workspace_dir(work);
        for path in [DECISIONS, API, DATA_MODEL, TASKS] {
            let Some(content) = before.get(path) else { continue };
            let file = root.join(path);
            let linked = |p: &std::path::Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink());
            if linked(&file) || file.parent().is_some_and(linked) {
                return Err(Error::Storage(format!("{path} is a link in the copy: it was not written.")));
            }
            std::fs::write(&file, content).map_err(|e| Error::Storage(format!("{path} could not be put back: {e}")))?;
        }
        Ok(())
    }

    /// After a change is in force, the record names the files as they are, the ones the build now follows.
    async fn keep_review(&self, work: &Work, docs: &Documents) -> Result<()> {
        let review = self.review_now(work, docs)?;
        self.update(work.id, |w| {
            w.review = Some(review.clone());
            Ok(())
        })
        .await?;
        Ok(())
    }

    /// Start a round when nothing holds the work back; otherwise the round that is going, or the person, brings it on.
    async fn go_on(&self, work: Work) -> Result<Work> {
        if work.running_round().is_none()
            && work.status != WorkStatus::Running
            && work.open_decisions().is_empty()
            && work.exhausted().is_none()
        {
            return self.begin(work.id, &RESUMES).await;
        }
        Ok(work)
    }
}
