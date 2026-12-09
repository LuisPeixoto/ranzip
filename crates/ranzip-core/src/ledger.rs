//! What was spent, by whom and on what, and how delegated tasks turned out (ADR-0099). The ledger holds numbers and ids only, never
//! text, and is written from the events the engine records, so nothing here asks a model for anything.

use std::fmt;
use std::str::FromStr;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::allocate::{ClassStat, ModelStat};
use crate::allocation::{ActivityKind, Degree, ModelClass};
use crate::error::{Error, Result};
use crate::ids::{ExecutionId, TenantId};
use crate::time::Timestamp;

/// What a report groups the spend by.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum UsageBy {
    /// The agent that made the call.
    Agent,
    /// The team the run was made for.
    Team,
    /// The project the run belongs to.
    Project,
    /// The piece of work the run belongs to.
    Work,
    /// The activity of a piece of work.
    Activity,
    /// The model that answered.
    Model,
    /// The provider that answered.
    Provider,
}

impl UsageBy {
    /// Every way to group, in the order a screen lists them.
    pub const ALL: [UsageBy; 7] = [
        UsageBy::Agent,
        UsageBy::Team,
        UsageBy::Project,
        UsageBy::Work,
        UsageBy::Activity,
        UsageBy::Model,
        UsageBy::Provider,
    ];

    /// The word a command line and a file use.
    pub fn as_str(self) -> &'static str {
        match self {
            UsageBy::Agent => "agent",
            UsageBy::Team => "team",
            UsageBy::Project => "project",
            UsageBy::Work => "work",
            UsageBy::Activity => "activity",
            UsageBy::Model => "model",
            UsageBy::Provider => "provider",
        }
    }
}

impl fmt::Display for UsageBy {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

impl FromStr for UsageBy {
    type Err = Error;
    fn from_str(s: &str) -> Result<Self> {
        let s = s.trim().to_ascii_lowercase();
        UsageBy::ALL.into_iter().find(|b| b.as_str() == s).ok_or_else(|| {
            Error::InvalidInput(format!(
                "“{s}” is not a way to group usage. Use agent, team, project, work, activity, model or provider."
            ))
        })
    }
}

/// A report of spend.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageQuery {
    /// What to group by.
    pub by: UsageBy,
    /// From when (inclusive).
    pub since: Timestamp,
    /// Until when (exclusive); now when none.
    #[serde(default)]
    pub until: Option<Timestamp>,
    /// Whether evaluation runs count. They never do in quality; here they only do when asked.
    #[serde(default)]
    pub include_eval: bool,
    /// Only this piece of work.
    #[serde(default)]
    pub work: Option<String>,
    /// Only this project.
    #[serde(default)]
    pub project: Option<String>,
    /// Only this agent.
    #[serde(default)]
    pub agent: Option<String>,
}

impl UsageQuery {
    /// Everything since `since`, grouped by `by`.
    pub fn new(by: UsageBy, since: Timestamp) -> Self {
        Self { by, since, until: None, include_eval: false, work: None, project: None, agent: None }
    }
}

/// The most lines a spend report holds. A report with this many lines may have left some out, so its total is only a lower bound.
pub const MOST_USAGE_ROWS: usize = 500;

/// One line of a report.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct UsageRow {
    /// What the line is for: an agent, a model and so on. Empty becomes `(none)` on a screen.
    pub key: String,
    /// Model responses.
    pub calls: u64,
    /// Tokens sent.
    pub input_tokens: u64,
    /// Tokens produced.
    pub output_tokens: u64,
    /// Cost in millionths of a dollar.
    pub cost_micros: u64,
    /// Whether some of it was rebuilt from older records and may be short.
    #[serde(default)]
    pub approximate: bool,
}

/// What a total is taken over.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Spend {
    /// What the models chosen for the advanced class cost.
    Advanced,
    /// Everything an agent's runs cost, delegated ones included.
    Agent(String),
    /// Everything one piece of work cost.
    Work(String),
}

/// One delegated task: who was asked, with what model, and how it ended.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Assignment {
    /// The child run.
    pub child: String,
    /// The run that asked.
    pub parent: String,
    /// The agent asked.
    pub agent: String,
    /// What kind of activity the task was said to be.
    pub kind: Option<String>,
    /// How hard it was said to be.
    pub complexity: Option<String>,
    /// How risky it was said to be.
    pub risk: Option<String>,
    /// The class of the model, when allocation chose it.
    pub class: Option<String>,
    /// The model it was asked to use.
    pub model: Option<String>,
    /// Which attempt this was, from 1.
    pub attempt: u32,
    /// How it ended: the state of the run.
    pub outcome: String,
    /// What kind of failure, when it failed.
    pub failure_kind: Option<String>,
    /// The child this attempt took over from.
    pub escalated_from: Option<String>,
    /// What the attempt cost.
    pub cost_micros: u64,
    /// When it started.
    pub started_at: Timestamp,
    /// When it ended.
    pub ended_at: Option<Timestamp>,
}

/// One delegated task as the reports see it: what was asked of its first try, and what trying again cost.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskRecord {
    /// The model the first try used, when it is known.
    pub model: Option<String>,
    /// The class the model was chosen for.
    pub class: Option<ModelClass>,
    /// What kind of activity it was said to be.
    pub kind: Option<ActivityKind>,
    /// How hard it was said to be.
    pub complexity: Option<Degree>,
    /// Whether the first try was right: it finished.
    pub first_try_ok: bool,
    /// How many times it was tried again on a stronger class.
    pub escalations: u32,
    /// What the first try cost, in millionths of a dollar.
    pub cost_micros: u64,
    /// What the tries after it cost.
    pub extra_micros: u64,
    /// When it began.
    pub started_at: Timestamp,
}

impl TaskRecord {
    /// What the whole task cost.
    pub fn total_micros(&self) -> u64 {
        self.cost_micros.saturating_add(self.extra_micros)
    }
}

/// Reads of the ledger. Every call carries the tenant; nothing crosses tenants.
#[async_trait]
pub trait LedgerStore: Send + Sync {
    /// Spend grouped as asked, dearest first.
    async fn usage(&self, tenant: &TenantId, query: &UsageQuery) -> Result<Vec<UsageRow>>;
    /// What `scope` cost since `since`, in millionths of a dollar.
    async fn spent(&self, tenant: &TenantId, scope: &Spend, since: Timestamp) -> Result<u64>;
    /// How each class did on each kind and complexity of task since `since`: tasks that ended, and how many were right the first time.
    /// Evaluation runs and cancelled ones are left out.
    async fn class_stats(&self, tenant: &TenantId, since: Timestamp) -> Result<Vec<ClassStat>>;
    /// The same for each model, by kind.
    async fn model_stats(&self, tenant: &TenantId, since: Timestamp) -> Result<Vec<ModelStat>>;
    /// The tasks delegated in the tree of `root`, in the order they began.
    async fn assignments(&self, tenant: &TenantId, root: ExecutionId) -> Result<Vec<Assignment>>;
    /// The most recent tasks that ended in a way that says something about the model, newest first, at most `limit`: what the first
    /// try used and did, and how often and at what cost it was tried again. Evaluation runs and cancelled ones are left out.
    async fn tasks(&self, tenant: &TenantId, since: Timestamp, limit: usize) -> Result<Vec<TaskRecord>>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ways_to_group_are_words_and_come_back() {
        for by in UsageBy::ALL {
            assert_eq!(by.as_str().parse::<UsageBy>().unwrap(), by);
        }
        assert!(" Model ".parse::<UsageBy>().is_ok());
        assert!("everything".parse::<UsageBy>().unwrap_err().to_string().contains("not a way to group"));
    }
}
