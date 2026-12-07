//! Reading the JSON object a model was asked to answer with, also when it put words around it.

use serde_json::Value;

/// The object in a reply: the whole text, or what lies between its first `{` and its last `}`.
pub(crate) fn object_in(text: &str) -> Option<Value> {
    let text = text.trim();
    let whole = serde_json::from_str::<Value>(text).ok();
    let inside = || {
        let (start, end) = (text.find('{')?, text.rfind('}')?);
        serde_json::from_str::<Value>(text.get(start..=end)?).ok()
    };
    whole.filter(Value::is_object).or_else(inside).filter(Value::is_object)
}
