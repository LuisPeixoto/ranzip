//! A project file someone sends: any text, no panic.
#![no_main]
use libfuzzer_sys::fuzz_target;
use ranzip_projects::ProjectFile;

fuzz_target!(|text: &str| {
    if let Ok(file) = ProjectFile::parse(text) {
        let again = serde_json::to_string(&file).expect("what was read is written");
        let _ = ProjectFile::parse(&again);
    }
});
