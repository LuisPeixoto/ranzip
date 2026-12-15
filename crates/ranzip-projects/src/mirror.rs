//! The plan of a piece of work on a project's board (ADR-0112): one task for each task of the plan, in the same order and with the
//! same owner, following the work while it goes on. It only writes tasks; it never runs one.

use std::collections::BTreeMap;
use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::architecture::in_order;
use ranzip_core::{
    ActivityStatus, AgentSlug, Error, MAX_DEPENDENCIES, PlanTask, Project, ProjectEventKind, ProjectKey, Result, Task,
    TaskKey, TaskState, Who, Work, WorkBoard, WorkStatus, WorkTaskLink,
};

use crate::service::{NewProject, NewTask, ProjectService};

/// The most characters of the title of a task.
const TITLE: usize = 200;

/// The projects as the board of the work.
pub struct PlanBoard(pub Arc<ProjectService>);

#[async_trait]
impl WorkBoard for PlanBoard {
    async fn mirror(&self, work: &Work) -> Result<(ProjectKey, BTreeMap<String, String>)> {
        self.0.mirror_plan(work).await
    }
}

/// The text of a task of the board: what the plan says about it.
fn describe(task: &PlanTask) -> String {
    let mut out = String::from("Done when:\n");
    for criterion in &task.acceptance {
        out.push_str(&format!("- {criterion}\n"));
    }
    for (name, list) in [
        ("Requirements", &task.requirements),
        ("Provides", &task.provides),
        ("Uses", &task.uses),
        ("Files", &task.files),
    ] {
        if !list.is_empty() {
            out.push_str(&format!("\n{name}: {}\n", list.join(", ")));
        }
    }
    out
}

/// Where a task of the board stands for where its task of the plan does: what failed waits for someone to look at it.
fn lane(status: ActivityStatus) -> (TaskState, u8) {
    match status {
        ActivityStatus::Todo => (TaskState::Backlog, 0),
        ActivityStatus::Doing | ActivityStatus::Blocked => (TaskState::InProgress, 50),
        ActivityStatus::Failed => (TaskState::Review, 50),
        ActivityStatus::Done => (TaskState::Done, 100),
    }
}

/// Whether a work goes on: once it ends, its tasks are ordinary tasks again.
fn goes_on(work: &Work) -> bool {
    !matches!(work.status, WorkStatus::Done | WorkStatus::Failed | WorkStatus::Stopped)
}

/// A key made from the title: its initials, then numbered when taken.
fn keys_for(title: &str) -> impl Iterator<Item = String> {
    let words: Vec<String> = title
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|w| !w.is_empty())
        .map(str::to_ascii_uppercase)
        .collect();
    let mut base: String = words.iter().filter_map(|w| w.chars().next()).take(4).collect();
    if base.len() < 2 {
        base = words.concat().chars().take(3).collect();
    }
    if base.len() < 2 || !base.starts_with(|c: char| c.is_ascii_uppercase()) {
        base = "WK".into();
    }
    let numbered = base.clone();
    std::iter::once(base).chain((2..100).map(move |n| {
        let n = n.to_string();
        let kept: String = numbered.chars().take(5 - n.len()).collect();
        format!("{kept}{n}")
    }))
}

/// The tasks of the board a task of the plan waits for, as far as a task holds them.
fn waits_for(task: &PlanTask, board: &BTreeMap<String, String>) -> Vec<TaskKey> {
    task.depends_on.iter().filter_map(|d| board.get(d)?.parse().ok()).take(MAX_DEPENDENCIES).collect()
}

impl ProjectService {
    /// Bring the board in step with the plan of `work`.
    pub async fn mirror_plan(&self, work: &Work) -> Result<(ProjectKey, BTreeMap<String, String>)> {
        let Some(plan) = &work.task_plan else {
            return Err(Error::InvalidInput("This work has no plan to put on a board.".into()));
        };
        let project = match &work.project {
            Some(key) => self.project(key).await?,
            None => self.project_for(work).await?,
        };
        let existing = self.store.tasks(self.tenant(), project.id).await?;
        let mine: Vec<&Task> = existing.iter().filter(|t| t.work.as_ref().is_some_and(|l| l.work == work.id)).collect();
        let mut board: BTreeMap<String, String> = plan
            .board
            .iter()
            .filter(|(_, key)| mine.iter().any(|t| &t.key.to_string() == *key))
            .map(|(task, key)| (task.clone(), key.clone()))
            .collect();
        // What was made and not yet written down on the work is found again, not made twice.
        for task in &mine {
            if let Some(link) = &task.work
                && plan.task(&link.task).is_some()
            {
                board.entry(link.task.clone()).or_insert_with(|| task.key.to_string());
            }
        }
        let ordered = in_order(&plan.tasks)
            .ok_or_else(|| Error::InvalidInput("The tasks of the plan wait for each other in a circle.".into()))?;
        for planned in ordered {
            // A work that ended makes no new tasks: what a person removed stays removed.
            if board.contains_key(&planned.id) || !goes_on(work) {
                continue;
            }
            let new = NewTask {
                title: planned.title.chars().take(TITLE).collect(),
                description: describe(planned),
                assignee: AgentSlug::new(&planned.owner).ok().map(|slug| Who::Agent { slug }),
                depends_on: waits_for(planned, &board),
                ..NewTask::default()
            };
            let link = WorkTaskLink { work: work.id, task: planned.id.clone(), live: goes_on(work) };
            let made = self.add_linked_task(&project.key, new, link).await?;
            board.insert(planned.id.clone(), made.key.to_string());
        }
        for planned in &plan.tasks {
            let Some(key) = board.get(&planned.id).and_then(|k| k.parse::<TaskKey>().ok()) else { continue };
            self.follow(&key, work, planned, &board).await?;
        }
        // A task the plan no longer has, or a second one for the same task, stays on the board as an ordinary task, and says why.
        let gone =
            |t: &&&Task| t.work.as_ref().is_some_and(|l| l.live && board.get(&l.task) != Some(&t.key.to_string()));
        for task in mine.iter().filter(gone) {
            self.update(&task.key, |task, _, _, _| {
                if let Some(link) = &mut task.work {
                    link.live = false;
                }
                Ok(Some(Vec::new()))
            })
            .await?;
            self.comment(&task.key, "The plan of the work no longer has this task.", None).await?;
        }
        Ok((project.key, board))
    }

    /// Set a task of the board to what the plan and the work say about it, writing only when something differs.
    async fn follow(
        &self,
        key: &TaskKey,
        work: &Work,
        planned: &PlanTask,
        board: &BTreeMap<String, String>,
    ) -> Result<()> {
        let status =
            work.activities.iter().find(|a| Some(a.id) == planned.number()).map_or(ActivityStatus::Todo, |a| a.status);
        let (state, progress) = lane(status);
        let title: String = planned.title.chars().take(TITLE).collect();
        let description = describe(planned);
        let assignee = AgentSlug::new(&planned.owner).ok().map(|slug| Who::Agent { slug });
        let depends_on = waits_for(planned, board);
        let live = goes_on(work);
        self.update(key, |task, project, _, now| {
            // Once the work ended and let go of a task, it is the person's: nothing is written over what they did with it.
            if !live && task.work.as_ref().is_some_and(|l| !l.live) {
                return Ok(None);
            }
            // A run a person started while the work was stopped is left to end where it is.
            let running = task.current_run().is_some();
            let (state, progress) = if running { (task.state, task.progress) } else { (state, progress) };
            let assignee = if running { task.assignee.clone() } else { assignee.clone() };
            let same = task.state == state
                && task.title == title
                && task.description == description
                && task.assignee == assignee
                && task.depends_on == depends_on
                && task.work.as_ref().is_some_and(|l| l.live) == live;
            if same {
                return Ok(None);
            }
            let mut events = Vec::new();
            if task.title != title || task.description != description || task.depends_on != depends_on {
                events.push(self.draft(Some(key), &None, ProjectEventKind::TaskEdited));
            }
            if task.state != state {
                let from = task.state;
                task.lane = (!project.lanes.is_empty())
                    .then(|| project.lane_of(&Task { state, lane: None, ..task.clone() }).id);
                task.state = state;
                task.progress = progress;
                task.done_at = (state == TaskState::Done).then_some(now);
                let moved = ProjectEventKind::Moved { from, to: state, approved_by: None, note: None };
                events.push(self.draft(Some(key), &None, moved));
            }
            task.title.clone_from(&title);
            task.description.clone_from(&description);
            task.assignee.clone_from(&assignee);
            task.depends_on.clone_from(&depends_on);
            task.run_requested = None;
            if let Some(link) = &mut task.work {
                link.live = live;
            }
            Ok(Some(events))
        })
        .await?;
        Ok(())
    }

    /// The project a work with no project named gets: one of its own, named after it.
    async fn project_for(&self, work: &Work) -> Result<Project> {
        // A board made before the work could write its key down is used again.
        let description = format!("The plan of work {}.", work.id);
        if let Some(made) = self.store.projects(self.tenant()).await?.into_iter().find(|p| p.description == description)
        {
            return Ok(made);
        }
        for candidate in keys_for(&work.title) {
            let Ok(key) = ProjectKey::new(candidate) else { continue };
            if self.store.project_by_key(self.tenant(), &key).await?.is_some() {
                continue;
            }
            let new = NewProject {
                key,
                name: work.title.chars().take(TITLE).collect(),
                description,
                manager: None,
                start: None,
                due: None,
                cost_limit_micros: None,
            };
            return self.create_project(new, None).await;
        }
        Err(Error::InvalidInput("No free project key could be made for the work: name a project.".into()))
    }
}
