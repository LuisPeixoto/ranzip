//! Changing the plan after Start (ADR-0112): a person asks, the architects plan it without running anything, only the tasks it
//! touches wait, and the person approves exactly what they were shown.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use ranzip_core::{Error, Result, Spent, TaskPlan, Work, WorkEventKind, WorkId, WorkStage, WorkStatus};

use super::WorkService;
use crate::architecture::{API, DATA_MODEL, DECISIONS, TASKS};
use crate::design::{self as documents, Documents};

/// The states from which a person's request or approval starts a round. A paused work stays paused.
const TAKES_UP: [WorkStatus; 4] = [WorkStatus::Planned, WorkStatus::WaitingYou, WorkStatus::Stopped, WorkStatus::Done];
/// Dropping a change resumes only a work that waited: one a person stopped or paused stays so.
const AFTER_DROP: [WorkStatus; 1] = [WorkStatus::WaitingYou];

/// Write the files of the architecture back: only these four, and nothing when any folder or file on the way is a link.
fn put_back(root: &Path, before: &BTreeMap<String, String>) -> Result<()> {
    let kept: Vec<(&str, &String)> =
        [DECISIONS, API, DATA_MODEL, TASKS].into_iter().filter_map(|p| Some((p, before.get(p)?))).collect();
    // All of them are looked at before any is written, so a refusal leaves the copy as it was.
    for (path, _) in &kept {
        let mut at = root.to_path_buf();
        for part in Path::new(path).components() {
            at.push(part);
            if std::fs::symlink_metadata(&at).is_ok_and(|m| m.file_type().is_symlink()) {
                return Err(Error::Storage(format!("{path} goes through a link in the copy: nothing was put back.")));
            }
        }
    }
    for (path, content) in kept {
        std::fs::write(root.join(path), content)
            .map_err(|e| Error::Storage(format!("{path} could not be put back: {e}")))?;
    }
    Ok(())
}

/// A change nobody could plan or build is refused, with what would make room for it.
fn room_for_a_change(work: &Work) -> Result<()> {
    if work.status == WorkStatus::Failed {
        return Err(Error::InvalidInput("This piece of work failed: start a new one for the change.".into()));
    }
    let Some(spent) = work.exhausted().filter(|_| work.running_round().is_none() && work.status != WorkStatus::Running)
    else {
        return Ok(());
    };
    // Each whole, so each can be translated.
    Err(Error::InvalidInput(
        match spent {
            Spent::Cost => "The work has no more money: widen it first, with `work extend`.",
            Spent::Time => "The work has no more time: widen it first, with `work extend`.",
            Spent::Rounds => "The work has no more rounds: widen it first, with `work extend`.",
        }
        .into(),
    ))
}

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
    fn before_dir(&self, id: WorkId) -> PathBuf {
        self.copies_dir().join(id.to_string()).join("plan-before")
    }

    /// Keep the files of the architecture as they are, beside the copy of the work, and give the hash of each. The record keeps only
    /// the hashes: the files are prose, and a sentence about a password would read as a secret written there.
    pub(super) fn keep_files(&self, id: WorkId, files: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>> {
        let dir = self.before_dir(id);
        let failed = |e: std::io::Error| Error::Storage(format!("The files of the plan could not be kept: {e}"));
        std::fs::create_dir_all(&dir).map_err(failed)?;
        let mut kept = BTreeMap::new();
        for (path, content) in files {
            let hash = documents::sha256(content.as_bytes());
            std::fs::write(dir.join(&hash), content).map_err(failed)?;
            kept.insert(path.clone(), hash);
        }
        Ok(kept)
    }

    /// What [`Self::keep_files`] kept, each checked against its hash.
    pub(super) fn kept_files(&self, id: WorkId, kept: &BTreeMap<String, String>) -> Result<BTreeMap<String, String>> {
        let dir = self.before_dir(id);
        kept.iter()
            .map(|(path, hash)| {
                let content = Some(hash)
                    .filter(|h| h.len() == 64 && h.bytes().all(|b| b.is_ascii_hexdigit()))
                    .and_then(|h| std::fs::read_to_string(dir.join(h)).ok())
                    .filter(|c| &documents::sha256(c.as_bytes()) == hash)
                    .ok_or_else(|| {
                        Error::Storage(format!("What {path} held when the change was asked for is no longer kept."))
                    })?;
                Ok((path.clone(), content))
            })
            .collect()
    }

    /// A person asks for a change to what is being built. The next round is the architects'.
    pub async fn replan(&self, id: WorkId, request: &str, by: &str, automatic: bool) -> Result<Work> {
        let work = self.get(id).await?;
        room_for_a_change(&work)?;
        let before = self.keep_files(id, &architecture_files(&self.documents(&work).await?))?;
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
        self.go_on(work, &TAKES_UP).await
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
        // A split goes in force by itself only with the decisions and contracts exactly as they were.
        let files = architecture_files(&docs);
        let prose_unchanged = work.replan.as_ref().is_some_and(|r| {
            [DECISIONS, API, DATA_MODEL].iter().all(|path| {
                r.before.get(*path) == files.get(*path).map(|text| documents::sha256(text.as_bytes())).as_ref()
            })
        });
        let (work, (diff, in_force)) =
            self.update(work.id, |w| w.propose_replan(plan.clone(), &hash, prose_unchanged, now)).await?;
        let touched = diff.affected.join(", ");
        let said = if in_force {
            self.keep_review(&work, &docs).await;
            self.keep_before(work.id).await;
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
            self.renew_change(&work).await?;
            return Err(Error::InvalidInput(
                "What the copy holds is not the change you read: look at it again.".into(),
            ));
        }
        let now = self.now();
        let (work, diff) = self.update(id, |w| w.approve_replan(hash, by, automatic, now)).await?;
        self.keep_review(&work, &docs).await;
        let said = format!("{by} approved the change to the plan ({}).", diff.affected.join(", "));
        self.note(id, WorkEventKind::Stage, &said).await;
        self.keep_before(id).await;
        self.sync_board(id).await;
        let work = self.get(id).await?;
        self.go_on(work, &TAKES_UP).await
    }

    /// What the copy holds moved on since the change was planned: it is checked and proposed again, so that what a person is shown
    /// is what they can approve.
    pub(super) async fn renew_change(&self, work: &Work) -> Result<()> {
        let Some(shown) = work.replan.as_ref().and_then(|r| r.proposed.as_ref().and(r.hash.clone())) else {
            return Ok(());
        };
        let docs = self.documents(work).await?;
        // A file that no longer holds is said when the person approves.
        let Ok((plan, _)) = self.checked_plan(work, &docs).await? else { return Ok(()) };
        let hash = change_hash(&docs, &plan);
        if hash == shown {
            return Ok(());
        }
        let now = self.now();
        self.update(work.id, |w| w.propose_replan(plan.clone(), &hash, false, now)).await?;
        let said = "The files of the architecture changed after the change was planned: look at it again.";
        self.note(work.id, WorkEventKind::Stage, said).await;
        Ok(())
    }

    /// The person drops a change they asked for: the plan stays, and the files of the architecture go back to what they were.
    pub async fn drop_replan(&self, id: WorkId, by: &str, automatic: bool) -> Result<Work> {
        let work = self.get(id).await?;
        if work.architects_are_planning() {
            return Err(Error::InvalidInput(
                "The architects are planning it now: wait for their round to end, or stop the work.".into(),
            ));
        }
        let root = self.workspace_dir(&work);
        let now = self.now();
        // The files are put back before the record lets go of them: when they cannot be, the change still waits.
        let (work, ()) = self
            .update(id, |w| {
                let before = w.replan.as_ref().map(|r| r.before.clone()).unwrap_or_default();
                w.drop_replan(by, automatic, now)?;
                put_back(&root, &self.kept_files(id, &before)?)
            })
            .await?;
        self.note(id, WorkEventKind::Revision, &format!("{by} dropped the change to the plan.")).await;
        self.keep_before(id).await;
        self.go_on(work, &AFTER_DROP).await
    }

    /// A split Ranzip asks for keeps the files as they are now, to put back if the person drops it.
    pub(super) async fn keep_before(&self, id: WorkId) {
        let kept = async {
            let work = self.get(id).await?;
            let due = |r: &ranzip_core::PlanChange| r.split_of.is_some() && r.before.is_empty() && r.proposed.is_none();
            if !work.replan.as_ref().is_some_and(due) {
                return Ok(());
            }
            let before = self.keep_files(id, &architecture_files(&self.documents(&work).await?))?;
            self.update(id, |w| {
                if let Some(change) = w.replan.as_mut().filter(|r| due(r)) {
                    change.before.clone_from(&before);
                }
                Ok(())
            })
            .await
            .map(|_| ())
        }
        .await;
        if let Err(e) = kept {
            let e: Error = e;
            let said =
                format!("The files of the plan could not be kept, so dropping the split would not restore them: {e}");
            self.note(id, WorkEventKind::Failed, &said).await;
        }
    }

    /// After a change is in force, the record names the files as they are, the ones the build now follows. The change is in force
    /// either way, so a failure is said and not returned.
    async fn keep_review(&self, work: &Work, docs: &Documents) {
        let kept = match self.review_now(work, docs) {
            Ok(review) => self
                .update(work.id, |w| {
                    w.review = Some(review.clone());
                    Ok(())
                })
                .await
                .map(|_| ()),
            Err(e) => Err(e),
        };
        if let Err(e) = kept {
            let said = format!("The change is in force, but the record of its files could not be written: {e}");
            self.note(work.id, WorkEventKind::Failed, &said).await;
        }
    }

    /// Start a round when the work is in one of `from` and nothing holds it back; otherwise the round that is going, or the person,
    /// brings it on, and what holds it is said.
    async fn go_on(&self, work: Work, from: &[WorkStatus]) -> Result<Work> {
        if work.running_round().is_some() || work.status == WorkStatus::Running {
            return Ok(work);
        }
        let holds = if work.status == WorkStatus::Paused {
            Some("The work is paused: continue it for the change to be taken up.")
        } else if !from.contains(&work.status) {
            None
        } else if !work.open_decisions().is_empty() {
            Some("Answer the question that waits for the change to be taken up.")
        } else if work.exhausted().is_some() {
            Some("The envelope is spent: widen it for the work to go on.")
        } else {
            return self.begin(work.id, from).await;
        };
        if let Some(holds) = holds {
            self.note(work.id, WorkEventKind::Note, holds).await;
        }
        Ok(work)
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    #[test]
    fn nothing_is_put_back_through_a_link_on_the_way() {
        let copy = tempfile::tempdir().unwrap();
        let outside = tempfile::tempdir().unwrap();
        std::fs::create_dir_all(outside.path().join("architecture")).unwrap();
        std::fs::write(outside.path().join("architecture/api.md"), "theirs").unwrap();
        std::os::unix::fs::symlink(outside.path(), copy.path().join("docs")).unwrap();
        let before: BTreeMap<String, String> = [(API.to_string(), "ours".to_string())].into();
        let refused = put_back(copy.path(), &before).unwrap_err();
        assert!(refused.to_string().contains("link"), "{refused}");
        assert_eq!(std::fs::read_to_string(outside.path().join("architecture/api.md")).unwrap(), "theirs");
    }
}
