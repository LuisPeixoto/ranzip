//! Ranzip tools: built-in demonstration tools.
//!
//! They exist to prove the tool architecture end to end, and are small on purpose:
//! `clock.now`, `math.evaluate`, `text.stats`, `notes.put`, `notes.get`, the file tools `workspace.list`,
//! `workspace.read`, `workspace.search`, `workspace.write` and `workspace.edit`, which are confined to one folder, and the git tools of that folder.

pub mod copy;
pub mod git;
mod math;
mod notes;
mod scratch;
mod search;
mod simple;
pub mod workspace;

use std::path::PathBuf;
use std::sync::Arc;

pub use math::{MathTool, evaluate};
pub use notes::{GetNoteTool, Notebook, PutNoteTool};
use ranzip_core::{Result, Tool, ToolRegistry};
pub use scratch::scratch_tools;
pub use search::SearchTool;
pub use simple::{ClockTool, TextStatsTool};
pub use workspace::{EditTool, ListTool, ReadTool, RelativePath, ViewImageTool, WriteTool};

/// Where the built-in tools keep what they need.
#[derive(Clone, Debug)]
pub struct BuiltinConfig {
    /// The notes file.
    pub notes_file: PathBuf,
}

/// Every built-in tool.
pub fn builtin_tools(config: &BuiltinConfig) -> Vec<Arc<dyn Tool>> {
    let notebook = Notebook::new(config.notes_file.clone());
    let mut tools: Vec<Arc<dyn Tool>> = vec![
        Arc::new(ClockTool::new()),
        Arc::new(MathTool::new()),
        Arc::new(TextStatsTool::new()),
        Arc::new(ListTool::new()),
        Arc::new(ReadTool::new()),
        Arc::new(ViewImageTool::new()),
        Arc::new(WriteTool::new()),
        Arc::new(EditTool::new()),
        Arc::new(SearchTool::new()),
        Arc::new(PutNoteTool::new(notebook.clone())),
        Arc::new(GetNoteTool::new(notebook)),
    ];
    tools.extend(git::git_tools());
    tools
}

/// Register every built-in tool.
pub fn register_builtin(registry: &dyn ToolRegistry, config: &BuiltinConfig) -> Result<()> {
    for tool in builtin_tools(config) {
        registry.register(tool)?;
    }
    Ok(())
}
