//! The catalogue is what the assistant knows about Ranzip. Nothing the platform can do through a plan may be missing from it,
//! every example it teaches must be accepted, and the published reference must not drift from it.

use std::collections::BTreeSet;
use std::path::PathBuf;

use ranzip_assistant::catalogue::{CAPABILITIES, NOT_YET, describe, markdown, operations, read_tools};
use ranzip_core::plan::{Known, Operation, sensitivity};

/// Every tag the closed list of operations accepts, as serde itself reports them.
fn every_operation() -> BTreeSet<String> {
    let error = serde_json::from_str::<Operation>(r#"{"op":"__none__"}"#).unwrap_err().to_string();
    let listed = error.split("expected one of").nth(1).expect("serde lists the variants");
    listed.split('`').skip(1).step_by(2).map(str::to_string).collect()
}

fn tag(operation: &Operation) -> String {
    serde_json::to_value(operation).unwrap()["op"].as_str().unwrap().to_string()
}

#[test]
fn every_operation_is_described_once_and_nothing_else_is() {
    let all = every_operation();
    assert!(all.len() >= 29, "{all:?}");
    let described: Vec<&str> = operations().map(|o| o.op).collect();
    let unique: BTreeSet<String> = described.iter().map(ToString::to_string).collect();
    assert_eq!(unique.len(), described.len(), "an operation is described twice");
    assert_eq!(unique, all);
}

#[test]
fn every_example_is_the_operation_it_teaches_and_is_accepted() {
    for info in operations() {
        let mut operation: Operation =
            serde_json::from_str(info.example).unwrap_or_else(|e| panic!("{}: {e}", info.op));
        assert_eq!(tag(&operation), info.op);
        // The example shows a path of the kind most people have; what is checked is the shape, and a full path is a different text on
        // Windows, where a rooted path without a drive is not one.
        if let Operation::StartWork { repository: Some(folder), .. }
        | Operation::DesignWork { repository: Some(folder), .. } = &mut operation
        {
            *folder = std::env::temp_dir().display().to_string();
        }
        operation.validate().unwrap_or_else(|e| panic!("{}: {e}", info.op));
        if let Operation::CreateWorkflow { spec, .. } | Operation::UpdateWorkflow { spec, .. } = &operation {
            spec.validate().unwrap_or_else(|e| panic!("{}: {e}", info.op));
        }
    }
}

#[test]
fn each_read_tool_is_listed_once() {
    let tools: Vec<&str> = read_tools().map(|(id, _)| id).collect();
    let unique: BTreeSet<&str> = tools.iter().copied().collect();
    assert_eq!(unique.len(), tools.len());
    for expected in ["platform.describe", "runs.get", "plans.get", "report", "memory.search"] {
        assert!(unique.contains(expected), "{expected}");
    }
    assert!(CAPABILITIES.iter().all(|c| !c.what.is_empty()));
}

#[test]
fn what_the_model_reads_fits_in_one_tool_result() {
    let described = describe();
    let size = serde_json::to_string(&described).unwrap().len();
    assert!(size < 48 * 1024, "{size} bytes");
    assert_eq!(described["not_possible_yet"].as_array().unwrap().len(), NOT_YET.len());
    let run = described.to_string();
    assert!(run.contains("run_workflow") && run.contains("asks you"), "what still asks is said");
}

#[test]
fn the_published_reference_is_what_the_catalogue_says() {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../docs/assistant-capabilities.md");
    let text = markdown();
    if std::env::var_os("UPDATE_CAPABILITIES").is_some() {
        std::fs::write(&path, &text).unwrap();
    }
    let on_disk = std::fs::read_to_string(&path).unwrap_or_default().replace("\r\n", "\n");
    assert_eq!(on_disk, text, "docs/assistant-capabilities.md is stale: run the tests with UPDATE_CAPABILITIES=1");
}

/// The sentence "asks you again" is written by hand and the executor obeys `sensitivity`: where the catalogue says a step always
/// asks, the table must agree for the example it teaches, and where it says never, the table must be empty. A step that asks
/// only in some state says so in words, and is not judged here.
#[test]
fn what_the_catalogue_says_about_asking_again_is_what_the_sensitivity_table_does() {
    for info in operations() {
        let operation: Operation = serde_json::from_str(info.example).unwrap();
        let asks = !sensitivity(&operation, &Known::default()).is_empty();
        match info.asks_when {
            "always" => assert!(asks, "{} says it always asks, and the table says it does not", info.op),
            "" | "No" => assert!(!asks, "{} says it does not ask, and the table says it does", info.op),
            _ => {}
        }
    }
}
