//! A built-in tool nobody described is one the assistant and a person cannot know about: every tool the program registers is in
//! `docs/tools.md`, so a new one fails here until it is written down.

mod common;

use std::collections::BTreeSet;
use std::path::PathBuf;

use ranzip_core::ToolRegistry;

#[tokio::test]
async fn every_built_in_tool_is_described_in_the_tools_guide() {
    let w = common::world(Vec::new()).await;
    let _ = &w;
    let registry = common::registry_of(&w);
    let guide = std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/tools.md")).unwrap();
    // The tools of the program itself; those of an integration are in the guide of that integration.
    let plain = ranzip_runtime::InMemoryToolRegistry::new();
    ranzip_tools::register_builtin(&plain, &ranzip_tools::BuiltinConfig { notes_file: w.home.join("notes.json") })
        .unwrap();
    let mut ids: BTreeSet<String> = plain.list().into_iter().map(|spec| spec.id).collect();
    ids.extend(
        registry
            .list()
            .into_iter()
            .map(|spec| spec.id)
            .filter(|id| ["exec.", "web.", "work."].iter().any(|p| id.starts_with(p))),
    );
    assert!(ids.contains("exec.run") && ids.contains("work.deliver") && ids.contains("workspace.edit"), "{ids:?}");
    let missing: Vec<&String> = ids.iter().filter(|id| !guide.contains(&format!("`{id}`"))).collect();
    assert!(missing.is_empty(), "docs/tools.md does not describe: {missing:?}");
}
