//! What changed between two versions of an agent, line by line, over their Markdown form.

use ranzip_core::access::compile_access;
use ranzip_core::{AgentPermissions, AgentSpec, Grants, LearningMode, Limits, lists_tool, shared_models, tool_grant};
use similar::{ChangeTag, TextDiff};

use crate::format;

/// One line of a diff.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DiffLine {
    /// Same, added or removed.
    pub kind: Change,
    /// The line, without its newline.
    pub text: String,
}

/// What happened to a line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    /// In both.
    Same,
    /// Only in the newer.
    Added,
    /// Only in the older.
    Removed,
}

/// The lines that differ between two versions, with a little unchanged context kept between them by the caller if wanted.
pub fn diff(old: &AgentSpec, new: &AgentSpec) -> Vec<DiffLine> {
    diff_text(&format::render(old, None), &format::render(new, None))
}

/// The lines that differ between two texts.
pub fn diff_text(a: &str, b: &str) -> Vec<DiffLine> {
    TextDiff::from_lines(a, b)
        .iter_all_changes()
        .map(|change| DiffLine {
            kind: match change.tag() {
                ChangeTag::Equal => Change::Same,
                ChangeTag::Insert => Change::Added,
                ChangeTag::Delete => Change::Removed,
            },
            text: change.value().trim_end_matches('\n').to_string(),
        })
        .collect()
}

/// What `new` may do that `old` could not, in words a person can check before saving it. Empty when it only keeps or narrows.
///
/// Tools and access are compared by what they cover, not by how they are written. A skill counts when its content is new,
/// because its scripts are new code.
pub fn widened(old: &AgentSpec, new: &AgentSpec) -> Vec<String> {
    let had = old.grants().unwrap_or_else(|_| Grants::none());
    let beyond = |grants: Result<Grants, String>| match grants {
        Ok(grants) => grants.iter().any(|p| !had.allows(p)),
        // An entry that does not compile is refused when saved; naming it here hides nothing.
        Err(_) => true,
    };
    let mut wider = Vec::new();
    for tool in &new.tools {
        if beyond(tool_grant(tool).map(|p| Grants::none().with(p))) {
            wider.push(format!("tool {tool}"));
        }
    }
    for entry in &new.access {
        if beyond(compile_access(std::slice::from_ref(entry))) {
            wider.push(format!("access {entry}"));
        }
    }
    let any = |list: &[String]| list.is_empty() || list.iter().any(|p| p == "*");
    if !any(&old.models.allowed) {
        if any(&new.models.allowed) {
            wider.push("any model".into());
        } else {
            for pattern in &new.models.allowed {
                let one = std::slice::from_ref(pattern);
                if shared_models(one, &old.models.allowed) != one {
                    wider.push(format!("model {pattern}"));
                }
            }
        }
    }
    for pin in &new.skills {
        if !old.skills.contains(pin) {
            wider.push(format!("skill {}", pin.name));
        }
    }
    wider.extend(raised_limits(&old.limits, &new.limits));
    wider.extend(loosened(old.permissions.as_ref(), new.permissions.as_ref()));
    wider.extend(learns_more(old, new));
    wider
}

/// Learning keeps things for later runs and sends what was said to a model, so more of it is said before it is saved.
fn learns_more(old: &AgentSpec, new: &AgentSpec) -> Option<String> {
    let learning = new.learning.as_ref().filter(|_| new.agent_memory)?;
    let before = old.learning.as_ref().filter(|_| old.agent_memory);
    match (before.map(|l| l.mode), learning.mode) {
        (None | Some(LearningMode::Suggest), LearningMode::Automatic) => Some("learning on its own".into()),
        (None, LearningMode::Suggest) => Some("proposing things to remember".into()),
        _ => {
            let model = learning.model.as_deref()?;
            (before.and_then(|l| l.model.as_deref()) != Some(model)).then(|| format!("learning with the model {model}"))
        }
    }
}

/// What the newer permissions let run that the older held back. An agent without permissions is careful.
fn loosened(old: Option<&AgentPermissions>, new: Option<&AgentPermissions>) -> Vec<String> {
    let none = AgentPermissions::default();
    let (old, new) = (old.unwrap_or(&none), new.unwrap_or(&none));
    let mut wider = Vec::new();
    if new.level > old.level {
        wider.push(format!("the permission level “{}”", new.level.label()));
    }
    // A pattern is covered when a pattern of the other list covers it: `files.*` covers `files.write`.
    let missing = |of: &[String], from: &[String]| -> Vec<String> {
        of.iter().filter(|p| !lists_tool(from, p)).cloned().collect()
    };
    wider.extend(missing(&new.always_allow, &old.always_allow).iter().map(|t| format!("{t} without asking")));
    wider.extend(missing(&old.always_ask, &new.always_ask).iter().map(|t| format!("{t} without always asking")));
    wider.extend(missing(&old.never, &new.never).iter().map(|t| format!("{t}, which was turned off")));
    wider
}

fn raised_limits(old: &Limits, new: &Limits) -> Vec<String> {
    // `None` is no limit at all, which is the highest there is.
    let up = |a: Option<u64>, b: Option<u64>| a.is_some_and(|a| b.is_none_or(|b| b > a));
    [
        ("tokens", up(old.max_total_tokens, new.max_total_tokens)),
        ("cost", up(old.max_cost_micros, new.max_cost_micros)),
        ("tool calls", new.max_tool_calls > old.max_tool_calls),
        ("steps", new.max_iterations > old.max_iterations),
        ("time", new.max_active_ms > old.max_active_ms),
    ]
    .into_iter()
    .filter(|(_, raised)| *raised)
    .map(|(name, _)| format!("a higher limit of {name}"))
    .collect()
}

/// How many lines were added and removed.
pub fn summarize(lines: &[DiffLine]) -> (usize, usize) {
    let count = |kind| lines.iter().filter(|l| l.kind == kind).count();
    (count(Change::Added), count(Change::Removed))
}

#[cfg(test)]
mod tests {
    #[test]
    fn only_what_is_more_than_before_counts_as_widening() {
        let mut old = AgentSpec::new(ranzip_core::AgentSlug::new("a").unwrap(), "A", "demo");
        old.tools = vec!["math.evaluate".into()];
        old.access = vec!["read:*".into()];
        old.models.allowed = vec!["openai/*".into()];
        old.limits.max_cost_micros = Some(100);
        assert!(widened(&old, &old).is_empty());
        let mut less = old.clone();
        less.access = vec!["read:docs/*".into()];
        less.tools.clear();
        less.models.allowed = vec!["openai/gpt-5".into()];
        less.limits.max_cost_micros = Some(50);
        assert!(widened(&old, &less).is_empty(), "{:?}", widened(&old, &less));
        let mut more = old.clone();
        more.access.push("write:*".into());
        more.models.allowed.clear();
        more.limits.max_cost_micros = None;
        assert_eq!(widened(&old, &more), ["access write:*", "any model", "a higher limit of cost"]);
    }

    use super::*;
    use ranzip_core::{AgentSlug, Learning, PermissionLevel};

    #[test]
    fn a_looser_level_or_exception_is_widening_and_a_stricter_one_is_not() {
        let list = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        let mut held = spec("x");
        held.permissions = Some(AgentPermissions {
            level: PermissionLevel::Careful,
            always_ask: list(&["mcp.github.*"]),
            always_allow: list(&["files.*"]),
            never: list(&["git.push"]),
        });
        let mut stricter = held.clone();
        stricter.permissions = Some(AgentPermissions {
            level: PermissionLevel::Suggest,
            always_ask: list(&["mcp.*"]),
            always_allow: list(&["files.write"]),
            never: list(&["git.*"]),
        });
        assert!(widened(&held, &stricter).is_empty(), "{:?}", widened(&held, &stricter));
        let mut looser = held.clone();
        looser.permissions = Some(AgentPermissions {
            level: PermissionLevel::Trusted,
            always_allow: list(&["files.*", "notes.put"]),
            ..AgentPermissions::default()
        });
        let wider = widened(&held, &looser);
        assert_eq!(
            wider,
            [
                "the permission level “Trusted”",
                "notes.put without asking",
                "mcp.github.* without always asking",
                "git.push, which was turned off"
            ]
        );
        // Taking the permissions away from an agent that only suggested makes it careful, which is more.
        let mut none = stricter.clone();
        none.permissions = None;
        assert!(widened(&stricter, &none).iter().any(|w| w.contains("Careful")));
    }

    #[test]
    fn learning_more_than_before_is_widening() {
        let off = spec("x");
        let mut suggests = off.clone();
        suggests.learning = Some(Learning { mode: LearningMode::Suggest, model: None });
        let mut automatic = off.clone();
        automatic.learning = Some(Learning::automatic());
        assert_eq!(widened(&off, &suggests), ["proposing things to remember"]);
        assert_eq!(widened(&suggests, &automatic), ["learning on its own"]);
        assert_eq!(widened(&off, &automatic), ["learning on its own"]);
        assert!(widened(&automatic, &suggests).is_empty() && widened(&automatic, &off).is_empty());
        let mut elsewhere = automatic.clone();
        elsewhere.learning.as_mut().unwrap().model = Some("other/model".into());
        assert_eq!(widened(&automatic, &elsewhere), ["learning with the model other/model"]);
        // Without a memory of its own an agent learns nothing, whatever the file says.
        let mut forgetful = automatic.clone();
        forgetful.agent_memory = false;
        assert!(widened(&off, &forgetful).is_empty());
        assert_eq!(widened(&forgetful, &automatic), ["learning on its own"]);
    }

    fn spec(instructions: &str) -> AgentSpec {
        let mut spec = AgentSpec::new(AgentSlug::new("a").unwrap(), "A", "demo");
        spec.instructions = instructions.into();
        spec
    }

    #[test]
    fn the_same_agent_has_no_changes_and_an_edit_shows_exactly_what_changed() {
        let a = spec("Be brief.");
        assert_eq!(summarize(&diff(&a, &a)), (0, 0));
        let mut b = spec("Be brief.\nBe kind.");
        b.tools = vec!["math.*".into()];
        let lines = diff(&a, &b);
        let added: Vec<&str> = lines.iter().filter(|l| l.kind == Change::Added).map(|l| l.text.as_str()).collect();
        assert!(added.contains(&"Be kind.") && added.iter().any(|l| l.contains("math.*")), "{added:?}");
        assert!(lines.iter().filter(|l| l.kind == Change::Removed).any(|l| l.text == "tools: []"));
    }
}
