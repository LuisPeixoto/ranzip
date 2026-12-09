//! The structure of a piece of work: who of the agents its envelope names has which rank, which class of model, who reports to whom and
//! what each is responsible for (ADR-0097).
//!
//! It is kept with the work, never inside the envelope: it changes how a model is chosen, not what anyone may do, so the hash a person
//! approved does not move with it. When a person gave none, one is derived from the organisation. The coordinator of the work may
//! reorganise it among the agents the envelope already names, and nothing else.

use std::collections::BTreeMap;

use async_trait::async_trait;
use serde::Serialize;

use crate::allocation::{ModelClass, Rank, Structure};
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

/// What the line a run carries says of one member of the structure of a piece of work.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemberLine {
    /// Its rank in this work.
    pub rank: Rank,
    /// The class somebody set for it, when somebody did.
    pub class: Option<ModelClass>,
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

    /// The ranks, and the classes a person or the coordinator set, as a line the runtime carries down with a run:
    /// `agent=rank` or `agent=rank/class`. A class that nobody set is not in it: the planner works it out from the rank, the task and
    /// what the worker behind the agent has, so a rank alone never makes every task of an agent use the best models.
    pub fn encode_lines(&self) -> String {
        self.members
            .iter()
            .map(|m| match m.class {
                Some(class) => format!("{}={}/{}", m.agent, m.rank.as_str(), class.as_str()),
                None => format!("{}={}", m.agent, m.rank.as_str()),
            })
            .collect::<Vec<_>>()
            .join(",")
    }

    /// What `encode_lines` made. A pair that is not one is left out.
    pub fn decode_lines(line: &str) -> BTreeMap<String, MemberLine> {
        line.split(',')
            .filter_map(|pair| {
                let (agent, rest) = pair.split_once('=')?;
                let (rank, class) = match rest.split_once('/') {
                    Some((rank, class)) => (rank, Some(class.trim().parse::<ModelClass>().ok()?)),
                    None => (rest, None),
                };
                let agent = agent.trim();
                let rank = rank.trim().parse().ok()?;
                (!agent.is_empty()).then(|| (agent.to_string(), MemberLine { rank, class }))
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
    /// derived. None when the organisation cannot be read: a snapshot of nothing is worse than none.
    async fn structure(&self, tenant: &TenantId, agents: &[String]) -> Option<Structure>;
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
        let line = s.encode_lines();
        assert_eq!(line, "lead=strategic,dev=specialist/economy");
        let back = Structure::decode_lines(&line);
        assert_eq!(back.get("dev"), Some(&MemberLine { rank: Rank::Specialist, class: Some(ModelClass::Economy) }));
        // A rank with no class set says so, so that it is no class at all.
        assert_eq!(back.get("lead"), Some(&MemberLine { rank: Rank::Strategic, class: None }));
        // Whatever else arrives in that place is read for the pairs it holds and nothing more.
        let odd = Structure::decode_lines("dev=specialist/huge,=,lead=standard,junk,qa=operational/economy");
        assert_eq!(odd.len(), 1, "{odd:?}");
        assert!(odd.contains_key("qa"));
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
