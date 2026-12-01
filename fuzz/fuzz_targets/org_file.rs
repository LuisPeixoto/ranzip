//! An org chart someone sends, as JSON or CSV: any text, no panic.
#![no_main]
use libfuzzer_sys::fuzz_target;

fuzz_target!(|text: &str| {
    let _ = zorix_workforce::import::parse(text);
    let _ = zorix_workforce::import::parse_csv(text);
});
