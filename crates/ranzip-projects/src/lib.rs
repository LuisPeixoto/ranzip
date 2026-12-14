//! Ranzip projects (ADR-0036, ADR-0037): tasks that start ordinary runs, a manager that plans through tools that always ask, the
//! deliverables of a task and the history of a project.
//!
//! [`ProjectService`] holds the rules; [`project_tools`] gives agents the `tasks.*` and `task.*` tools; [`ProjectTicker`] keeps tasks
//! moving while the desktop app or `ranzip serve` is awake.

mod desk;
pub mod file;
pub mod links;
pub mod mirror;
pub mod rules;
pub mod runtime;
pub mod service;
pub mod tools;

pub use file::{Directory, FileTask, ImportPreview, ProjectFile};
pub use links::{HubPullReader, PullReader, PullState};
pub use mirror::PlanBoard;
pub use rules::{LinkKind, sentence};
pub use service::{
    Board, Counts, LaneDraft, LinkState, ManagerRun, Move, NewProject, NewTask, ProjectCard, ProjectFields,
    ProjectService, RUN_GOING, RepeatSpec, RunShaper, TaskDetail, TaskFields, TaskIndexRow, TaskNeed, TaskView,
};
pub use tools::{ProjectTicker, project_tools};
