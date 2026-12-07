//! The checks of the steps about projects and tasks.

use std::collections::BTreeSet;

use ranzip_core::plan::{Known, Operation, TaskRef};
use ranzip_core::{ProjectKey, TaskState, Who};

use super::sim::{Sim, SimProject, SimTask, close_to, close_warning, step_id};
use super::{Checked, broke, no};
use crate::tools::Platform;

impl Sim {
    /// Start, in the simulation, the tasks that waited and wait no more.
    fn release(&mut self) {
        let ready: Vec<String> = self
            .tasks
            .iter()
            .filter(|(_, task)| task.waiting && !self.blocked(&task.depends_on))
            .map(|(id, _)| id.clone())
            .collect();
        for id in ready {
            if let Some(task) = self.tasks.get_mut(&id) {
                task.waiting = false;
                task.going = true;
            }
        }
    }

    pub(super) fn project(&self, key: &ProjectKey) -> Checked<&SimProject> {
        match self.projects.get(key.as_str()) {
            Some(project) if !project.archived => Ok(project),
            Some(_) => Err(no(format!("the project {key} is archived."))),
            None => Err(no(format!("there is no project {key}. Create it in an earlier step."))),
        }
    }

    /// Read the tasks of a project, once.
    pub(super) async fn read_tasks(&mut self, platform: &Platform, key: &ProjectKey) -> Checked<()> {
        if self.projects.get(key.as_str()).is_none_or(|p| p.read) {
            return Ok(());
        }
        let (_, tasks) = platform.projects.stored_tasks(key).await.map_err(broke)?;
        for task in tasks {
            let sim = SimTask {
                project: key.clone(),
                state: task.state,
                assignee: task.assignee.clone(),
                start: task.start.clone(),
                waiting: task.state == TaskState::InProgress
                    && task.run_requested.is_some()
                    && task.current_run().is_none(),
                going: task.current_run().is_some(),
                depends_on: task.depends_on.iter().map(ToString::to_string).collect(),
            };
            self.tasks.insert(task.key.to_string(), sim);
        }
        if let Some(project) = self.projects.get_mut(key.as_str()) {
            project.read = true;
        }
        Ok(())
    }

    /// The id and state of the task a step points at.
    pub(super) async fn task(&mut self, platform: &Platform, reference: &TaskRef) -> Checked<(String, SimTask)> {
        let id = match reference {
            TaskRef::Step { step } => step_id(*step),
            TaskRef::Key(key) => {
                self.project(&key.project)?;
                self.read_tasks(platform, &key.project).await?;
                key.to_string()
            }
        };
        let task = self.tasks.get(&id).cloned().ok_or_else(|| no(format!("there is no task {id}.")))?;
        self.project(&task.project)?;
        Ok((id, task))
    }

    pub(super) fn check_assignee(&self, who: Option<&Who>) -> Checked<()> {
        match who {
            Some(Who::Agent { slug }) => self.live_agent(slug.as_str()),
            Some(Who::Team { slug }) => self.team(slug.as_str()).map(|_| ()),
            _ => Ok(()),
        }
    }

    /// The tasks `task` would wait for: of its own project, and none waiting for it.
    pub(super) async fn dependencies(
        &mut self,
        platform: &Platform,
        project: &ProjectKey,
        task: Option<&str>,
        references: &[TaskRef],
    ) -> Checked<Vec<String>> {
        let mut found = Vec::new();
        for reference in references {
            let (id, dependency) = self.task(platform, reference).await?;
            if dependency.project != *project {
                return Err(no(format!("{id} is of another project; a task waits only for tasks of its own.")));
            }
            found.push(id);
        }
        if let Some(own) = task {
            let mut stack = found.clone();
            let mut seen = BTreeSet::new();
            while let Some(next) = stack.pop() {
                if next == own {
                    return Err(no(format!("that would make {own} wait for itself.")));
                }
                if seen.insert(next.clone())
                    && let Some(dependency) = self.tasks.get(&next)
                {
                    stack.extend(dependency.depends_on.iter().cloned());
                }
            }
        }
        Ok(found)
    }

    /// Whether a run waits on this task: its own, or that of a task it holds back.
    pub(super) fn releases_run(&self, id: &str, task: &SimTask) -> bool {
        task.waiting || self.tasks.values().any(|other| other.waiting && other.depends_on.iter().any(|d| d == id))
    }

    pub(super) fn blocked(&self, depends_on: &[String]) -> bool {
        depends_on.iter().any(|d| self.tasks.get(d).is_none_or(|t| t.state != TaskState::Done))
    }

    pub(super) fn project_step(&mut self, index: usize, operation: &Operation) -> Checked<Known> {
        let mut known = Known::default();
        match operation {
            Operation::CreateProject { key, name, manager, .. } => {
                if let Some(project) = self.projects.get(key.as_str()) {
                    let archived = if project.archived { " (archived)" } else { "" };
                    return Err(no(format!(
                        "there is already a project {key}{archived}. Change it with update_project, or list it as reused."
                    )));
                }
                if let Some(manager) = manager {
                    self.live_agent(manager.as_str())?;
                    // A manager that plans on a schedule takes the new project in on its own.
                    known.runs_unattended = self.workers.get(manager.as_str()).is_some_and(|w| w.schedule.enabled);
                }
                let existing = self.projects.iter().map(|(k, p)| (k.as_str(), p.name.as_str()));
                if let Some(close) = close_to(key.as_str(), name, existing) {
                    self.warn(index, close_warning("project", &close));
                }
                let manager = manager.as_ref().map(ToString::to_string);
                let project = SimProject { name: name.clone(), archived: false, manager, start: None, read: true };
                self.projects.insert(key.to_string(), project);
            }
            Operation::UpdateProject { project, name, manager, due, .. } => {
                let here = self.project(project)?;
                if let (Some(start), Some(due)) = (&here.start, due)
                    && due < start
                {
                    return Err(no("the project ends before it starts."));
                }
                known.manager = here.manager.clone();
                if let Some(manager) = manager {
                    self.live_agent(manager.as_str())?;
                }
                if let Some(entry) = self.projects.get_mut(project.as_str()) {
                    if let Some(name) = name {
                        entry.name.clone_from(name);
                    }
                    if let Some(manager) = manager {
                        entry.manager = Some(manager.to_string());
                    }
                }
            }
            _ => {}
        }
        Ok(known)
    }

    pub(super) async fn task_step(
        &mut self,
        platform: &Platform,
        index: usize,
        operation: &Operation,
    ) -> Checked<Known> {
        let mut known = Known::default();
        match operation {
            Operation::CreateTask { project, assignee, start, due, depends_on, .. } => {
                self.project(project)?;
                self.check_assignee(assignee.as_ref())?;
                if let (Some(start), Some(due)) = (start, due)
                    && due < start
                {
                    return Err(no("the task ends before it starts."));
                }
                self.read_tasks(platform, project).await?;
                let depends_on = self.dependencies(platform, project, None, depends_on).await?;
                let task = SimTask {
                    project: project.clone(),
                    state: TaskState::Backlog,
                    assignee: assignee.clone(),
                    start: start.clone(),
                    waiting: false,
                    going: false,
                    depends_on,
                };
                known.starts_workflow = self.watched(project, None);
                self.tasks.insert(step_id(index), task);
            }
            Operation::UpdateTask { task, assignee, due, depends_on, .. } => {
                let (id, mut next) = self.task(platform, task).await?;
                known.in_progress = next.state == TaskState::InProgress;
                known.releases_run = self.releases_run(&id, &next);
                self.check_assignee(assignee.as_ref())?;
                if let (Some(start), Some(due)) = (&next.start, due)
                    && due < start
                {
                    return Err(no("the task ends before it starts."));
                }
                if next.going && assignee.is_some() && *assignee != next.assignee {
                    return Err(no(format!(
                        "{id} has a run going, so it cannot be given to someone else. Move it out of In progress first."
                    )));
                }
                if let Some(depends_on) = depends_on {
                    next.depends_on = self.dependencies(platform, &next.project, Some(&id), depends_on).await?;
                }
                if assignee.is_some() {
                    next.assignee.clone_from(assignee);
                    if next.state == TaskState::InProgress && next.runs() && !next.going {
                        next.waiting = self.blocked(&next.depends_on);
                        next.going = !next.waiting;
                    }
                }
                self.tasks.insert(id, next);
            }
            Operation::MoveTask { task, state } => {
                let (id, mut next) = self.task(platform, task).await?;
                known.releases_run = self.releases_run(&id, &next);
                if next.going && *state != TaskState::InProgress {
                    return Err(no(format!(
                        "{id} has a run going, and moving it would stop it. Leave it, or let the person stop the run."
                    )));
                }
                known.starts_workflow = next.state != *state && self.watched(&next.project, Some(*state));
                if *state != TaskState::InProgress {
                    next.waiting = false;
                    next.going = false;
                } else if next.state != TaskState::InProgress && next.runs() {
                    next.waiting = self.blocked(&next.depends_on);
                    next.going = !next.waiting;
                }
                next.state = *state;
                self.tasks.insert(id, next);
                self.release();
            }
            Operation::CommentTask { task, .. } => {
                self.task(platform, task).await?;
            }
            Operation::DeleteTask { task } => {
                let (id, gone) = self.task(platform, task).await?;
                known.releases_run = self.releases_run(&id, &gone);
                self.tasks.remove(&id);
                for other in self.tasks.values_mut() {
                    other.depends_on.retain(|d| *d != id);
                }
            }
            _ => {}
        }
        Ok(known)
    }
}
