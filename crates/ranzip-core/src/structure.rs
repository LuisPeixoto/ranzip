//! The structure of a piece of work: who of the agents its envelope names has which rank, which class of model, who reports to whom and
//! what each is responsible for (ADR-0097).
//!
//! It is kept with the work, never inside the envelope: it changes how a model is chosen, not what anyone may do, so the hash a person
//! approved does not move with it. When a person gave none, one is derived from the organisation. The coordinator of the work may
//! reorganise it among the agents the envelope already names, and nothing else.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::Serialize;

use crate::allocation::{ModelClass, Structure};
use crate::ids::TenantId;
use crate::work::{Activity, ActivityStatus};

/// An agent that has this many activities that are not done is overloaded.
pub const OVERLOADED_AT: usize = 4;

/// A thing the balance of a structure shows.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(tag = "code", rename_all = "snake_case")]
pub enum Balance {
    /// An agent has many activities that are not done.
    Overloaded {
        /// Who.
        agent: String,
        /// How many.
        open: usize,
    },
    /// An agent has nothing to do while another has too much.
    Idle {
        /// Who.
        agent: String,
    },
    /// An activity that is not done has no owner.
    Unowned {
        /// Its number.
        activity: u32,
    },
    /// An activity is owned by somebody who is not in the structure.
    NotAMember {
        /// Its number.
        activity: u32,
        /// The owner.
        agent: String,
    },
}

impl Structure {
    /// The class of models this agent works with in this structure, when it is in it: its own or its rank's.
    pub fn class_of(&self, agent: &str) -> Option<ModelClass> {
        self.members.iter().find(|m| m.agent.as_str() == agent).map(|m| m.class.unwrap_or_else(|| m.rank.class()))
    }

    /// Whether anybody reports to this agent.
    pub fn has_reports(&self, agent: &str) -> bool {
        self.members.iter().any(|m| m.reports_to.as_ref().is_some_and(|b| b.as_str() == agent))
    }

    /// The classes of the members as a line the runtime carries down with a run: `agent=class,agent=class`.
    pub fn encode_classes(&self) -> String {
        self.members
            .iter()
            .map(|m| format!("{}={}", m.agent, m.class.unwrap_or_else(|| m.rank.class()).as_str()))
            .collect::<Vec<_>>()
            .join(",")
    }

    /// What `encode_classes` made. A pair that is not one is left out.
    pub fn decode_classes(line: &str) -> BTreeMap<String, ModelClass> {
        line.split(',')
            .filter_map(|pair| {
                let (agent, class) = pair.split_once('=')?;
                Some((agent.trim().to_string(), class.trim().parse().ok()?))
            })
            .collect()
    }

    /// What the balance of the work shows: who has too much, who nothing, and what nobody has.
    pub fn balance(&self, activities: &[Activity]) -> Vec<Balance> {
        let open = |a: &&Activity| !matches!(a.status, ActivityStatus::Done | ActivityStatus::Failed);
        let mut load: BTreeMap<&str, usize> = self.members.iter().map(|m| (m.agent.as_str(), 0)).collect();
        let mut found = Vec::new();
        for activity in activities.iter().filter(open) {
            match activity.owner.as_deref() {
                None => found.push(Balance::Unowned { activity: activity.id }),
                Some(owner) => match load.get_mut(owner) {
                    Some(count) => *count += 1,
                    None => found.push(Balance::NotAMember { activity: activity.id, agent: owner.to_string() }),
                },
            }
        }
        let overloaded = load.values().any(|n| *n >= OVERLOADED_AT);
        for (agent, open) in &load {
            if *open >= OVERLOADED_AT {
                found.push(Balance::Overloaded { agent: (*agent).to_string(), open: *open });
            } else if *open == 0 && overloaded {
                found.push(Balance::Idle { agent: (*agent).to_string() });
            }
        }
        found
    }
}

/// Where the structure of a piece of work comes from when a person gave none: the organisation. Implemented by the workforce; the work
/// crate only asks.
#[async_trait]
pub trait Organisation: Send + Sync {
    /// The structure for these agents, with the ranks, classes, reporting lines and roles the organisation has for them, and a specialist
    /// for an agent it does not know. A line of reporting is kept only when both agents are among those asked about. It is marked as
    /// derived.
    async fn structure(&self, tenant: &TenantId, agents: &[String]) -> Structure;
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::agent::AgentSlug;
    use crate::allocation::{Member, Rank};

    fn member(agent: &str, rank: Rank, class: Option<ModelClass>, boss: Option<&str>) -> Member {
        Member {
            agent: AgentSlug::new(agent).unwrap(),
            rank,
            reports_to: boss.map(|b| AgentSlug::new(b).unwrap()),
            class,
            responsibility: String::new(),
        }
    }

    fn activity(id: u32, owner: Option<&str>, status: ActivityStatus) -> Activity {
        Activity {
            id,
            title: format!("a{id}"),
            owner: owner.map(str::to_string),
            status,
            depends_on: vec![],
            note: None,
        }
    }

    #[test]
    fn the_class_of_a_member_is_its_own_or_its_ranks_and_travels_as_a_line() {
        let s = Structure {
            members: vec![
                member("lead", Rank::Strategic, None, None),
                member("dev", Rank::Specialist, Some(ModelClass::Economy), Some("lead")),
            ],
            derived: false,
        };
        assert_eq!(s.class_of("lead"), Some(ModelClass::Advanced));
        assert_eq!(s.class_of("dev"), Some(ModelClass::Economy));
        assert_eq!(s.class_of("other"), None);
        assert!(s.has_reports("lead") && !s.has_reports("dev"));
        let line = s.encode_classes();
        assert_eq!(line, "lead=advanced,dev=economy");
        assert_eq!(Structure::decode_classes(&line).get("dev"), Some(&ModelClass::Economy));
        // Whatever else arrives in that place is read for the pairs it holds and nothing more.
        let odd = Structure::decode_classes("dev=huge,=,lead=standard,junk");
        assert_eq!(odd.len(), 1);
        assert_eq!(odd.get("lead"), Some(&ModelClass::Standard));
    }

    #[test]
    fn the_balance_shows_who_has_too_much_who_nothing_and_what_nobody_has() {
        let s = Structure {
            members: vec![member("dev", Rank::Specialist, None, None), member("qa", Rank::Operational, None, None)],
            derived: false,
        };
        assert!(s.balance(&[]).is_empty());
        let mut work: Vec<Activity> = (1..=4).map(|i| activity(i, Some("dev"), ActivityStatus::Doing)).collect();
        work.push(activity(5, None, ActivityStatus::Todo));
        work.push(activity(6, Some("ghost"), ActivityStatus::Todo));
        work.push(activity(7, Some("dev"), ActivityStatus::Done));
        let found = s.balance(&work);
        assert!(found.contains(&Balance::Overloaded { agent: "dev".into(), open: 4 }), "{found:?}");
        assert!(found.contains(&Balance::Idle { agent: "qa".into() }));
        assert!(found.contains(&Balance::Unowned { activity: 5 }));
        assert!(found.contains(&Balance::NotAMember { activity: 6, agent: "ghost".into() }));
        // Done and failed activities weigh nothing.
        assert_eq!(found.iter().filter(|b| matches!(b, Balance::Overloaded { .. })).count(), 1);
    }
}
