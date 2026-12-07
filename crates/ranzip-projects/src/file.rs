//! A project as a file (ADR-0070): its settings, lanes and tasks, with what each waits for. No runs, costs, deliverables or
//! history. Reading one makes a new project, all or nothing, and starts nothing.

use std::collections::BTreeSet;

use ranzip_core::{
    AgentSlug, Date, Error, MAX_PROJECT_TASKS, Project, ProjectKey, ProjectLane, Result, Task, TaskKey, TaskLink,
    TaskPriority, TaskState, Who, check_dependencies, check_lanes,
};
use serde::{Deserialize, Serialize};

use crate::service::{ProjectService, RepeatSpec, planned};

/// The format name written in every file.
pub const FORMAT: &str = "project/1";
/// The largest file that is read.
pub const MAX_FILE_BYTES: usize = 5 * 1024 * 1024;

/// A project as a file: `<key>.project.json`. Strict about unknown keys.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProjectFile {
    /// The format and its version.
    pub ranzip: String,
    /// The project's key.
    pub key: ProjectKey,
    /// Its name.
    pub name: String,
    /// What it is for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// The agent that plans it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub manager: Option<AgentSlug>,
    /// First day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Date>,
    /// Last day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Date>,
    /// The most one task run may cost.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cost_limit_micros: Option<u64>,
    /// The board's own lanes.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub lanes: Vec<ProjectLane>,
    /// The tasks.
    #[serde(default)]
    pub tasks: Vec<FileTask>,
}

/// One task in a file.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct FileTask {
    /// Its number in the project it came from; what others name to wait for it.
    pub number: u32,
    /// Its title.
    pub title: String,
    /// What to do.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub description: String,
    /// Where it stands.
    pub state: TaskState,
    /// Its lane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lane: Option<String>,
    /// How urgent.
    #[serde(default)]
    pub priority: TaskPriority,
    /// Who has it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub assignee: Option<Who>,
    /// 0 to 100.
    #[serde(default)]
    pub progress: u8,
    /// First day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Date>,
    /// Last day.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub due: Option<Date>,
    /// The numbers of the tasks it waits for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub depends_on: Vec<u32>,
    /// Links.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub links: Vec<TaskLink>,
    /// When it comes back.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repeat: Option<RepeatSpec>,
    /// Its place in its lane.
    #[serde(default)]
    pub rank: i64,
}

/// The agents and teams that exist where a file is read.
#[derive(Clone, Debug, Default)]
pub struct Directory {
    /// Agents.
    pub agents: BTreeSet<AgentSlug>,
    /// Teams.
    pub teams: BTreeSet<AgentSlug>,
}

impl Directory {
    fn has(&self, who: &Who) -> bool {
        match who {
            Who::You => true,
            Who::Agent { slug } => self.agents.contains(slug),
            Who::Team { slug } => self.teams.contains(slug),
        }
    }
}

/// What reading a file would make.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct ImportPreview {
    /// The key it would take.
    pub key: ProjectKey,
    /// Its name.
    pub name: String,
    /// The names of its lanes.
    pub lanes: Vec<String>,
    /// How many tasks.
    pub tasks: usize,
    /// How many of them repeat.
    pub repeating: usize,
    /// How many links they have.
    pub links: usize,
    /// Agents and teams the file names that are not here: their tasks become yours, and a missing manager is left out.
    pub missing: Vec<String>,
    /// Whether the key is already a project here, so another one is needed.
    pub taken: bool,
}

fn invalid(message: impl Into<String>) -> Error {
    Error::InvalidInput(message.into())
}

impl ProjectFile {
    /// Read a file.
    pub fn parse(text: &str) -> Result<Self> {
        if text.len() > MAX_FILE_BYTES {
            return Err(invalid("A project file is at most 5 MB."));
        }
        let file: ProjectFile =
            serde_json::from_str(text).map_err(|e| invalid(format!("This is not a project file: {e}")))?;
        if file.ranzip != FORMAT {
            return Err(invalid(format!("This file is “{}”; this version of Ranzip reads “{FORMAT}”.", file.ranzip)));
        }
        if file.tasks.len() > MAX_PROJECT_TASKS {
            return Err(invalid(format!("A project has at most {MAX_PROJECT_TASKS} tasks.")));
        }
        Ok(file)
    }
}

impl ProjectService {
    /// A project as a file.
    pub async fn export(&self, key: &ProjectKey) -> Result<String> {
        let project = self.project(key).await?;
        let mut tasks = self.store.tasks(self.tenant(), project.id).await?;
        tasks.sort_by_key(|t| t.key.number);
        let file = ProjectFile {
            ranzip: FORMAT.into(),
            key: project.key.clone(),
            name: project.name,
            description: project.description,
            manager: project.manager,
            start: project.start,
            due: project.due,
            cost_limit_micros: project.cost_limit_micros,
            lanes: project.lanes,
            tasks: tasks
                .into_iter()
                .map(|t| FileTask {
                    number: t.key.number,
                    title: t.title,
                    description: t.description,
                    state: t.state,
                    lane: t.lane,
                    priority: t.priority,
                    assignee: t.assignee,
                    progress: t.progress,
                    start: t.start,
                    due: t.due,
                    depends_on: t.depends_on.iter().map(|k| k.number).collect(),
                    links: t.links,
                    repeat: t.repeat.map(|r| RepeatSpec { when: r.when, timezone: r.timezone }),
                    rank: t.rank,
                })
                .collect(),
        };
        let mut text = serde_json::to_string_pretty(&file).map_err(|e| Error::Storage(e.to_string()))?;
        text.push('\n');
        Ok(text)
    }

    /// Read a file and check everything in it, without writing anything.
    pub async fn preview_import(&self, text: &str, key: Option<ProjectKey>, here: &Directory) -> Result<ImportPreview> {
        let planned = self.plan_import(text, key, here)?;
        let taken = self.store.project_by_key(self.tenant(), &planned.project.key).await?.is_some();
        Ok(ImportPreview {
            key: planned.project.key.clone(),
            name: planned.project.name.clone(),
            lanes: planned.project.board_lanes().into_iter().map(|l| l.name).collect(),
            tasks: planned.tasks.len(),
            repeating: planned.tasks.iter().filter(|t| t.repeat.is_some()).count(),
            links: planned.tasks.iter().map(|t| t.links.len()).sum(),
            missing: planned.missing,
            taken,
        })
    }

    /// Make the project a file describes, under `key` when given. Nothing is written unless all of it is right, nothing starts a
    /// run, and the tasks are not news to workflows.
    pub async fn import(&self, text: &str, key: Option<ProjectKey>, here: &Directory) -> Result<ImportPreview> {
        let preview = self.preview_import(text, key.clone(), here).await?;
        if preview.taken {
            return Err(invalid(format!("There is already a project {}. Give the new one another key.", preview.key)));
        }
        let planned = self.plan_import(text, key, here)?;
        let project = self.store.create_project(self.tenant(), planned.project, Some(Who::You)).await?;
        if let Err(error) = self.write_tasks(&project, planned.tasks).await {
            self.store.remove_project(self.tenant(), project.id).await?;
            return Err(error);
        }
        Ok(preview)
    }

    async fn write_tasks(&self, project: &Project, tasks: Vec<Task>) -> Result<()> {
        for mut task in tasks {
            let number = self.store.next_task_number(self.tenant(), project.id).await?;
            if number != task.key.number {
                return Err(Error::Storage("the new project was changed while it was being filled".into()));
            }
            task.project = project.id;
            if !self.store.put_task(self.tenant(), &task, None, &[]).await? {
                return Err(Error::Storage(format!("{} could not be written", task.key)));
            }
        }
        Ok(())
    }

    fn plan_import(&self, text: &str, key: Option<ProjectKey>, here: &Directory) -> Result<Planned> {
        let file = ProjectFile::parse(text)?;
        let now = self.now();
        let key = key.unwrap_or(file.key);
        let mut missing = BTreeSet::new();
        let mut project = Project::new(self.tenant().clone(), key.clone(), file.name.trim(), now);
        project.description = file.description;
        project.manager = file.manager.filter(|slug| {
            let here = here.agents.contains(slug);
            if !here {
                missing.insert(slug.to_string());
            }
            here
        });
        project.start = file.start;
        project.due = file.due;
        project.cost_limit_micros = file.cost_limit_micros;
        if !file.lanes.is_empty() {
            check_lanes(&file.lanes).map_err(invalid)?;
        }
        project.lanes = file.lanes;
        project.validate()?;

        // New keys, in the order of the numbers the file has.
        let mut source = file.tasks;
        source.sort_by_key(|t| t.number);
        let mut keys = std::collections::BTreeMap::new();
        for (index, task) in source.iter().enumerate() {
            let number = u32::try_from(index + 1).map_err(|_| invalid("Too many tasks."))?;
            let new = TaskKey::new(key.clone(), number).map_err(invalid)?;
            if keys.insert(task.number, new).is_some() {
                return Err(invalid(format!("Two tasks have the number {}.", task.number)));
            }
        }
        let mut tasks = Vec::with_capacity(source.len());
        for item in source {
            let new = keys[&item.number].clone();
            let title = item.title.trim().to_string();
            let mut task = Task::new(self.tenant().clone(), project.id, new, title.as_str(), now);
            task.description = item.description;
            task.state = item.state;
            task.lane = item.lane.filter(|id| project.lanes.iter().any(|l| &l.id == id));
            task.priority = item.priority;
            task.assignee = item.assignee.map(|who| {
                if here.has(&who) {
                    who
                } else {
                    missing.insert(who.label());
                    Who::You
                }
            });
            task.progress = item.progress;
            task.start = item.start;
            task.due = item.due;
            task.links = item.links;
            task.rank = item.rank;
            task.done_at = (task.state == TaskState::Done).then_some(now);
            task.repeat = item.repeat.map(|spec| planned(&spec, now)).transpose()?;
            task.depends_on = item
                .depends_on
                .iter()
                .map(|n| {
                    keys.get(n)
                        .cloned()
                        .ok_or_else(|| invalid(format!("A task waits for number {n}, which is not in the file.")))
                })
                .collect::<Result<_>>()?;
            task.validate().map_err(|e| invalid(format!("Task {}: {e}", item.number)))?;
            tasks.push(task);
        }
        for task in &tasks {
            check_dependencies(&task.key, &task.depends_on, &tasks)?;
        }
        Ok(Planned { project, tasks, missing: missing.into_iter().collect() })
    }
}

struct Planned {
    project: Project,
    tasks: Vec<Task>,
    missing: Vec<String>,
}
