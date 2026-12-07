//! What an agent learns on its own from its runs (ADR-0085): the choice a person makes for each agent, the changes a learning
//! pass asks for, and the record of what each pass did and cost.

use serde::{Deserialize, Serialize};

use crate::ids::{AgentId, ExecutionId, MemoryId, TenantId};
use crate::memory::MemoryKind;
use crate::time::Timestamp;

/// The most memories one run adds or corrects.
pub const MAX_PER_RUN: usize = 5;
/// The most memories an agent learns in a day.
pub const MAX_PER_DAY: u64 = 50;
/// The most learned memories an agent keeps in force.
pub const MAX_LEARNED: u64 = 300;
/// The most learned memories of an agent that wait for a person.
pub const MAX_WAITING: u64 = 100;
/// The most characters of the person's message kept as the place a memory came from.
pub const MAX_QUOTE: usize = 200;

/// The label of a run a person asked for in their own words: the chat, New run and the command line. Only the prompt of such a
/// run counts as the person speaking; everything else that starts runs may carry text from outside.
pub const PERSON_LABEL: &str = "ranzip.person";

/// How an agent that learns keeps what it learned. An agent that does not learn has no [`Learning`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LearningMode {
    /// Everything waits for a person.
    Suggest,
    /// What comes from the person's own words is saved; what may come from outside waits for a person.
    Automatic,
}

impl LearningMode {
    /// The name stored and shown.
    pub fn as_str(self) -> &'static str {
        match self {
            LearningMode::Suggest => "suggest",
            LearningMode::Automatic => "automatic",
        }
    }

    /// Read a stored name.
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "suggest" => Some(LearningMode::Suggest),
            "automatic" => Some(LearningMode::Automatic),
            _ => None,
        }
    }
}

/// That an agent learns, and with what.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Learning {
    /// What is saved without a person.
    pub mode: LearningMode,
    /// The model that learns, when it is not the run's own (a cheaper one will do). The agent must be allowed to use it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub model: Option<String>,
}

impl Learning {
    /// Learn on its own, with the model of the run.
    pub fn automatic() -> Self {
        Self { mode: LearningMode::Automatic, model: None }
    }
}

/// Something a learning pass wants kept.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearnedItem {
    /// A fact, a preference or something learned by doing.
    pub kind: MemoryKind,
    /// What it is about.
    pub subject: Option<String>,
    /// The text.
    pub content: String,
    /// The words of the person's message it comes from, when the code found them there.
    pub quote: Option<String>,
    /// Memories the agent already keeps that it is about.
    pub related: Vec<MemoryId>,
}

/// One change a learning pass asks of the agent's own memory.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LearnChange {
    /// Something new.
    Add {
        /// What.
        item: LearnedItem,
        /// A person has to look first.
        waiting: bool,
    },
    /// Something new in the place of something kept.
    Correct {
        /// What it replaces.
        target: MemoryId,
        /// What is right.
        item: LearnedItem,
        /// A person has to look first.
        waiting: bool,
    },
    /// Something kept proved true again.
    Reinforce {
        /// What.
        target: MemoryId,
    },
    /// Two things kept are about each other.
    Link {
        /// One.
        from: MemoryId,
        /// The other.
        to: MemoryId,
    },
}

/// What one pass over a finished run found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LearningPass {
    /// The run.
    pub execution_id: ExecutionId,
    /// The agent that learns.
    pub agent: AgentId,
    /// The model that was asked.
    pub model: String,
    /// What asking cost, in millionths of a dollar.
    pub cost_micros: u64,
    /// Why nothing could be learned, when the call or its answer failed.
    pub error: Option<String>,
    /// The changes asked for.
    pub changes: Vec<LearnChange>,
}

/// The record of a pass: what it did and what it cost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LearningRun {
    /// The run it learned from.
    pub execution_id: ExecutionId,
    /// The owner.
    pub tenant: TenantId,
    /// The agent.
    pub agent: AgentId,
    /// When.
    pub at: Timestamp,
    /// The model that was asked.
    pub model: String,
    /// What asking cost, in millionths of a dollar.
    pub cost_micros: u64,
    /// Memories added and in force.
    pub added: u32,
    /// Memories confirmed again.
    pub reinforced: u32,
    /// Memories replaced by a better one.
    pub corrected: u32,
    /// Changes that wait for a person.
    pub waiting: u32,
    /// Why nothing could be learned.
    pub error: Option<String>,
}
