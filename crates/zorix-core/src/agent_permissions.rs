//! What an agent may do without asking, set on the agent itself (ADR-0083).
//!
//! The permissions are part of a version, frozen on the run's binding and applied by the policy engine. They can make an answer
//! stricter, or let a call that is only held by default run without asking. They never add access, and never relax a deny rule,
//! a rule that requires approval, or a tool only a person may approve.

use serde::{Deserialize, Serialize};

use crate::permission::{Permission, validate_tool_pattern};

/// The most patterns one list of exceptions holds.
pub const MAX_PERMISSION_PATTERNS: usize = 64;

/// How free an agent is, from least to most.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PermissionLevel {
    /// Proposes; a person acts. A call that changes anything does not run.
    Suggest,
    /// Asks before what the default policy holds. An agent that says nothing is here.
    #[default]
    Careful,
    /// Reads run without asking; what changes something is held as at [`PermissionLevel::Careful`].
    ReadFreely,
    /// Runs everything its access reaches without asking.
    Trusted,
}

impl PermissionLevel {
    /// Every level, least free first.
    pub const ALL: [PermissionLevel; 4] =
        [PermissionLevel::Suggest, PermissionLevel::Careful, PermissionLevel::ReadFreely, PermissionLevel::Trusted];

    /// The words people read.
    pub fn label(self) -> &'static str {
        match self {
            PermissionLevel::Suggest => "Only suggests",
            PermissionLevel::Careful => "Careful",
            PermissionLevel::ReadFreely => "Reads freely",
            PermissionLevel::Trusted => "Trusted",
        }
    }

    /// The name used in files, storage and on the command line.
    pub fn as_str(self) -> &'static str {
        match self {
            PermissionLevel::Suggest => "suggest",
            PermissionLevel::Careful => "careful",
            PermissionLevel::ReadFreely => "read_freely",
            PermissionLevel::Trusted => "trusted",
        }
    }

    /// Read a level (any case; `read-freely` is read as `read_freely`).
    pub fn parse(text: &str) -> Result<Self, String> {
        let wanted = text.trim().to_ascii_lowercase().replace('-', "_");
        Self::ALL
            .into_iter()
            .find(|l| l.as_str() == wanted)
            .ok_or_else(|| format!("“{text}” is not a level: suggest, careful, read_freely or trusted."))
    }
}

/// The permissions of an agent: a level, and the tools that are exceptions to it. Each exception is a tool id or a prefix
/// ending in `*`. When a tool is in several lists, `never` wins over `always_ask`, which wins over `always_allow`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AgentPermissions {
    /// The level.
    pub level: PermissionLevel,
    /// Tools that ask before every call.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub always_ask: Vec<String>,
    /// Tools that run without asking.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub always_allow: Vec<String>,
    /// Tools that are turned off.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub never: Vec<String>,
}

/// Whether one of the patterns covers the tool.
pub fn lists_tool(patterns: &[String], tool: &str) -> bool {
    let wanted = Permission::use_tool(tool);
    patterns.iter().any(|p| Permission::use_tool(p.as_str()).covers(&wanted))
}

impl AgentPermissions {
    /// A level with no exceptions.
    pub fn new(level: PermissionLevel) -> Self {
        Self { level, ..Self::default() }
    }

    /// Whether the tool is turned off.
    pub fn forbids(&self, tool: &str) -> bool {
        lists_tool(&self.never, tool)
    }

    /// A person approved a call to this tool and asked not to be asked again. A tool the agent always asks about by name stops
    /// being one; a pattern that covers it is left as it was, and so is a tool that is turned off.
    pub fn remember(&mut self, tool: &str) {
        self.always_ask.retain(|listed| listed != tool);
        if !self.always_allow.iter().any(|listed| listed == tool) {
            self.always_allow.push(tool.to_string());
        }
    }

    /// Check what a person typed.
    pub fn validate(&self) -> Result<(), String> {
        for list in [&self.always_ask, &self.always_allow, &self.never] {
            if list.len() > MAX_PERMISSION_PATTERNS {
                return Err(format!("A list of exceptions holds {MAX_PERMISSION_PATTERNS} tools at most."));
            }
            for pattern in list {
                validate_tool_pattern(pattern).map_err(|why| format!("“{pattern}”: {why}"))?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_ordered_from_least_to_most_free_and_an_agent_that_says_nothing_is_careful() {
        assert!(PermissionLevel::Suggest < PermissionLevel::Careful);
        assert!(PermissionLevel::Careful < PermissionLevel::ReadFreely);
        assert!(PermissionLevel::ReadFreely < PermissionLevel::Trusted);
        assert_eq!(AgentPermissions::default().level, PermissionLevel::Careful);
    }

    #[test]
    fn levels_are_read_as_written_and_refuse_anything_else() {
        assert_eq!(PermissionLevel::parse(" Read-Freely ").unwrap(), PermissionLevel::ReadFreely);
        assert_eq!(serde_json::to_string(&PermissionLevel::ReadFreely).unwrap(), "\"read_freely\"");
        assert!(PermissionLevel::parse("full").is_err());
    }

    #[test]
    fn an_exception_names_a_tool_or_a_prefix() {
        let p = AgentPermissions { never: vec!["mcp.firefly.*".into(), "git.push".into()], ..Default::default() };
        assert!(p.forbids("mcp.firefly.comment") && p.forbids("git.push"));
        assert!(!p.forbids("mcp.docs.search") && !p.forbids("git.pushed"));
        assert!(p.validate().is_ok());
        let bad = AgentPermissions { always_allow: vec!["rm -rf".into()], ..Default::default() };
        assert!(bad.validate().unwrap_err().contains("rm -rf"));
    }
}
