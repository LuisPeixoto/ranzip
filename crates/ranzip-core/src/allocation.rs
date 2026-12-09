//! Ranks, model classes, the policy that chooses a model and the structure of a piece of work (ADR-0097, ADR-0098).
//!
//! A **rank** says how much responsibility a worker carries and a **model class** says how capable a model must be. Neither grants
//! anything: they are labels that the allocation of models reads to choose a model, always inside what the agent, the run
//! that asked it and the policy allow.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::str::FromStr;

use serde::{Deserialize, Serialize};

use crate::agent::AgentSlug;
use crate::error::{Error, Result};

/// Most members one structure lists.
pub const MAX_STRUCTURE_MEMBERS: usize = 32;
/// The longest sentence about a member's responsibility.
pub const MAX_RESPONSIBILITY: usize = 200;
/// Most models listed for one class.
pub const MAX_CLASS_MODELS: usize = 8;
/// Most escalations a task may have.
pub const MAX_ESCALATIONS: u8 = 4;
/// How long a model selector may be.
pub const MAX_SELECTOR: usize = 200;

fn invalid(what: impl Into<String>) -> Error {
    Error::InvalidInput(what.into())
}

/// How much responsibility a worker carries.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Rank {
    /// Plans, decides and coordinates others.
    Strategic,
    /// Does specialised work.
    Specialist,
    /// Does routine work.
    Operational,
}

impl Rank {
    /// Every rank, from the most responsibility.
    pub const ALL: [Rank; 3] = [Rank::Strategic, Rank::Specialist, Rank::Operational];

    /// The word the command line and files use.
    pub fn as_str(self) -> &'static str {
        match self {
            Rank::Strategic => "strategic",
            Rank::Specialist => "specialist",
            Rank::Operational => "operational",
        }
    }

    /// The class a rank starts from, before the activity is weighed.
    pub fn class(self) -> ModelClass {
        match self {
            Rank::Strategic => ModelClass::Advanced,
            Rank::Specialist => ModelClass::Standard,
            Rank::Operational => ModelClass::Economy,
        }
    }
}

impl fmt::Display for Rank {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for Rank {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "strategic" => Ok(Rank::Strategic),
            "specialist" => Ok(Rank::Specialist),
            "operational" => Ok(Rank::Operational),
            other => {
                Err(invalid(format!("“{other}” is not a rank. The ranks are strategic, specialist and operational.")))
            }
        }
    }
}

/// How capable a model must be. Ordered from the cheapest.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ModelClass {
    /// Cheap and quick, for routine work.
    Economy,
    /// A balance, for specialised work.
    Standard,
    /// The most capable, for planning and hard or risky decisions.
    Advanced,
}

impl ModelClass {
    /// Every class, cheapest first.
    pub const ALL: [ModelClass; 3] = [ModelClass::Economy, ModelClass::Standard, ModelClass::Advanced];

    /// The word the command line and files use.
    pub fn as_str(self) -> &'static str {
        match self {
            ModelClass::Economy => "economy",
            ModelClass::Standard => "standard",
            ModelClass::Advanced => "advanced",
        }
    }

    /// The class of a model the catalogue gives a tier from 1 (small) to 5 (the largest). A model of unknown tier is standard.
    pub fn of_tier(tier: Option<u8>) -> ModelClass {
        match tier {
            Some(1) | Some(2) => ModelClass::Economy,
            Some(4) | Some(5) => ModelClass::Advanced,
            _ => ModelClass::Standard,
        }
    }

    /// One step up, or none at the top.
    pub fn up(self) -> Option<ModelClass> {
        match self {
            ModelClass::Economy => Some(ModelClass::Standard),
            ModelClass::Standard => Some(ModelClass::Advanced),
            ModelClass::Advanced => None,
        }
    }

    /// One step down, or none at the bottom.
    pub fn down(self) -> Option<ModelClass> {
        match self {
            ModelClass::Economy => None,
            ModelClass::Standard => Some(ModelClass::Economy),
            ModelClass::Advanced => Some(ModelClass::Standard),
        }
    }
}

impl fmt::Display for ModelClass {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ModelClass {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "economy" => Ok(ModelClass::Economy),
            "standard" => Ok(ModelClass::Standard),
            "advanced" => Ok(ModelClass::Advanced),
            other => {
                Err(invalid(format!("“{other}” is not a model class. The classes are economy, standard and advanced.")))
            }
        }
    }
}

/// What kind of activity a task is.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityKind {
    /// Planning, splitting a goal, deciding.
    Plan,
    /// Looking things up and reading.
    Research,
    /// Writing or changing code.
    Code,
    /// Checking somebody else's work.
    Review,
    /// Writing text.
    Write,
    /// Routine operation: moving, sorting, formatting, running.
    Operate,
    /// Anything else.
    #[default]
    Other,
}

impl ActivityKind {
    /// Every kind.
    pub const ALL: [ActivityKind; 7] = [
        ActivityKind::Plan,
        ActivityKind::Research,
        ActivityKind::Code,
        ActivityKind::Review,
        ActivityKind::Write,
        ActivityKind::Operate,
        ActivityKind::Other,
    ];

    /// The word a task and a file use.
    pub fn as_str(self) -> &'static str {
        match self {
            ActivityKind::Plan => "plan",
            ActivityKind::Research => "research",
            ActivityKind::Code => "code",
            ActivityKind::Review => "review",
            ActivityKind::Write => "write",
            ActivityKind::Operate => "operate",
            ActivityKind::Other => "other",
        }
    }
}

impl fmt::Display for ActivityKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for ActivityKind {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim().to_ascii_lowercase();
        ActivityKind::ALL
            .into_iter()
            .find(|k| k.as_str() == s)
            .ok_or_else(|| invalid(format!("“{s}” is not a kind of activity.")))
    }
}

/// How much of something an activity has: complexity or risk.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Degree {
    /// Little.
    Low,
    /// Some. What an activity is taken to have when nobody says.
    #[default]
    Medium,
    /// A lot.
    High,
}

impl Degree {
    /// The word a task and a file use.
    pub fn as_str(self) -> &'static str {
        match self {
            Degree::Low => "low",
            Degree::Medium => "medium",
            Degree::High => "high",
        }
    }
}

impl FromStr for Degree {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "low" => Ok(Degree::Low),
            "medium" => Ok(Degree::Medium),
            "high" => Ok(Degree::High),
            other => Err(invalid(format!("“{other}” is not low, medium or high."))),
        }
    }
}

impl fmt::Display for Degree {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// What a delegating agent says about a task. Enumerations only: the words of a model never reach a decision (ADR-0098).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct ActivityProfile {
    /// What kind of activity it is.
    #[serde(default)]
    pub kind: ActivityKind,
    /// How hard it is.
    #[serde(default)]
    pub complexity: Degree,
    /// How much a wrong result would cost.
    #[serde(default)]
    pub risk: Degree,
}

/// The settings that decide how models are chosen. They live in the organisation's settings.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct AllocationPolicy {
    /// Whether models are chosen by Ranzip. Off, a task uses its agent's own model as before.
    pub enabled: bool,
    /// The models of each class, best first. A class with none takes the models that are connected, by catalogue tier and price.
    #[serde(skip_serializing_if = "BTreeMap::is_empty")]
    pub class_models: BTreeMap<ModelClass, Vec<String>>,
    /// The most capable class a choice may reach without a person changing the policy.
    pub max_class: ModelClass,
    /// The most advanced models may cost in a week, in millionths of a dollar. None means no cap.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub advanced_weekly_cap_micros: Option<u64>,
    /// Whether a task that failed for want of capability is tried again on the next class.
    pub escalation: bool,
    /// The most times one task is tried again.
    pub max_escalations: u8,
}

impl Default for AllocationPolicy {
    /// Chosen by Ranzip from what is connected, advanced at most, escalating up to two times.
    fn default() -> Self {
        Self {
            enabled: true,
            class_models: BTreeMap::new(),
            max_class: ModelClass::Advanced,
            advanced_weekly_cap_micros: None,
            escalation: true,
            max_escalations: 2,
        }
    }
}

impl AllocationPolicy {
    /// Whether it is what a new organisation has, so that it is left out of records.
    pub fn is_default(&self) -> bool {
        *self == AllocationPolicy::default()
    }

    /// Check what a person typed.
    pub fn validate(&self) -> Result<()> {
        if self.advanced_weekly_cap_micros == Some(0) {
            return Err(invalid(
                "A weekly cap of nothing for the advanced models stops them for good; turn allocation off, or lower the highest class, instead.",
            ));
        }
        if self.max_escalations > MAX_ESCALATIONS {
            return Err(invalid(format!("A task is tried again {MAX_ESCALATIONS} times at most.")));
        }
        let mut listed: BTreeMap<&str, ModelClass> = BTreeMap::new();
        for (class, models) in &self.class_models {
            if models.len() > MAX_CLASS_MODELS {
                return Err(invalid(format!("The {class} class lists {MAX_CLASS_MODELS} models at most.")));
            }
            for model in models {
                check_selector(model)?;
                // A model that is in two classes would be told apart by the order they are written in, so it is in one.
                if let Some(other) = listed.insert(model.trim(), *class)
                    && other != *class
                {
                    return Err(invalid(format!(
                        "{} is listed in the {other} class and in the {class} class; it is in one.",
                        model.trim()
                    )));
                }
            }
        }
        Ok(())
    }
}

/// A model selector a person wrote: something the router resolves. Only its shape is checked here; whether the agent allows it is
/// checked where the agent is known.
pub fn check_selector(selector: &str) -> Result<()> {
    let s = selector.trim();
    if s.is_empty() || s.chars().count() > MAX_SELECTOR {
        return Err(invalid(format!("A model is written in 1 to {MAX_SELECTOR} characters, such as provider/model.")));
    }
    if s.chars().any(|c| c.is_control() || c.is_whitespace()) {
        return Err(invalid("A model has no spaces or control characters."));
    }
    Ok(())
}

/// Whether a selector a person wrote names a model the patterns allow, when that can be told from the text: `provider/model` with or
/// without a `#variant`. A route or an alias stands for other models, so it is `None` here and is checked when it is resolved.
pub fn selector_allowed(patterns: &[String], selector: &str) -> Option<bool> {
    let s = selector.trim();
    if s.starts_with("route:") {
        return None;
    }
    let s = s.split('#').next().unwrap_or(s);
    let (provider, model) = s.split_once('/')?;
    Some(crate::agent::model_allowed(patterns, Some(provider), model))
}

/// A member of a structure.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Member {
    /// The agent.
    pub agent: AgentSlug,
    /// How much responsibility it carries here.
    pub rank: Rank,
    /// Who it answers to inside the structure; none is the coordinator.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reports_to: Option<AgentSlug>,
    /// The class of model it works with here, when it differs from its rank's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<ModelClass>,
    /// One sentence about what it is responsible for.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub responsibility: String,
}

/// How the members of one project or one piece of work are arranged (ADR-0097). It is data on the project or the work, not part of
/// an envelope, and it names only agents a person already allows.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Structure {
    /// The members, in the order they are shown.
    #[serde(default)]
    pub members: Vec<Member>,
    /// Whether Ranzip made it from the organisation (true) or a person or the coordinator set it (false).
    #[serde(default)]
    pub derived: bool,
}

impl Structure {
    /// Whether nobody is in it.
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }

    /// The member for an agent.
    pub fn member(&self, agent: &AgentSlug) -> Option<&Member> {
        self.members.iter().find(|m| &m.agent == agent)
    }

    /// Check it: sizes, no repeats, everybody reports to a member and no chain loops. `allowed` is the agents a person allows, when
    /// there is such a list (the agents of an envelope); a member outside it is refused.
    pub fn validate(&self, allowed: Option<&BTreeSet<AgentSlug>>) -> Result<()> {
        if self.members.len() > MAX_STRUCTURE_MEMBERS {
            return Err(invalid(format!("A structure has {MAX_STRUCTURE_MEMBERS} members at most.")));
        }
        let mut seen = BTreeSet::new();
        for m in &self.members {
            if !seen.insert(&m.agent) {
                return Err(invalid(format!("{} is in the structure twice.", m.agent)));
            }
            if let Some(allowed) = allowed
                && !allowed.contains(&m.agent)
            {
                return Err(invalid(format!("{} is not one of the agents that are allowed here.", m.agent)));
            }
            if m.responsibility.chars().count() > MAX_RESPONSIBILITY {
                return Err(invalid(format!("A responsibility has {MAX_RESPONSIBILITY} characters at most.")));
            }
            if m.reports_to.as_ref() == Some(&m.agent) {
                return Err(invalid(format!("{} cannot report to itself.", m.agent)));
            }
        }
        let by: BTreeMap<&AgentSlug, &Member> = self.members.iter().map(|m| (&m.agent, m)).collect();
        for m in &self.members {
            if let Some(boss) = &m.reports_to
                && !by.contains_key(boss)
            {
                return Err(invalid(format!("{} reports to {boss}, who is not in the structure.", m.agent)));
            }
            let mut at = m;
            let mut steps = 0;
            while let Some(next) = at.reports_to.as_ref().and_then(|b| by.get(b)) {
                steps += 1;
                if next.agent == m.agent || steps > self.members.len() {
                    return Err(invalid(format!("{} would answer to itself.", m.agent)));
                }
                at = next;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slug(s: &str) -> AgentSlug {
        AgentSlug::new(s).unwrap()
    }

    fn member(agent: &str, boss: Option<&str>) -> Member {
        Member {
            agent: slug(agent),
            rank: Rank::Specialist,
            reports_to: boss.map(slug),
            class: None,
            responsibility: String::new(),
        }
    }

    #[test]
    fn a_rank_starts_from_a_class_and_the_classes_are_ordered() {
        assert_eq!(Rank::Strategic.class(), ModelClass::Advanced);
        assert_eq!(Rank::Specialist.class(), ModelClass::Standard);
        assert_eq!(Rank::Operational.class(), ModelClass::Economy);
        assert!(ModelClass::Economy < ModelClass::Standard && ModelClass::Standard < ModelClass::Advanced);
        assert_eq!(ModelClass::Economy.up(), Some(ModelClass::Standard));
        assert_eq!(ModelClass::Advanced.up(), None);
        assert_eq!(ModelClass::Economy.down(), None);
    }

    #[test]
    fn a_tier_maps_to_a_class_and_an_unknown_tier_is_standard() {
        assert_eq!(ModelClass::of_tier(Some(1)), ModelClass::Economy);
        assert_eq!(ModelClass::of_tier(Some(2)), ModelClass::Economy);
        assert_eq!(ModelClass::of_tier(Some(3)), ModelClass::Standard);
        assert_eq!(ModelClass::of_tier(Some(4)), ModelClass::Advanced);
        assert_eq!(ModelClass::of_tier(Some(5)), ModelClass::Advanced);
        assert_eq!(ModelClass::of_tier(None), ModelClass::Standard);
        assert_eq!(ModelClass::of_tier(Some(0)), ModelClass::Standard);
    }

    #[test]
    fn words_round_trip_and_unknown_words_are_refused() {
        for r in Rank::ALL {
            assert_eq!(r.as_str().parse::<Rank>().unwrap(), r);
        }
        for c in ModelClass::ALL {
            assert_eq!(c.as_str().parse::<ModelClass>().unwrap(), c);
        }
        for k in ActivityKind::ALL {
            assert_eq!(k.as_str().parse::<ActivityKind>().unwrap(), k);
        }
        assert!("boss".parse::<Rank>().is_err());
        assert!("huge".parse::<ModelClass>().is_err());
        assert!("dance".parse::<ActivityKind>().is_err());
    }

    #[test]
    fn a_profile_takes_only_the_words_it_knows() {
        let p: ActivityProfile = serde_json::from_str(r#"{"kind":"code","complexity":"high"}"#).unwrap();
        assert_eq!((p.kind, p.complexity, p.risk), (ActivityKind::Code, Degree::High, Degree::Medium));
        assert!(serde_json::from_str::<ActivityProfile>(r#"{"kind":"rm -rf"}"#).is_err());
        assert!(serde_json::from_str::<ActivityProfile>(r#"{"complexity":"enormous"}"#).is_err());
    }

    #[test]
    fn the_default_policy_is_left_out_of_records_and_is_valid() {
        let p = AllocationPolicy::default();
        assert!(p.is_default());
        p.validate().unwrap();
        let again: AllocationPolicy = serde_json::from_str("{}").unwrap();
        assert!(again.is_default());
    }

    #[test]
    fn a_policy_refuses_a_cap_of_nothing_too_many_tries_and_bad_models() {
        let mut p = AllocationPolicy { advanced_weekly_cap_micros: Some(0), ..AllocationPolicy::default() };
        assert!(p.validate().is_err());
        p = AllocationPolicy { max_escalations: MAX_ESCALATIONS + 1, ..AllocationPolicy::default() };
        assert!(p.validate().is_err());
        p = AllocationPolicy::default();
        p.class_models.insert(ModelClass::Economy, vec!["has space".into()]);
        assert!(p.validate().is_err());
        p.class_models.insert(ModelClass::Economy, vec!["a/b".into(); MAX_CLASS_MODELS + 1]);
        assert!(p.validate().is_err());
        p.class_models.insert(ModelClass::Economy, vec!["anthropic/claude-haiku-5-5".into()]);
        p.validate().unwrap();
    }

    #[test]
    fn a_selector_is_checked_against_the_patterns_when_the_text_says_what_it_is() {
        let only = vec!["anthropic/*".to_string()];
        assert_eq!(selector_allowed(&only, "anthropic/claude-haiku-5-5"), Some(true));
        assert_eq!(selector_allowed(&only, "anthropic/claude-haiku-5-5#high"), Some(true));
        assert_eq!(selector_allowed(&only, "openai/gpt-x"), Some(false));
        assert_eq!(selector_allowed(&only, "route:reliable"), None);
        assert_eq!(selector_allowed(&only, "fast"), None);
        assert_eq!(selector_allowed(&[], "openai/gpt-x"), Some(true));
    }

    #[test]
    fn a_structure_needs_members_that_report_inside_it_without_loops() {
        let ok = Structure { members: vec![member("lead", None), member("dev", Some("lead"))], derived: false };
        ok.validate(None).unwrap();
        let outside = Structure { members: vec![member("dev", Some("ghost"))], derived: false };
        assert!(outside.validate(None).is_err());
        let loops = Structure { members: vec![member("a", Some("b")), member("b", Some("a"))], derived: false };
        assert!(loops.validate(None).is_err());
        let twice = Structure { members: vec![member("a", None), member("a", None)], derived: false };
        assert!(twice.validate(None).is_err());
        let myself = Structure { members: vec![member("a", Some("a"))], derived: false };
        assert!(myself.validate(None).is_err());
    }

    #[test]
    fn a_structure_can_only_name_agents_that_are_allowed() {
        let s = Structure { members: vec![member("lead", None), member("dev", Some("lead"))], derived: false };
        let allowed: BTreeSet<AgentSlug> = [slug("lead")].into_iter().collect();
        assert!(s.validate(Some(&allowed)).is_err());
        let both: BTreeSet<AgentSlug> = [slug("lead"), slug("dev")].into_iter().collect();
        s.validate(Some(&both)).unwrap();
    }

    #[test]
    fn a_structure_has_a_size_limit_and_refuses_unknown_fields() {
        let many = Structure {
            members: (0..=MAX_STRUCTURE_MEMBERS).map(|i| member(&format!("agent-{i}"), None)).collect(),
            derived: false,
        };
        assert!(many.validate(None).is_err());
        assert!(serde_json::from_str::<Structure>(r#"{"members":[],"grants":["tool:*"]}"#).is_err());
    }
}
