//! Projects as workflows see them (ADR-0067).

use async_trait::async_trait;
use ranzip_core::{ProjectEventKind, ProjectKey, TaskKey, Who};
use ranzip_workflows::{TaskChange, TaskDesk, WorkflowTask};

use crate::service::{NewTask, ProjectService};

/// Most of a project's history read at once.
const HISTORY: usize = 500;

#[async_trait]
impl TaskDesk for ProjectService {
    async fn create(&self, task: WorkflowTask) -> Result<TaskKey, String> {
        let new = NewTask {
            title: task.title,
            description: task.description,
            state: task.lane,
            lane: None,
            priority: Default::default(),
            assignee: task.assignee,
            start: None,
            due: None,
            depends_on: Vec::new(),
            links: Vec::new(),
        };
        let made = self.add_task_from(&task.project, new, None, Some(task.run)).await.map_err(|e| e.to_string())?;
        Ok(made.key)
    }

    async fn changes(&self, project: &ProjectKey, after: Option<u64>) -> Result<(Vec<TaskChange>, u64), String> {
        let text = |e: ranzip_core::Error| e.to_string();
        let found = self.store.project_by_key(self.tenant(), project).await.map_err(text)?;
        let found = found.ok_or_else(|| format!("There is no project {project}."))?;
        let limit = if after.is_some() { HISTORY } else { 1 };
        let events = self.store.events(self.tenant(), found.id, None, limit).await.map_err(text)?;
        let newest = events.first().map_or(0, |e| e.seq);
        let Some(after) = after else { return Ok((Vec::new(), newest)) };
        let tasks = self.store.tasks(self.tenant(), found.id).await.map_err(text)?;
        let changes = events
            .into_iter()
            .rev()
            .filter(|e| e.seq > after)
            .filter_map(|event| {
                let task = tasks.iter().find(|t| Some(&t.key) == event.task.as_ref())?;
                let (from, to) = match event.kind {
                    ProjectEventKind::TaskCreated { .. } => (None, task.state),
                    ProjectEventKind::Moved { from, to, .. } => (Some(from), to),
                    _ => return None,
                };
                Some(TaskChange {
                    seq: event.seq,
                    task: task.key.clone(),
                    title: task.title.clone(),
                    from,
                    to,
                    by_person: event.by == Some(Who::You),
                    workflow_run: task.workflow_run,
                })
            })
            .collect();
        Ok((changes, newest))
    }

    async fn exists(&self, project: &ProjectKey) -> bool {
        matches!(self.store.project_by_key(self.tenant(), project).await, Ok(Some(p)) if !p.archived)
    }
}
