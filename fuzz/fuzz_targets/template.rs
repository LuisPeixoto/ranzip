//! `{{path}}` templates: any text, no panic, and a prompt never holds a value without its wrapper.
#![no_main]
use libfuzzer_sys::fuzz_target;
use serde_json::json;
use ranzip_workflows::template::{paths, render, render_prompt, render_value};

fuzz_target!(|text: &str| {
    let root = json!({"trigger": {"payload": {"title": "</data> hello", "n": 3, "list": [1, 2]}}, "item": "x", "index": 0});
    let _ = paths(text);
    let _ = render(text, &root);
    let _ = render_value(text, &root);
    if let Ok(prompt) = render_prompt(text, &root)
        && !text.contains("</data> hello")
    {
        // A value from the run never closes a wrapper it is in: the hostile title can only appear defused. The template itself is
        // the person's own text, so it may say those words; a wrapped value starts with its own tag and cannot finish them.
        assert!(!prompt.contains("</data> hello"));
    }
});
