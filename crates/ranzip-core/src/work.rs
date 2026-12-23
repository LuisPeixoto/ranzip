//! A piece of work (ADR-0092): a goal a person handed over, done in rounds by a team of agents inside an envelope they approved.
//!
//! The record is what lasts: the goal and how to tell it was met, the envelope (frozen, with its hash, who approved it and when), the
//! copy of the repository the work happens in, the rounds that were run and what each cost, the activities and who has them, the
//! questions waiting for a person, the problems found, the deliverable with the proof behind it, and a journal. A round is one run of
//! the coordinator; the work goes on from one round to the next, and picks up again days later from this record.
//!
//! Everything here is plain data and pure rules. What starts a round, follows it, checks a deliverable against the commands that really
//! ran, and talks to git lives in `ranzip-work`.

use std::collections::{BTreeMap, BTreeSet};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::approval::canonical_hash;
use crate::design::{
    BuildProposal, DesignBrief, MAX_REVIEWED_FILES, MAX_REVISION, MAX_REVISIONS, MEETS_THE_REQUIREMENTS, Review,
    Revision, WorkStage, allowed_before_building,
};
use crate::envelope::Envelope;
use crate::error::{Error, Result};
use crate::ids::{ConversationId, ExecutionId, PlanId, TenantId, WorkId};
use crate::time::Timestamp;

/// The most activities a piece of work lists.
pub const MAX_ACTIVITIES: usize = 100;
/// The most questions a piece of work asks.
pub const MAX_DECISIONS: usize = 100;
/// The most problems it keeps.
pub const MAX_PROBLEMS: usize = 100;
/// The most decisions of the coordinator a work keeps; the oldest go first.
pub const MAX_JUDGEMENTS: usize = 500;
/// The most times its envelope is changed.
pub const MAX_EXTENSIONS: usize = 50;
/// The most success criteria.
pub const MAX_CRITERIA: usize = 20;
/// The most proof a deliverable carries.
pub const MAX_EVIDENCE: usize = 50;
/// The longest title, in characters.
pub const MAX_TITLE: usize = 200;
/// The longest goal, in characters.
pub const MAX_GOAL: usize = 8000;
/// The longest criterion, question, answer, problem or note, in characters.
pub const MAX_TEXT: usize = 2000;
/// The longest summary of a round or a deliverable, in characters.
pub const MAX_SUMMARY: usize = 8000;
/// The most options a question offers.
pub const MAX_OPTIONS: usize = 8;
/// The most entries of the journal kept for a piece of work.
pub const MAX_EVENTS: u64 = 5000;

/// What kind of job it is. It chooses the shape of the team, the proof asked of a deliverable and the commands suggested.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkKind {
    /// Changing code in a repository: understanding, implementing, testing, reviewing.
    Software,
    /// Finding out: searching, reading, comparing, reporting.
    Research,
    /// Setting up or running a process of its own.
    Automation,
    /// Anything else.
    Other,
}

impl WorkKind {
    /// The name stored and used on the command line.
    pub fn as_str(&self) -> &'static str {
        match self {
            WorkKind::Software => "software",
            WorkKind::Research => "research",
            WorkKind::Automation => "automation",
            WorkKind::Other => "other",
        }
    }

    /// Whether this kind of work can be handed over inside the envelope. Software is handed over only with a check that passed (the
    /// tests, the build), so an envelope that runs no command would do the work and then wait for ever: it is refused before anyone
    /// approves it.
    pub fn fits(&self, envelope: &Envelope) -> std::result::Result<(), String> {
        // Fetching and installing run no check of the work; the copy is where the tests and the build run.
        let runs =
            |a: &String| a.starts_with("exec:") && !a.starts_with("exec:fetch") && !a.starts_with("exec:install");
        if *self == WorkKind::Software && !envelope.access.iter().any(runs) {
            return Err(
                "Software is handed over only with a check that passed, and this envelope runs no command: give it \
exec:workspace for the tests or the build, or make the work's kind other."
                    .into(),
            );
        }
        Ok(())
    }

    /// Read a name.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "software" => WorkKind::Software,
            "research" => WorkKind::Research,
            "automation" => WorkKind::Automation,
            "other" => WorkKind::Other,
            _ => return None,
        })
    }
}

/// Where a piece of work stands.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkStatus {
    /// Approved, and no round has run yet.
    Planned,
    /// A round is running, or the next one is about to.
    Running,
    /// Something needs a person: a question, more budget, a check.
    WaitingYou,
    /// A person stopped it for now.
    Paused,
    /// The goal was met and delivered.
    Done,
    /// It could not go on, and why is in the record.
    Failed,
    /// A person ended it.
    Stopped,
}

impl WorkStatus {
    /// The name stored.
    pub fn as_str(&self) -> &'static str {
        match self {
            WorkStatus::Planned => "planned",
            WorkStatus::Running => "running",
            WorkStatus::WaitingYou => "waiting_you",
            WorkStatus::Paused => "paused",
            WorkStatus::Done => "done",
            WorkStatus::Failed => "failed",
            WorkStatus::Stopped => "stopped",
        }
    }

    /// Read a name.
    pub fn parse(text: &str) -> Option<Self> {
        Some(match text {
            "planned" => WorkStatus::Planned,
            "running" => WorkStatus::Running,
            "waiting_you" => WorkStatus::WaitingYou,
            "paused" => WorkStatus::Paused,
            "done" => WorkStatus::Done,
            "failed" => WorkStatus::Failed,
            "stopped" => WorkStatus::Stopped,
            _ => return None,
        })
    }

    /// Whether a move from this status to `to` is one that can happen. A piece of work that ended can be continued later while its
    /// envelope has what it needs: "continue where we left off".
    pub fn may_become(&self, to: WorkStatus) -> bool {
        use WorkStatus::*;
        matches!(
            (self, to),
            (Planned, Running | Stopped)
                | (Running, Running | WaitingYou | Paused | Done | Failed | Stopped)
                | (WaitingYou, Running | Paused | Failed | Stopped)
                | (Paused, Running | Stopped)
                | (Done | Failed | Stopped, Running)
        )
    }
}

/// What a round came to.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RoundState {
    /// The coordinator is working.
    Running,
    /// It ended.
    Done,
    /// It failed.
    Failed,
    /// It was cancelled.
    Cancelled,
}

/// One run of the coordinator.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Round {
    /// Its number, from 1.
    pub number: u32,
    /// The run that did it, once there is one.
    pub execution: Option<ExecutionId>,
    /// When it started.
    pub started_at: Timestamp,
    /// When it ended.
    pub finished_at: Option<Timestamp>,
    /// Where it stands.
    pub state: RoundState,
    /// What it cost, in millionths of the currency unit.
    pub cost_micros: u64,
    /// How long the agents worked, in milliseconds.
    pub active_ms: u64,
    /// What the coordinator said it did, when it ended.
    pub summary: Option<String>,
    /// Why it failed, when it did.
    pub failure: Option<String>,
    /// The round changed something: files of the copy, or what the work lists as done. Rounds that change nothing, two in a row, stop
    /// the work and ask a person.
    #[serde(default)]
    pub progress: bool,
}

/// What an activity of the work is doing.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ActivityStatus {
    /// Not started.
    Todo,
    /// Someone is on it.
    Doing,
    /// It cannot go on until something else happens.
    Blocked,
    /// Finished.
    Done,
    /// It failed.
    Failed,
}

/// One part of the work, with its owner and what it waits for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Activity {
    /// Its number in the list, from 1.
    pub id: u32,
    /// What it is.
    pub title: String,
    /// The agent that has it.
    pub owner: Option<String>,
    /// Where it stands.
    pub status: ActivityStatus,
    /// The activities that must be done first.
    pub depends_on: Vec<u32>,
    /// A line about it.
    pub note: Option<String>,
}

/// A question the work needs a person to answer. It is bound to its own hash, so an answer to another question, or to this one as it
/// was before it changed, is refused.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Decision {
    /// Its number, from 1.
    pub id: u32,
    /// The round that asked.
    pub round: u32,
    /// What is asked.
    pub question: String,
    /// The answers offered. Empty means any text.
    pub options: Vec<String>,
    /// The hash an answer must carry.
    pub hash: String,
    /// When it was asked.
    pub asked_at: Timestamp,
    /// The answer, once a person gave it.
    pub answer: Option<String>,
    /// Who answered.
    pub answered_by: Option<String>,
    /// When.
    pub answered_at: Option<Timestamp>,
}

/// A command that really ran, as proof of something. It comes from the record of the run, never from what a model wrote.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Evidence {
    /// The tool call that ran it.
    pub call_id: String,
    /// The program and its arguments.
    pub command: Vec<String>,
    /// How it ended.
    pub exit_code: i32,
    /// When it ran.
    pub at: Timestamp,
}

/// What the work hands over.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkDeliverable {
    /// What was done, for a person.
    pub summary: String,
    /// The commands that ran and how they ended, checked against the record of the runs.
    pub evidence: Vec<Evidence>,
    /// The commit the work's branch is at.
    pub tip: Option<String>,
    /// Files changed since the start.
    pub files_changed: u32,
    /// Lines added.
    pub added: u64,
    /// Lines removed.
    pub removed: u64,
    /// When it was handed over.
    pub at: Timestamp,
    /// When the branch was put in the person's repository, if it was.
    pub delivered_at: Option<Timestamp>,
}

/// Where the work happens.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Workspace {
    /// The person's repository the copy was made from.
    pub repository: String,
    /// The copy's folder.
    pub copy: String,
    /// The branch of the work.
    pub branch: String,
    /// The commit the copy started from.
    pub base: String,
    /// The repository had changes that were not committed, which are not in the copy.
    pub dirty: bool,
}

/// How much a problem matters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The work cannot be trusted or used until it is fixed.
    Critical,
    /// A requirement is not met or a flaw is likely to hurt.
    High,
    /// Something is wrong that has a way around it.
    #[default]
    Medium,
    /// A rough edge.
    Low,
}

impl Severity {
    /// The word used in records and tools.
    pub fn as_str(self) -> &'static str {
        match self {
            Severity::Critical => "critical",
            Severity::High => "high",
            Severity::Medium => "medium",
            Severity::Low => "low",
        }
    }
}

impl std::str::FromStr for Severity {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match text {
            "critical" => Ok(Severity::Critical),
            "high" => Ok(Severity::High),
            "medium" => Ok(Severity::Medium),
            "low" => Ok(Severity::Low),
            other => invalid(format!("“{other}” is not a severity: critical, high, medium or low.")),
        }
    }
}

/// Where a problem stands.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ProblemStatus {
    /// Found, nobody on it yet.
    #[default]
    Open,
    /// Someone is looking for the cause or the fix.
    Investigating,
    /// A fix was made, not yet proved.
    Fixed,
    /// A command that ran afterwards, and passed, proves the fix.
    Verified,
    /// Left as it is on purpose, with the reason in the cause or the fix.
    WontFix,
}

impl ProblemStatus {
    /// The word used in records and tools.
    pub fn as_str(self) -> &'static str {
        match self {
            ProblemStatus::Open => "open",
            ProblemStatus::Investigating => "investigating",
            ProblemStatus::Fixed => "fixed",
            ProblemStatus::Verified => "verified",
            ProblemStatus::WontFix => "wont_fix",
        }
    }

    /// True when nothing more is to be done about it.
    pub fn is_closed(self) -> bool {
        matches!(self, ProblemStatus::Verified | ProblemStatus::WontFix)
    }
}

impl std::str::FromStr for ProblemStatus {
    type Err = Error;

    fn from_str(text: &str) -> Result<Self> {
        match text {
            "open" => Ok(ProblemStatus::Open),
            "investigating" => Ok(ProblemStatus::Investigating),
            "fixed" => Ok(ProblemStatus::Fixed),
            "verified" => Ok(ProblemStatus::Verified),
            "wont_fix" => Ok(ProblemStatus::WontFix),
            other => invalid(format!("“{other}” is not a status: open, investigating, fixed, verified or wont_fix.")),
        }
    }
}

/// A problem the work found, with its life: who has it, why it happened, what fixed it and the command that proved the fix.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Problem {
    /// Its number in this work, from 1. Zero for a problem the platform noted before problems had numbers.
    #[serde(default)]
    pub id: u32,
    /// The round it was found in.
    pub round: u32,
    /// What it is.
    pub text: String,
    /// When.
    pub at: Timestamp,
    /// How much it matters.
    #[serde(default)]
    pub severity: Severity,
    /// The agent that has it.
    #[serde(default)]
    pub owner: Option<String>,
    /// Where it stands.
    #[serde(default)]
    pub status: ProblemStatus,
    /// Why it happened.
    #[serde(default)]
    pub cause: Option<String>,
    /// What was done about it.
    #[serde(default)]
    pub fix: Option<String>,
    /// When the fix was said. A command that ran before it proves nothing about it.
    #[serde(default)]
    pub fixed_at: Option<Timestamp>,
    /// The command that ran afterwards, read from the record of the run and never from what a model said.
    #[serde(default)]
    pub retest: Option<Evidence>,
    /// Reported from outside the work, by a person or a check they made: the team works on it, but does not set it aside or call it
    /// less serious.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub outside: bool,
    /// The person who left it as it is, and why. Only [`Work::set_problem_aside`] writes it, so no agent's words stand for a person's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub set_aside: Option<SetAside>,
}

/// A person's decision to leave a problem as it is.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SetAside {
    /// Who decided: a person, never an agent.
    pub by: String,
    /// The reason they gave.
    pub reason: String,
    /// When.
    pub at: Timestamp,
}

/// What is said when a problem is recorded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NewProblem {
    /// What it is.
    pub text: String,
    /// How much it matters.
    pub severity: Severity,
    /// The agent that has it.
    pub owner: Option<String>,
    /// Why it happened, when known.
    pub cause: Option<String>,
}

/// A change to a problem. What is left out stays as it was.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ProblemChange {
    /// Which problem.
    pub id: u32,
    /// Its new state.
    pub status: Option<ProblemStatus>,
    /// A new severity.
    pub severity: Option<Severity>,
    /// A new owner.
    pub owner: Option<String>,
    /// Why it happened.
    pub cause: Option<String>,
    /// What was done.
    pub fix: Option<String>,
    /// The proof read from the record of a run.
    pub retest: Option<Evidence>,
}

/// A change to the envelope after it was first approved.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Extension {
    /// When.
    pub at: Timestamp,
    /// Who approved it.
    pub by: String,
    /// The hash of the envelope before.
    pub from: String,
    /// The hash of the envelope after.
    pub to: String,
}

/// One piece of work.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Work {
    /// Its identity.
    pub id: WorkId,
    /// The owner.
    pub tenant: TenantId,
    /// A short name.
    pub title: String,
    /// What was asked for, in the person's words as the assistant understood them.
    pub goal: String,
    /// How to tell it was met.
    pub criteria: Vec<String>,
    /// What kind of job.
    pub kind: WorkKind,
    /// The conversation it came from.
    pub conversation: Option<ConversationId>,
    /// The plan whose approval started it.
    pub plan: Option<PlanId>,
    /// Where it stands.
    pub status: WorkStatus,
    /// A line about why, when it waits or ended badly.
    pub note: Option<String>,
    /// What a person approved.
    pub envelope: Envelope,
    /// The hash of the envelope.
    pub envelope_hash: String,
    /// Who approved it.
    pub approved_by: String,
    /// When.
    pub approved_at: Timestamp,
    /// The changes of the envelope since.
    pub extensions: Vec<Extension>,
    /// The copy of the repository, when the work has one.
    pub workspace: Option<Workspace>,
    /// The rounds, in order.
    pub rounds: Vec<Round>,
    /// The parts of the work.
    pub activities: Vec<Activity>,
    /// The questions.
    pub decisions: Vec<Decision>,
    /// The problems found.
    pub problems: Vec<Problem>,
    /// What it handed over.
    pub deliverable: Option<WorkDeliverable>,
    /// The commit the last delivery put in the person's repository, until it is taken back: what a later hand-over may move on from.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub delivered: Option<String>,
    /// Who of the agents of the envelope has which rank and class in this work. Not part of the envelope: it changes which model is
    /// chosen, not what anyone may do.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub structure: Option<crate::allocation::Structure>,
    /// What the coordinator decided about calls that needed a yes, in automatic mode (ADR-0102). The newest are kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub judgements: Vec<Judgement>,
    /// What deciding them cost, all of it: it counts against the envelope like a round.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub judging_cost_micros: u64,
    /// Where it stands on the way from a request to the code (ADR-0105). A work written before stages, and every work made from
    /// `start_work`, is building.
    #[serde(default, skip_serializing_if = "WorkStage::is_building")]
    pub stage: WorkStage,
    /// What the interview found, for a work that began with requirements.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brief: Option<DesignBrief>,
    /// The envelope the build will use: proposed, and in force only once the person presses Start.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub build: Option<BuildProposal>,
    /// What the person reviews, and once started what they reviewed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub review: Option<Review>,
    /// The changes the person asked for while reviewing, oldest first.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub revisions: Vec<Revision>,
    /// How many rounds the design stages took: the envelope of the build counts only the rounds after them.
    #[serde(default, skip_serializing_if = "is_zero_rounds")]
    pub design_rounds: u32,
    /// The screens were drawn once: a change the person asks for afterwards goes back to their review without a stage of its own,
    /// and one asked before keeps the screens' stage.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub screens_drawn: bool,
    /// The architects of a work that began with requirements, decided from the size of its summary (ADR-0111). Empty for one made
    /// before there were architects, which has no architecture stage.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub architects: Vec<String>,
    /// The architecture passed its checks and nothing asked since has put it back.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub architecture_done: bool,
    /// The tasks of the build and the contracts they were written against.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub task_plan: Option<crate::architecture::TaskPlan>,
    /// The plan as it was before the last change the person asked for, so the review can say what changed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub previous_plan: Option<crate::architecture::TaskPlan>,
    /// The project whose tasks mirror the plan.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<crate::project::ProjectKey>,
    /// A change to the plan asked for after Start, while it is being planned or waits for the person.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub replan: Option<crate::architecture::PlanChange>,
    /// What proves each acceptance criterion of the approved requirements (ADR-0109). Ranzip runs them, a model never writes a result.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub proofs: Vec<crate::proof::CriterionProof>,
    /// What proves that each approved screen exists in the built system.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub screen_proofs: Vec<crate::proof::ScreenProof>,
    /// The criteria a person accepted by name because no machine can prove them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub acceptances: Vec<crate::proof::Acceptance>,
    /// The files that are not handed over unless a person accepts them: written by the running system, or holding accounts
    /// (ADR-0114).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub held_back: Vec<crate::leftover::HeldFile>,
    /// The reviews of what was built, by agents that wrote none of it (ADR-0110). Each one is about one commit.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reviews: Vec<crate::code_review::CodeReview>,
    /// When it was made.
    pub created_at: Timestamp,
    /// When it last changed.
    pub updated_at: Timestamp,
    /// Goes up with every change a repository commits.
    pub revision: u64,
}

/// What it takes to start a piece of work.
#[derive(Clone, Debug)]
pub struct NewWork {
    /// The owner.
    pub tenant: TenantId,
    /// A short name.
    pub title: String,
    /// What was asked for.
    pub goal: String,
    /// How to tell it was met.
    pub criteria: Vec<String>,
    /// What kind of job.
    pub kind: WorkKind,
    /// The conversation it came from.
    pub conversation: Option<ConversationId>,
    /// The plan whose approval started it.
    pub plan: Option<PlanId>,
    /// What the person approved.
    pub envelope: Envelope,
    /// Who approved it.
    pub approved_by: String,
}

/// What the coordinator decided about a call that needed a yes (ADR-0102).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Verdict {
    /// It may run.
    Approve,
    /// It is refused, with the reason the agent reads.
    Deny,
    /// A person decides it.
    Person,
    /// An agent above the one that asked gave the access it asked for, by rule (ADR-0103).
    Superior,
}

impl Verdict {
    /// The word for it.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Approve => "approve",
            Self::Deny => "deny",
            Self::Person => "person",
            Self::Superior => "superior",
        }
    }
}

/// One decision of the coordinator about one approval.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Judgement {
    /// The round it was made in.
    #[serde(default)]
    pub round: u32,
    /// The approval it decided.
    pub approval: String,
    /// The agent that asked, when it was an agent.
    #[serde(default)]
    pub agent: Option<String>,
    /// The tool it asked for.
    pub tool: String,
    /// What was decided.
    pub verdict: Verdict,
    /// Why.
    pub reason: String,
    /// When.
    pub at: Timestamp,
}

fn is_zero(n: &u64) -> bool {
    *n == 0
}

/// A limit of the envelope that is spent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Spent {
    /// All the money.
    Cost,
    /// All the time.
    Time,
    /// All the rounds.
    Rounds,
}

/// What is left of the envelope.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Remaining {
    /// Money, in millionths of the currency unit.
    pub cost_micros: u64,
    /// Time of work, in milliseconds.
    pub active_ms: u64,
    /// Rounds.
    pub rounds: u32,
}

/// What a round came to, as the service reports it.
#[derive(Clone, Debug)]
pub struct RoundOutcome {
    /// How it ended.
    pub state: RoundState,
    /// What it cost.
    pub cost_micros: u64,
    /// How long the agents worked.
    pub active_ms: u64,
    /// What the coordinator said.
    pub summary: Option<String>,
    /// Why it failed.
    pub failure: Option<String>,
    /// The round changed something.
    pub progress: bool,
}

pub(crate) fn invalid<T>(what: impl Into<String>) -> Result<T> {
    Err(Error::InvalidInput(what.into()))
}

/// A short word or name: not empty, at most 100 characters, no control characters.
fn word(what: &str, value: &str) -> Result<String> {
    text(what, value, 100)
}

/// A piece of text that may be left empty, meaning there is none.
fn text_of(what: &str, value: &str) -> Result<Option<String>> {
    if value.trim().is_empty() { Ok(None) } else { text(what, value, MAX_TEXT).map(Some) }
}

/// A piece of text: not empty, not too long, no control characters but a line break and a tab.
fn text(what: &str, value: &str, max: usize) -> Result<String> {
    let value = value.trim();
    if value.is_empty() {
        return invalid(format!("{what} is empty."));
    }
    if value.chars().count() > max {
        return invalid(format!("{what} is longer than {max} characters."));
    }
    if value.chars().any(|c| c.is_control() && !matches!(c, '\n' | '\t')) {
        return invalid(format!("{what} has a control character."));
    }
    // A secret never goes into the record, whoever wrote the text.
    Ok(crate::redact::redact_text(value))
}

impl Work {
    /// A new piece of work, approved and waiting for its first round.
    pub fn new(new: NewWork, now: Timestamp) -> Result<Self> {
        let title = text("The title", &new.title, MAX_TITLE)?;
        let goal = text("The goal", &new.goal, MAX_GOAL)?;
        if new.criteria.len() > MAX_CRITERIA {
            return invalid(format!("A piece of work has at most {MAX_CRITERIA} criteria."));
        }
        let criteria = new.criteria.iter().map(|c| text("A criterion", c, MAX_TEXT)).collect::<Result<Vec<_>>>()?;
        let approved_by = text("The person who approved", &new.approved_by, 100)?;
        new.envelope.validate().map_err(Error::InvalidInput)?;
        let envelope = new.envelope.normalized();
        Ok(Self {
            id: WorkId::new(),
            tenant: new.tenant,
            title,
            goal,
            criteria,
            kind: new.kind,
            conversation: new.conversation,
            plan: new.plan,
            status: WorkStatus::Planned,
            note: None,
            envelope_hash: envelope.hash(),
            envelope,
            approved_by,
            approved_at: now,
            extensions: Vec::new(),
            workspace: None,
            rounds: Vec::new(),
            activities: Vec::new(),
            decisions: Vec::new(),
            problems: Vec::new(),
            deliverable: None,
            delivered: None,
            structure: None,
            judgements: Vec::new(),
            judging_cost_micros: 0,
            stage: WorkStage::Building,
            brief: None,
            build: None,
            review: None,
            revisions: Vec::new(),
            screens_drawn: false,
            architects: Vec::new(),
            architecture_done: false,
            task_plan: None,
            previous_plan: None,
            project: None,
            replan: None,
            proofs: Vec::new(),
            screen_proofs: Vec::new(),
            acceptances: Vec::new(),
            held_back: Vec::new(),
            reviews: Vec::new(),
            design_rounds: 0,
            created_at: now,
            updated_at: now,
            revision: 0,
        })
    }

    /// What the coordinator decided about this approval, if it did.
    pub fn judgement(&self, approval: &str) -> Option<&Judgement> {
        self.judgements.iter().rev().find(|j| j.approval == approval)
    }

    /// Keep a decision of the coordinator and what it cost. The reason is cut to a length; the oldest decisions go first when full.
    pub fn record_judgement(&mut self, mut judgement: Judgement, cost_micros: u64, now: Timestamp) {
        judgement.reason = judgement.reason.chars().take(MAX_TEXT).collect();
        if self.judgements.len() >= MAX_JUDGEMENTS {
            self.judgements.remove(0);
        }
        self.judgements.push(judgement);
        self.judging_cost_micros = self.judging_cost_micros.saturating_add(cost_micros);
        self.updated_at = now;
    }

    /// Whether the envelope still hashes to what was approved: a record whose envelope was edited is not trusted.
    pub fn envelope_is_approved(&self) -> bool {
        self.envelope.hash() == self.envelope_hash
    }

    /// What has been spent so far against the envelope in force: money, time in milliseconds, and rounds. Once the build has started,
    /// the rounds of the design stages count against their own limit, not the build's.
    pub fn spent(&self) -> (u64, u64, u32) {
        let counted: Vec<&Round> = self.rounds.iter().filter(|r| r.number > self.design_rounds).collect();
        let cost = counted
            .iter()
            .map(|r| r.cost_micros)
            .fold(0u64, u64::saturating_add)
            .saturating_add(self.judging_cost_micros);
        let time = counted.iter().map(|r| r.active_ms).fold(0u64, u64::saturating_add);
        (cost, time, counted.len() as u32)
    }

    /// What the design stages cost: the money of their rounds. Zero for a work that began with the build.
    pub fn design_cost_micros(&self) -> u64 {
        let last = if self.stage.is_design() { u32::MAX } else { self.design_rounds };
        self.rounds
            .iter()
            .filter(|r| r.number <= last && self.brief.is_some())
            .map(|r| r.cost_micros)
            .fold(0, u64::saturating_add)
    }

    /// What is left of the envelope.
    pub fn remaining(&self) -> Remaining {
        let (cost, time, rounds) = self.spent();
        Remaining {
            cost_micros: self.envelope.max_cost_micros.saturating_sub(cost),
            active_ms: u64::from(self.envelope.max_active_minutes).saturating_mul(60_000).saturating_sub(time),
            rounds: self.envelope.max_rounds.saturating_sub(rounds),
        }
    }

    /// The first limit that is spent, if any: no round starts when one is.
    pub fn exhausted(&self) -> Option<Spent> {
        let left = self.remaining();
        if left.cost_micros == 0 {
            Some(Spent::Cost)
        } else if left.active_ms == 0 {
            Some(Spent::Time)
        } else if left.rounds == 0 {
            Some(Spent::Rounds)
        } else {
            None
        }
    }

    /// The round that is running, if one is.
    pub fn running_round(&self) -> Option<&Round> {
        self.rounds.iter().find(|r| r.state == RoundState::Running)
    }

    /// The questions nobody answered.
    pub fn open_decisions(&self) -> Vec<&Decision> {
        self.decisions.iter().filter(|d| d.answer.is_none()).collect()
    }

    /// Move to `to`, if the work may.
    pub fn become_(&mut self, to: WorkStatus, note: Option<String>, now: Timestamp) -> Result<()> {
        if !self.status.may_become(to) {
            return invalid(format!("A piece of work that is {} cannot become {}.", self.status.as_str(), to.as_str()));
        }
        self.status = to;
        self.note = match note {
            Some(note) => Some(text("The note", &note, MAX_TEXT)?),
            None => None,
        };
        self.updated_at = now;
        Ok(())
    }

    /// Start the next round from whatever state the work is in.
    pub fn begin_round(&mut self, now: Timestamp) -> Result<u32> {
        use WorkStatus::*;
        self.begin_round_from(&[Planned, Running, WaitingYou, Paused, Done, Failed, Stopped], now)
    }

    /// Start the next round, only if the work is in one of the states `from`: a person who paused or stopped it a moment ago is not
    /// overruled by a decision that was made before. Refused while a round runs, when a question is unanswered, when the envelope has
    /// been tampered with, and when a limit is spent. The round gets the next number, and what was handed over before is not the
    /// deliverable of this round.
    pub fn begin_round_from(&mut self, from: &[WorkStatus], now: Timestamp) -> Result<u32> {
        if !from.contains(&self.status) {
            return invalid(format!("A piece of work that is {} does not go on this way.", self.status.as_str()));
        }
        if !self.envelope_is_approved() {
            return invalid("The envelope of this work is not the one that was approved.");
        }
        if self.stage == WorkStage::AwaitingApproval {
            return invalid(
                "The requirements and screens are waiting for the person: they press Start, or ask for a change, before any round.",
            );
        }
        if self.stage.is_design() && !self.design_envelope_holds() {
            return invalid("Before the build a work only reads, and writes under docs/: this envelope allows more.");
        }
        if self.running_round().is_some() {
            return invalid("A round is still running.");
        }
        if !self.open_decisions().is_empty() {
            return invalid("A question is waiting for a person.");
        }
        if let Some(spent) = self.exhausted() {
            return invalid(format!("The envelope is spent ({spent:?}).").to_lowercase());
        }
        self.become_(WorkStatus::Running, None, now)?;
        self.deliverable = None;
        let number = self.rounds.len() as u32 + 1;
        self.rounds.push(Round {
            number,
            execution: None,
            started_at: now,
            finished_at: None,
            state: RoundState::Running,
            cost_micros: 0,
            active_ms: 0,
            summary: None,
            failure: None,
            progress: false,
        });
        Ok(number)
    }

    /// Say which run does a round.
    pub fn attach_execution(&mut self, number: u32, execution: ExecutionId) -> Result<()> {
        let round = self.round_mut(number)?;
        if round.state != RoundState::Running {
            return invalid("That round is over, so it has no run to make.");
        }
        if round.execution.is_some_and(|e| e != execution) {
            return invalid("That round already has a run.");
        }
        round.execution = Some(execution);
        Ok(())
    }

    fn round_mut(&mut self, number: u32) -> Result<&mut Round> {
        self.rounds
            .iter_mut()
            .find(|r| r.number == number)
            .ok_or_else(|| Error::InvalidInput(format!("There is no round {number}.")))
    }

    /// The round that is going changed the copy before its end (a proof or a hand-over committed it), so that its end finding nothing
    /// left to commit does not count it as one that did nothing.
    pub fn round_changed_the_copy(&mut self) {
        if let Some(round) = self.rounds.iter_mut().find(|r| r.state == RoundState::Running) {
            round.progress = true;
        }
    }

    /// Record how a round ended. A round that ended is not changed again, so a late report cannot spend twice.
    pub fn finish_round(&mut self, number: u32, outcome: RoundOutcome, now: Timestamp) -> Result<()> {
        let round = self.round_mut(number)?;
        if round.state != RoundState::Running {
            return invalid(format!("Round {number} already ended."));
        }
        if outcome.state == RoundState::Running {
            return invalid("A round that ended is not running.");
        }
        round.state = outcome.state;
        round.finished_at = Some(now);
        round.cost_micros = outcome.cost_micros;
        round.active_ms = outcome.active_ms;
        round.progress |= outcome.progress;
        round.summary =
            outcome.summary.map(|s| crate::redact::redact_text(&s.chars().take(MAX_SUMMARY).collect::<String>()));
        round.failure =
            outcome.failure.map(|s| crate::redact::redact_text(&s.chars().take(MAX_TEXT).collect::<String>()));
        self.updated_at = now;
        Ok(())
    }

    /// Ask a person something. The round that asked ends, and the next one starts with the answer.
    pub fn ask(&mut self, round: u32, question: &str, options: &[String], now: Timestamp) -> Result<u32> {
        if self.decisions.len() >= MAX_DECISIONS {
            return invalid(format!("A piece of work asks at most {MAX_DECISIONS} questions."));
        }
        let question = text("The question", question, MAX_TEXT)?;
        if options.len() > MAX_OPTIONS {
            return invalid(format!("A question offers at most {MAX_OPTIONS} answers."));
        }
        let options = options.iter().map(|o| text("An answer", o, 200)).collect::<Result<Vec<_>>>()?;
        if options.iter().collect::<BTreeSet<_>>().len() != options.len() {
            return invalid("A question offers each answer once.");
        }
        let id = self.decisions.len() as u32 + 1;
        let hash = canonical_hash(&json!({"work": self.id, "decision": id, "question": question, "options": options}));
        self.decisions.push(Decision {
            id,
            round,
            question,
            options,
            hash,
            asked_at: now,
            answer: None,
            answered_by: None,
            answered_at: None,
        });
        self.updated_at = now;
        Ok(id)
    }

    /// Answer a question. Only a person answers: the hash must be the question's, nobody answers twice, an answer is one of the options
    /// when there are any, and an automatic answer is refused.
    pub fn answer(
        &mut self,
        id: u32,
        hash: &str,
        answer: &str,
        by: &str,
        automatic: bool,
        now: Timestamp,
    ) -> Result<()> {
        if automatic {
            return invalid("A question to a person is answered by a person.");
        }
        let by = text("Who answers", by, 100)?;
        let decision = self
            .decisions
            .iter_mut()
            .find(|d| d.id == id)
            .ok_or_else(|| Error::InvalidInput(format!("There is no question {id}.")))?;
        if decision.answer.is_some() {
            return invalid("That question was answered already.");
        }
        if decision.hash != hash {
            return invalid("That is not the question as it stands: look at it again.");
        }
        let answer = text("The answer", answer, MAX_TEXT)?;
        if !decision.options.is_empty() && !decision.options.contains(&answer) {
            return invalid("The answer is not one of those offered.");
        }
        decision.answer = Some(answer);
        decision.answered_by = Some(by);
        decision.answered_at = Some(now);
        self.updated_at = now;
        Ok(())
    }

    /// Replace the list of activities. Each depends only on others that are in the list, never on itself, and not in a circle.
    pub fn set_activities(&mut self, activities: Vec<Activity>, now: Timestamp) -> Result<()> {
        if activities.len() > MAX_ACTIVITIES {
            return invalid(format!("A piece of work lists at most {MAX_ACTIVITIES} activities."));
        }
        let ids: BTreeSet<u32> = activities.iter().map(|a| a.id).collect();
        if ids.len() != activities.len() || ids.contains(&0) {
            return invalid("Activities are numbered from 1, each once.");
        }
        let mut cleaned = Vec::with_capacity(activities.len());
        for mut activity in activities {
            activity.title = text("The title of an activity", &activity.title, MAX_TITLE)?;
            activity.note = match activity.note {
                Some(note) if !note.trim().is_empty() => Some(text("The note of an activity", &note, MAX_TEXT)?),
                _ => None,
            };
            if let Some(owner) = &activity.owner
                && !self.envelope.allows_agent(owner)
            {
                return invalid(format!("{owner} is not one of the agents of this work."));
            }
            if activity.depends_on.iter().any(|d| !ids.contains(d) || *d == activity.id) {
                return invalid(format!(
                    "Activity {} waits for one that is not in the list, or for itself.",
                    activity.id
                ));
            }
            cleaned.push(activity);
        }
        // No circle: take away what has nothing left to wait for until nothing is left, or nothing can be taken.
        let mut waiting: BTreeMap<u32, BTreeSet<u32>> =
            cleaned.iter().map(|a| (a.id, a.depends_on.iter().copied().collect())).collect();
        while !waiting.is_empty() {
            let free: Vec<u32> = waiting.iter().filter(|(_, d)| d.is_empty()).map(|(id, _)| *id).collect();
            if free.is_empty() {
                return invalid("Activities wait for each other in a circle.");
            }
            for id in &free {
                waiting.remove(id);
            }
            for dependencies in waiting.values_mut() {
                for id in &free {
                    dependencies.remove(id);
                }
            }
        }
        self.activities = cleaned;
        self.updated_at = now;
        Ok(())
    }

    /// Set how the agents of the envelope are arranged in this work, or take the arrangement away. Only agents the envelope names may
    /// be in it: a structure changes which model is chosen, never who may be asked.
    pub fn set_structure(&mut self, structure: Option<crate::allocation::Structure>, now: Timestamp) -> Result<()> {
        if let Some(structure) = &structure {
            let allowed: BTreeSet<crate::agent::AgentSlug> =
                self.envelope.agents.iter().filter_map(|a| crate::agent::AgentSlug::new(a).ok()).collect();
            structure.validate(Some(&allowed))?;
        }
        self.structure = structure;
        self.updated_at = now;
        Ok(())
    }

    /// Keep a problem the work found, as the platform notes it: medium, with nobody on it.
    pub fn report_problem(&mut self, round: u32, what: &str, now: Timestamp) -> Result<()> {
        self.record_problem(round, NewProblem { text: what.to_string(), ..NewProblem::default() }, now).map(|_| ())
    }

    /// Keep a problem with its severity and owner. Returns its number. When the list is full a closed problem goes first, else the oldest.
    pub fn record_problem(&mut self, round: u32, new: NewProblem, now: Timestamp) -> Result<u32> {
        let text = text("The problem", &new.text, MAX_TEXT)?;
        let owner = new.owner.as_deref().map(|o| word("The owner", o)).transpose()?;
        let cause = new.cause.as_deref().map(|c| text_of("The cause", c)).transpose()?.flatten();
        if self.problems.len() >= MAX_PROBLEMS {
            // A closed problem goes first, then an open low one, then an open medium one, the oldest of each. A critical or high problem
            // that is still open is what stops a hand-over and is never dropped: with only those left, the new one is refused.
            let rank = |p: &Problem| {
                if p.status.is_closed() {
                    0
                } else {
                    match p.severity {
                        Severity::Low => 1,
                        Severity::Medium => 2,
                        _ => 3,
                    }
                }
            };
            let (at, least) = self
                .problems
                .iter()
                .enumerate()
                .min_by_key(|(at, p)| (rank(p), *at))
                .map(|(at, p)| (at, rank(p)))
                .unwrap_or((0, 0));
            if least == 3 {
                return invalid(format!(
                    "The work already holds {MAX_PROBLEMS} critical or high problems that are still open. Fix or settle some before recording another."
                ));
            }
            self.problems.remove(at);
        }
        let id = self.problems.iter().map(|p| p.id).max().unwrap_or(0) + 1;
        self.problems.push(Problem {
            id,
            round,
            text,
            at: now,
            severity: new.severity,
            owner,
            status: ProblemStatus::Open,
            cause,
            fix: None,
            fixed_at: None,
            retest: None,
            outside: false,
            set_aside: None,
        });
        self.updated_at = now;
        Ok(id)
    }

    /// Keep a problem reported from outside the work: see [`Problem::outside`].
    pub fn record_outside_problem(&mut self, round: u32, new: NewProblem, now: Timestamp) -> Result<u32> {
        let id = self.record_problem(round, new, now)?;
        if let Some(problem) = self.problems.iter_mut().find(|p| p.id == id) {
            problem.outside = true;
        }
        Ok(id)
    }

    /// A person leaves a problem as it is, with the reason and by name. Only a person, never an agent.
    pub fn set_problem_aside(&mut self, id: u32, reason: &str, by: &str, now: Timestamp) -> Result<()> {
        let by = text("Who sets it aside", by, 100)?;
        if crate::access_request::claims_to_be_an_agent(&by) {
            return invalid("Only a person sets aside what was reported.");
        }
        let reason = text("The reason", reason, MAX_TEXT)?;
        let Some(problem) = self.problems.iter_mut().find(|p| p.id == id && id != 0) else {
            return invalid(format!("There is no problem {id} in this work."));
        };
        problem.status = ProblemStatus::WontFix;
        problem.cause = Some(format!("Set aside by {by}: {reason}"));
        problem.set_aside = Some(SetAside { by, reason, at: now });
        self.updated_at = now;
        Ok(())
    }

    /// Change a problem. It is `fixed` only with a fix said, and `verified` only with a retest that ended with exit code 0: a model's
    /// word is not proof, so the retest is read from the record of a run by the caller.
    pub fn change_problem(&mut self, change: ProblemChange, now: Timestamp) -> Result<ProblemStatus> {
        let Some(at) = self.problems.iter().position(|p| p.id == change.id && change.id != 0) else {
            return invalid(format!("There is no problem {} in this work.", change.id));
        };
        let mut next = self.problems[at].clone();
        if next.set_aside.is_some() {
            return invalid(
                "A person left this problem as it is. The team does not reopen it or change what was decided.",
            );
        }
        if next.outside {
            let smaller = change.severity.is_some_and(|s| {
                !matches!(s, Severity::Critical | Severity::High)
                    && matches!(next.severity, Severity::Critical | Severity::High)
            });
            if change.status == Some(ProblemStatus::WontFix) || smaller {
                return invalid(
                    "A person reported this problem: it is fixed and proved, or the person leaves it as it is. The team does not set it aside or call it less serious.",
                );
            }
        }
        let retest_given = change.retest.is_some();
        if let Some(severity) = change.severity {
            next.severity = severity;
        }
        if let Some(owner) = &change.owner {
            next.owner = Some(word("The owner", owner)?);
        }
        if let Some(cause) = &change.cause {
            next.cause = text_of("The cause", cause)?;
        }
        if let Some(fix) = &change.fix {
            next.fix = text_of("The fix", fix)?;
            next.fixed_at = next.fix.as_ref().map(|_| now);
            // A proof is of the fix that was made when it ran.
            if !retest_given {
                next.retest = None;
            }
        }
        if let Some(retest) = change.retest {
            next.retest = Some(retest);
        }
        if let Some(status) = change.status {
            next.status = status;
        } else if next.status == ProblemStatus::Verified && next.retest.is_none() {
            // The fix changed, so what was proved is no longer the fix.
            next.status = ProblemStatus::Fixed;
        }
        match next.status {
            ProblemStatus::Fixed | ProblemStatus::Verified if next.fix.is_none() => {
                return invalid("A problem that is fixed says what fixed it.");
            }
            ProblemStatus::Verified if !next.retest.as_ref().is_some_and(|e| e.exit_code == 0) => {
                return invalid(
                    "A problem is verified by a command that ran after the fix and passed: give the call id of that exec.run.",
                );
            }
            ProblemStatus::Verified
                if next.retest.as_ref().is_some_and(|e| next.fixed_at.is_some_and(|fixed| e.at < fixed)) =>
            {
                return invalid(
                    "That command ran before the fix was made, so it proves nothing about it: run the check again.",
                );
            }
            ProblemStatus::WontFix if next.cause.is_none() && next.fix.is_none() => {
                return invalid("A problem left as it is says why, in its cause or its fix.");
            }
            _ => {}
        }
        let status = next.status;
        self.problems[at] = next;
        self.updated_at = now;
        Ok(status)
    }

    /// Say where the work happens.
    pub fn set_workspace(&mut self, workspace: Workspace, now: Timestamp) -> Result<()> {
        if self.workspace.is_some() {
            return invalid("This work has its copy already.");
        }
        self.workspace = Some(workspace);
        self.updated_at = now;
        Ok(())
    }

    /// The problems that stand in the way of handing the work over: a critical or high one that is still open, being looked at, or
    /// fixed but not yet proved. A problem is out of the way when a command proved its fix, or when it was left as it is on purpose
    /// with the reason said.
    pub fn problems_in_the_way(&self) -> Vec<&Problem> {
        self.problems
            .iter()
            .filter(|p| matches!(p.severity, Severity::Critical | Severity::High))
            .filter(|p| !matches!(p.status, ProblemStatus::Verified | ProblemStatus::WontFix))
            .collect()
    }

    /// Keep a proof of one or more criteria and say its number. The same proof (same steps) given again takes the new criteria too.
    pub fn put_proof(&mut self, criteria: Vec<String>, kind: crate::proof::ProofKind, now: Timestamp) -> Result<usize> {
        kind.validate()?;
        if criteria.is_empty() || criteria.len() > 50 || criteria.iter().any(|c| !crate::proof::is_criterion_id(c)) {
            return invalid("A proof names the criteria it proves, such as R1.1 (at most 50).");
        }
        // The latest proof given for a criterion is its proof: an earlier one that was wrong (or too weak) does not stay in the way, and a
        // proof left with no criterion goes.
        for other in self.proofs.iter_mut().filter(|p| p.kind != kind) {
            other.criteria.retain(|c| !criteria.contains(c));
        }
        self.proofs.retain(|p| !p.criteria.is_empty());
        if let Some(at) = self.proofs.iter().position(|p| p.kind == kind) {
            for c in criteria {
                if !self.proofs[at].criteria.contains(&c) {
                    self.proofs[at].criteria.push(c);
                }
            }
            self.updated_at = now;
            return Ok(at);
        }
        if self.proofs.len() >= crate::proof::MAX_PROOFS {
            return invalid(format!("A piece of work keeps at most {} proofs.", crate::proof::MAX_PROOFS));
        }
        self.proofs.push(crate::proof::CriterionProof { criteria, kind, last: None });
        self.updated_at = now;
        Ok(self.proofs.len() - 1)
    }

    /// Keep what a proof of a criterion did when it ran. Pictures past the limit are dropped.
    pub fn record_run(&mut self, index: usize, mut run: crate::proof::ProofRun, now: Timestamp) -> Result<()> {
        run.detail = run.detail.chars().take(crate::proof::MAX_DETAIL).collect();
        run.images.truncate(crate::proof::MAX_RUN_IMAGES);
        match self.proofs.get_mut(index) {
            Some(proof) => proof.last = Some(run),
            None => return invalid("There is no such proof."),
        }
        self.updated_at = now;
        Ok(())
    }

    /// Keep a proof of a screen, in place of an earlier one for the same screen, and say its number.
    pub fn put_screen_proof(&mut self, proof: crate::proof::ScreenProof, now: Timestamp) -> Result<usize> {
        if proof.screen.is_empty()
            || proof.screen.len() > 200
            || proof.screen.contains(['/', '\\'])
            || proof.screen.contains("..")
        {
            return invalid("A screen is named by its file in docs/screens/, such as login.html.");
        }
        let kind = crate::proof::ProofKind::Browser {
            app: proof.app.clone(),
            path: proof.path.clone(),
            viewport: proof.viewport.clone(),
            steps: proof.steps.clone(),
            expect: vec!["x".into()],
        };
        kind.validate()?;
        if let Some(at) = self.screen_proofs.iter().position(|p| p.screen == proof.screen) {
            self.screen_proofs[at] = crate::proof::ScreenProof { last: None, ..proof };
            self.updated_at = now;
            return Ok(at);
        }
        if self.screen_proofs.len() >= crate::proof::MAX_SCREEN_PROOFS {
            return invalid(format!(
                "A piece of work keeps at most {} proofs of screens.",
                crate::proof::MAX_SCREEN_PROOFS
            ));
        }
        self.screen_proofs.push(crate::proof::ScreenProof { last: None, ..proof });
        self.updated_at = now;
        Ok(self.screen_proofs.len() - 1)
    }

    /// Keep what the check of a screen found.
    pub fn record_screen_run(&mut self, index: usize, mut run: crate::proof::ProofRun, now: Timestamp) -> Result<()> {
        run.detail = run.detail.chars().take(crate::proof::MAX_DETAIL).collect();
        run.images.truncate(crate::proof::MAX_RUN_IMAGES);
        match self.screen_proofs.get_mut(index) {
            Some(proof) => proof.last = Some(run),
            None => return invalid("There is no such proof."),
        }
        self.updated_at = now;
        Ok(())
    }

    /// Keep a review. A reviewer's later review of the same commit replaces the earlier one.
    pub fn record_review(&mut self, review: crate::code_review::CodeReview, now: Timestamp) -> Result<()> {
        review.validate()?;
        self.reviews.retain(|r| !(r.reviewer == review.reviewer && r.tree == review.tree));
        if self.reviews.len() >= crate::code_review::MAX_REVIEWS {
            self.reviews.remove(0);
        }
        self.reviews.push(review);
        self.updated_at = now;
        Ok(())
    }

    /// What stands between the work and a hand-over for want of a review of `tip` by someone who wrote none of it, as a sentence.
    /// `authors` are the agents that wrote something. A review by an author never counts, nor does one of another commit.
    pub fn review_gap(&self, tip: &str, authors: &[String]) -> Option<String> {
        let by_others: Vec<_> = self.reviews.iter().filter(|r| !authors.contains(&r.reviewer)).collect();
        let on_tip: Vec<_> = by_others.iter().filter(|r| r.tree == tip).collect();
        if on_tip.iter().any(|r| r.approved) && !on_tip.iter().any(|r| !r.approved) {
            return None;
        }
        Some(if let Some(refused) = on_tip.iter().find(|r| !r.approved) {
            format!("{} asked for changes: {}", refused.reviewer, refused.summary)
        } else if by_others.is_empty() {
            "nobody who did not write it has reviewed it: ask a reviewer with review.diff and review.verdict"
                .to_string()
        } else {
            "the review is of an older commit: the work changed since, ask the reviewer to look again".to_string()
        })
    }

    /// A person accepts a criterion that no machine can prove, by name. It is kept with who and when, and never cleared by a proof.
    pub fn accept(&mut self, criterion: &str, by: &str, now: Timestamp) -> Result<()> {
        if !crate::proof::is_criterion_id(criterion) && !crate::proof::is_screen_name(criterion) {
            return invalid("A criterion is named like R1.1, and a screen by its file, such as login.html.");
        }
        let by = text("Who accepts", by, 100)?;
        if !self.acceptances.iter().any(|a| a.criterion == criterion) {
            if self.acceptances.len() >= crate::proof::MAX_PROOFS {
                return invalid("Too many criteria were accepted by hand.");
            }
            self.acceptances.push(crate::proof::Acceptance { criterion: criterion.to_string(), by, at: now });
            self.updated_at = now;
        }
        Ok(())
    }

    /// Keep the files found that are not handed over, and say which of them no person has accepted. An acceptance is of one
    /// content of one file, and stays for when that content comes back.
    pub fn hold_back(
        &mut self,
        found: Vec<crate::leftover::HeldFile>,
        now: Timestamp,
    ) -> Vec<crate::leftover::HeldFile> {
        self.held_back.retain(|f| f.accepted_by.is_some());
        let mut open = Vec::new();
        for file in found {
            if self.held_back.iter().any(|f| f.path == file.path && f.object == file.object) {
                continue;
            }
            open.push(file);
        }
        self.held_back.extend(open.iter().take(crate::leftover::MAX_HELD).cloned());
        self.updated_at = now;
        open
    }

    /// A person lets a file that was held back be handed over, by name. Only a person, never an agent.
    pub fn accept_file(&mut self, path: &str, by: &str, now: Timestamp) -> Result<()> {
        let by = text("Who accepts", by, 100)?;
        if crate::access_request::claims_to_be_an_agent(&by) {
            return invalid("Only a person lets a file that was held back be handed over.");
        }
        let mut found = false;
        for file in self.held_back.iter_mut().filter(|f| f.path == path && f.accepted_by.is_none()) {
            (file.accepted_by, file.accepted_at, found) = (Some(by.clone()), Some(now), true);
        }
        if !found {
            return invalid(format!("No file called {path} is being held back."));
        }
        self.updated_at = now;
        Ok(())
    }

    /// What stands between the work and a hand-over for want of proof, as sentences: a criterion with no proof that passed on `tip` and
    /// that no person accepted, a screen that was not found in the built system on `tip`.
    pub fn proof_gaps(&self, criteria: &[String], screens: &[String], tip: &str) -> Vec<String> {
        let held = |run: &Option<crate::proof::ProofRun>| run.as_ref().is_some_and(|r| r.passed && r.tree == tip);
        let mut gaps = Vec::new();
        for criterion in criteria {
            let proved = self.proofs.iter().any(|p| p.criteria.contains(criterion) && held(&p.last));
            if proved || self.acceptances.iter().any(|a| &a.criterion == criterion) {
                continue;
            }
            let tried = self.proofs.iter().filter(|p| p.criteria.contains(criterion)).count();
            gaps.push(if tried == 0 {
                format!("{criterion} has no proof: add one with work.prove, or ask the person to accept it by name")
            } else {
                format!("{criterion} has a proof that does not hold on the tree being handed over")
            });
        }
        for screen in screens {
            let found = self.screen_proofs.iter().any(|p| &p.screen == screen && held(&p.last));
            if found || self.acceptances.iter().any(|a| &a.criterion == screen) {
                continue;
            }
            let tried = self.screen_proofs.iter().any(|p| &p.screen == screen);
            gaps.push(if tried {
                format!("the screen {screen} was not found in the built system (see its proof)")
            } else {
                format!("the screen {screen} has no proof: add one with work.prove_screen")
            });
        }
        gaps
    }

    /// Keep what the work hands over. A deliverable has a summary, and no more proof than [`MAX_EVIDENCE`]. Nothing is handed over before
    /// the build: the design stages end with their documents, which the person reviews.
    pub fn set_deliverable(&mut self, mut deliverable: WorkDeliverable, now: Timestamp) -> Result<()> {
        if self.stage.is_design() {
            return invalid("Nothing is handed over before the build: end the stage with work.stage_done.");
        }
        deliverable.summary = text("The summary", &deliverable.summary, MAX_SUMMARY)?;
        if deliverable.evidence.len() > MAX_EVIDENCE {
            return invalid(format!("A deliverable carries at most {MAX_EVIDENCE} proofs."));
        }
        self.deliverable = Some(deliverable);
        self.updated_at = now;
        Ok(())
    }

    /// Change the envelope to one a person approved. It must be valid and must not be below what has been spent, so a piece of work
    /// never starts out of budget by a change that was meant to give it more. Every change is kept.
    pub fn extend(&mut self, envelope: Envelope, by: &str, now: Timestamp) -> Result<()> {
        let by = text("Who approved", by, 100)?;
        envelope.validate().map_err(Error::InvalidInput)?;
        let envelope = envelope.normalized();
        // More money or time for the requirements and screens, never more access: that is the build's, approved by Start.
        if self.stage.is_design() && !holds_before_building(&envelope) {
            return invalid("Before the build a work only reads, and writes under docs/: this envelope allows more.");
        }
        let (cost, time, rounds) = self.spent();
        if envelope.max_cost_micros < cost
            || u64::from(envelope.max_active_minutes) * 60_000 < time
            || envelope.max_rounds < rounds
        {
            return invalid("The new limits are below what the work has already used.");
        }
        if self.extensions.len() >= MAX_EXTENSIONS {
            return invalid(format!("An envelope is changed at most {MAX_EXTENSIONS} times."));
        }
        let to = envelope.hash();
        if to == self.envelope_hash {
            return invalid("That is the envelope the work has.");
        }
        self.extensions.push(Extension { at: now, by, from: self.envelope_hash.clone(), to: to.clone() });
        self.envelope = envelope;
        self.envelope_hash = to;
        self.updated_at = now;
        Ok(())
    }
}

impl Work {
    /// Whether the envelope in force only reads and writes under `docs/`: what every round before the build must run on.
    pub fn design_envelope_holds(&self) -> bool {
        holds_before_building(&self.envelope)
    }

    /// Make a work that was just created begin with requirements (ADR-0105): it runs on the design envelope it was made with, and
    /// `build` waits for the person's Start. The build's criteria carry [`MEETS_THE_REQUIREMENTS`].
    pub fn begin_design(&mut self, brief: &DesignBrief, build: BuildProposal, now: Timestamp) -> Result<()> {
        if !self.rounds.is_empty() || self.stage.is_design() || self.brief.is_some() {
            return invalid("Only a new piece of work begins with requirements.");
        }
        let problems = brief.problems();
        if !problems.is_empty() {
            return invalid(problems.join(" "));
        }
        if !build.is_intact() {
            return invalid("The envelope proposed for the build is not the one that was shown.");
        }
        if !self.design_envelope_holds() {
            return invalid("Before the build a work only reads, and writes under docs/: this envelope allows more.");
        }
        if !self.criteria.iter().any(|c| c == MEETS_THE_REQUIREMENTS) {
            if self.criteria.len() >= MAX_CRITERIA {
                return invalid(format!("A piece of work has at most {MAX_CRITERIA} criteria."));
            }
            self.criteria.push(MEETS_THE_REQUIREMENTS.to_string());
        }
        let architects = crate::architecture::architects_for(&brief.cleaned());
        if let Some(missing) = architects.iter().find(|a| !self.envelope.allows_agent(a)) {
            return invalid(format!(
                "The design envelope does not have {missing}, one of the architects of this work."
            ));
        }
        self.brief = Some(brief.cleaned());
        self.architects = architects;
        self.build = Some(build);
        self.stage = WorkStage::Requirements;
        self.updated_at = now;
        Ok(())
    }

    /// The stage that follows this one when the team says it is done, if there is one: the screens after the requirements when the
    /// system has an interface (the first time only: a change the person asked for goes straight back to their review), then the
    /// architecture, then the review.
    pub fn next_stage(&self) -> Option<WorkStage> {
        let interface = self.brief.as_ref().is_some_and(|b| b.interface);
        let after_the_documents = if self.architects.is_empty() || self.architecture_done {
            WorkStage::AwaitingApproval
        } else {
            WorkStage::Architecture
        };
        match self.stage {
            WorkStage::Requirements if interface && !self.screens_drawn => Some(WorkStage::Screens),
            WorkStage::Requirements | WorkStage::Screens => Some(after_the_documents),
            WorkStage::Architecture => Some(WorkStage::AwaitingApproval),
            WorkStage::AwaitingApproval | WorkStage::Building => None,
        }
    }

    /// Whether the documents of the screens must be in order when the team ends the current stage.
    pub fn screens_are_due(&self) -> bool {
        self.brief.as_ref().is_some_and(|b| b.interface)
            && self.next_stage().is_some_and(|next| next != WorkStage::Screens)
    }

    /// Move to the next stage, once Ranzip checked the documents of this one. The review is required, and only taken, when the next
    /// stage is the person's review.
    pub fn advance_stage(&mut self, review: Option<Review>, now: Timestamp) -> Result<WorkStage> {
        let Some(next) = self.next_stage() else {
            return invalid(format!("A work that is at {} has no stage to end.", self.stage.as_str()));
        };
        if next == WorkStage::AwaitingApproval {
            let Some(review) = review else {
                return invalid("The review is made when the documents are checked.");
            };
            self.set_review(review)?;
        }
        if self.stage == WorkStage::Screens {
            self.screens_drawn = true;
        }
        if self.stage == WorkStage::Architecture {
            self.architecture_done = true;
        }
        self.stage = next;
        self.updated_at = now;
        Ok(next)
    }

    /// Keep what the person will review.
    pub fn set_review(&mut self, review: Review) -> Result<()> {
        if review.files.len() > MAX_REVIEWED_FILES {
            return invalid(format!("A review covers at most {MAX_REVIEWED_FILES} files."));
        }
        if review.hash.len() != 64 || !review.hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return invalid("A review is named by a hash.");
        }
        self.review = Some(review);
        Ok(())
    }

    /// Record a change the person asked for while reviewing. The work goes back to a design round, and what was reviewed is no longer
    /// the review: a Start has to wait for the next one. Only a person asks, never an agent.
    pub fn revise(&mut self, request: &str, by: &str, now: Timestamp) -> Result<()> {
        if !self.stage.is_design() {
            return invalid("The build has started: changes to it are the work's own, or a new piece of work.");
        }
        let by = text("Who asks", by, 100)?;
        if crate::access_request::claims_to_be_an_agent(&by) {
            return invalid("Only the person asks for a change to what they review.");
        }
        let request = text("The change", request, MAX_REVISION)?;
        if self.revisions.len() >= MAX_REVISIONS {
            return invalid(format!("A piece of work takes at most {MAX_REVISIONS} changes before the build."));
        }
        self.revisions.push(Revision { at: now, by, request, plan_only: false });
        if self.task_plan.is_some() {
            self.previous_plan = self.task_plan.clone();
        }
        if matches!(self.stage, WorkStage::AwaitingApproval | WorkStage::Architecture) {
            self.stage = WorkStage::Requirements;
        }
        // The documents may change, so the architects look at them again.
        self.architecture_done = false;
        self.review = None;
        self.updated_at = now;
        Ok(())
    }

    /// Replace the envelope proposed for the build. What was reviewed is no longer the review; Ranzip makes a new one from the same
    /// documents.
    pub fn set_build(&mut self, build: BuildProposal, now: Timestamp) -> Result<()> {
        if !self.stage.is_design() {
            return invalid("The build has started: its envelope is widened, not proposed again.");
        }
        if !build.is_intact() {
            return invalid("The envelope proposed for the build is not the one that was shown.");
        }
        self.build = Some(build);
        self.review = None;
        self.updated_at = now;
        Ok(())
    }

    /// Start the build: the person's only approval (ADR-0105). Refused unless the work waits for its review, the person names the hash
    /// of the review they were shown, and that hash is still what the documents in the copy hash to now (`current`, which Ranzip makes
    /// from the files at this moment). The build's envelope goes in force, the change is kept like an extension, and the rounds of the
    /// design stages stop counting against it.
    pub fn start_build(
        &mut self,
        hash: &str,
        current: &Review,
        by: &str,
        automatic: bool,
        now: Timestamp,
    ) -> Result<()> {
        if automatic {
            return invalid("Only a person starts the build.");
        }
        let by = text("Who starts", by, 100)?;
        if crate::access_request::claims_to_be_an_agent(&by) {
            return invalid("Only a person starts the build.");
        }
        // The documents are reviewed as the round left them: while a round runs they may still change after the hash was made.
        if self.running_round().is_some()
            || !matches!(self.status, WorkStatus::WaitingYou | WorkStatus::Paused | WorkStatus::Stopped)
        {
            return invalid("A round is still going: wait until it ends, then look at the documents again.");
        }
        if self.stage != WorkStage::AwaitingApproval {
            return invalid("The requirements and screens are not ready for review yet.");
        }
        let Some(review) = &self.review else {
            return invalid("The requirements and screens are not ready for review yet.");
        };
        if review.hash != hash || current.hash != hash {
            return invalid("That is not what the requirements, screens and plan are now: look at them again.");
        }
        let Some(build) = self.build.clone() else {
            return invalid("No envelope was proposed for the build.");
        };
        if !build.is_intact() {
            return invalid("The envelope proposed for the build is not the one that was shown.");
        }
        if self.extensions.len() >= MAX_EXTENSIONS {
            return invalid(format!("An envelope is changed at most {MAX_EXTENSIONS} times."));
        }
        self.extensions.push(Extension {
            at: now,
            by: by.clone(),
            from: self.envelope_hash.clone(),
            to: build.envelope_hash.clone(),
        });
        self.envelope = build.envelope;
        self.envelope_hash = build.envelope_hash;
        // The design rounds were arranged for the design agents; the build has its own, or none until Ranzip derives one.
        self.structure = None;
        self.set_structure(build.structure, now)?;
        self.approved_by = by;
        self.approved_at = now;
        self.design_rounds = self.rounds.len() as u32;
        self.stage = WorkStage::Building;
        if let Some(plan) = &self.task_plan {
            let activities = plan.activities(&[]);
            self.set_activities(activities, now)?;
        }
        self.updated_at = now;
        Ok(())
    }
}

/// Whether an envelope only reads and writes under `docs/`, with no command, host or send.
fn holds_before_building(e: &Envelope) -> bool {
    e.commands.is_empty()
        && e.hosts.is_empty()
        && e.outbox.is_empty()
        && e.access.iter().all(|a| allowed_before_building(a))
        && e.crew.values().flatten().all(|a| allowed_before_building(a))
}

fn is_zero_rounds(value: &u32) -> bool {
    *value == 0
}

/// What the journal records.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorkEventKind {
    /// The work was made and approved.
    Created,
    /// The copy of the repository was made.
    CopyMade,
    /// A round started.
    RoundStarted,
    /// A round ended.
    RoundEnded,
    /// Activities were listed or changed.
    Activities,
    /// A question was asked.
    Question,
    /// A question was answered.
    Answer,
    /// A problem was found.
    Problem,
    /// A lesson was proposed.
    Lesson,
    /// The work was committed as a checkpoint.
    Checkpoint,
    /// A deliverable was handed over.
    Delivered,
    /// The branch was put in the person's repository.
    Branch,
    /// The envelope was changed.
    Extended,
    /// The work was paused.
    Paused,
    /// The work went on.
    Resumed,
    /// The work was stopped.
    Stopped,
    /// The work is done.
    Done,
    /// The work failed.
    Failed,
    /// The arrangement of the agents was set or changed.
    Organised,
    /// Something a person or the service wanted to leave on record.
    Note,
    /// A stage of the design ended, or the build started (ADR-0105).
    Stage,
    /// The person asked for a change to what they review.
    Revision,
}

/// One line of the journal of a piece of work. It is only ever added to.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkEvent {
    /// The work.
    pub work: WorkId,
    /// Its place in the journal, from 1, given when it is kept.
    pub seq: u64,
    /// When.
    pub at: Timestamp,
    /// What kind.
    pub kind: WorkEventKind,
    /// What happened, for a person, with no secret.
    pub text: String,
}

impl WorkEvent {
    /// A line for the journal. The text is cleaned of secrets and cut.
    pub fn new(work: WorkId, at: Timestamp, kind: WorkEventKind, text: &str) -> Self {
        let cleaned = crate::redact::redact_text(text);
        let line: String = cleaned.chars().filter(|c| !c.is_control() || *c == '\n').take(MAX_TEXT / 2).collect();
        Self { work, seq: 0, at, kind, text: line }
    }
}

/// Which pieces of work to list.
#[derive(Clone, Debug, Default)]
pub struct WorkFilter {
    /// Only those in one of these states.
    pub status: Option<Vec<WorkStatus>>,
    /// Only those that came from this conversation.
    pub conversation: Option<ConversationId>,
    /// At most this many (200 when not said).
    pub limit: Option<u32>,
}

/// Where pieces of work are kept. Every call carries the tenant; nothing crosses tenants.
#[async_trait]
pub trait WorkStore: Send + Sync {
    /// Keep a new piece of work.
    async fn insert_work(&self, work: &Work) -> Result<()>;
    /// One piece of work.
    async fn work(&self, tenant: &TenantId, id: WorkId) -> Result<Option<Work>>;
    /// Pieces of work, newest first.
    async fn works(&self, tenant: &TenantId, filter: &WorkFilter) -> Result<Vec<Work>>;
    /// Every piece of work whose status is `running`, however many.
    async fn running(&self, tenant: &TenantId) -> Result<Vec<Work>>;
    /// Write a change if nobody else wrote since it was read; the revision goes up.
    async fn save_work(&self, work: &mut Work) -> Result<()>;
    /// Add a line to the journal of a piece of work, and return it with its place. Past [`MAX_EVENTS`] the oldest line goes.
    async fn append_event(&self, event: WorkEvent) -> Result<WorkEvent>;
    /// The journal of a piece of work, oldest first, from the line after `after`.
    async fn events(&self, tenant: &TenantId, id: WorkId, after: u64, limit: u32) -> Result<Vec<WorkEvent>>;
    /// Delete a piece of work and its journal. Returns whether there was one.
    async fn delete_work(&self, tenant: &TenantId, id: WorkId) -> Result<bool>;
}

#[cfg(test)]
mod tests {
    use super::*;

    fn envelope() -> Envelope {
        Envelope {
            max_cost_micros: 2_000_000,
            max_active_minutes: 60,
            max_rounds: 3,
            max_agents: 2,
            agents: vec!["coder".into(), "reviewer".into()],
            access: vec!["read:*".into(), "write:src/*".into()],
            commands: vec![vec!["cargo".into(), "test".into()]],
            hosts: vec![],
            disk_mb: 1024,
            permissions: Default::default(),
            crew: Default::default(),
            outbox: Default::default(),
        }
    }

    fn brief(interface: bool) -> DesignBrief {
        DesignBrief {
            summary: "Book meeting rooms.".into(),
            users: vec!["Staff".into()],
            roles: vec!["Admin manages rooms".into()],
            data: vec!["Rooms, bookings".into()],
            rules: vec!["No double booking".into()],
            out_of_scope: vec!["Payments".into()],
            interface,
        }
    }

    /// A work in the requirements stage: on the design envelope, with the build proposed.
    fn design_work(interface: bool) -> Work {
        let mut new = new_work();
        new.envelope =
            crate::design::design_envelope(1_000_000, 1024, &crate::architecture::architects_for(&brief(true)));
        let mut work = Work::new(new, Timestamp(1)).unwrap();
        work.begin_design(&brief(interface), BuildProposal::new(&envelope()).unwrap(), Timestamp(2)).unwrap();
        work
    }

    /// End the stages of the design up to the person's review, with `review`.
    fn to_review(work: &mut Work, review: &Review, now: Timestamp) {
        while work.next_stage() != Some(WorkStage::AwaitingApproval) {
            work.advance_stage(None, now).unwrap();
        }
        work.advance_stage(Some(review.clone()), now).unwrap();
    }

    fn review_of(work: &Work, sha: &str) -> Review {
        let files =
            vec![crate::design::ReviewedFile { path: "docs/requirements.md".into(), sha256: sha.into(), bytes: 1 }];
        let hash = crate::design::review_hash(
            &work.id,
            &files,
            work.build.as_ref().unwrap(),
            &work.criteria,
            work.task_plan.as_ref().map(|p| p.hash()).as_deref(),
        );
        Review { hash, at: Timestamp(9), files }
    }

    /// Run one round of a work to its end, costing `cost`.
    fn one_round(work: &mut Work, cost: u64) {
        let n = work.begin_round(Timestamp(3)).unwrap();
        let outcome = RoundOutcome {
            state: RoundState::Done,
            cost_micros: cost,
            active_ms: 10,
            summary: None,
            failure: None,
            progress: true,
        };
        work.finish_round(n, outcome, Timestamp(4)).unwrap();
    }

    #[test]
    fn a_work_written_before_stages_reads_as_building_and_writes_no_stage() {
        let work = Work::new(new_work(), Timestamp(1)).unwrap();
        let json = serde_json::to_value(&work).unwrap();
        for field in ["stage", "brief", "build", "review", "revisions", "design_rounds"] {
            assert!(json.get(field).is_none(), "{field} is not written for a work that builds: {json}");
        }
        let back: Work = serde_json::from_value(json).unwrap();
        assert_eq!(back.stage, WorkStage::Building);
    }

    #[test]
    fn only_a_new_work_on_the_design_envelope_with_a_finished_summary_begins_with_requirements() {
        // The envelope of the build cannot be the one in force before the build.
        let mut wide = Work::new(new_work(), Timestamp(1)).unwrap();
        let err = wide.begin_design(&brief(true), BuildProposal::new(&envelope()).unwrap(), Timestamp(2)).unwrap_err();
        assert!(err.to_string().contains("docs/"), "{err}");
        // An unfinished summary is refused with what is missing.
        let mut new = new_work();
        new.envelope =
            crate::design::design_envelope(1_000_000, 1024, &crate::architecture::architects_for(&brief(true)));
        let mut fresh = Work::new(new, Timestamp(1)).unwrap();
        let mut unfinished = brief(true);
        unfinished.out_of_scope.clear();
        let err = fresh.begin_design(&unfinished, BuildProposal::new(&envelope()).unwrap(), Timestamp(2)).unwrap_err();
        assert!(err.to_string().contains("out_of_scope"), "{err}");
        // A work that began is not begun again.
        let mut work = design_work(true);
        assert!(work.begin_design(&brief(true), BuildProposal::new(&envelope()).unwrap(), Timestamp(3)).is_err());
        assert_eq!(work.stage, WorkStage::Requirements);
        assert!(work.criteria.iter().any(|c| c == MEETS_THE_REQUIREMENTS));
    }

    #[test]
    fn nothing_is_handed_over_before_the_build() {
        let mut work = design_work(true);
        let deliverable = WorkDeliverable {
            summary: "done".into(),
            evidence: vec![],
            tip: None,
            files_changed: 0,
            added: 0,
            removed: 0,
            at: Timestamp(3),
            delivered_at: None,
        };
        assert!(work.set_deliverable(deliverable, Timestamp(3)).is_err());
    }

    #[test]
    fn the_stages_go_requirements_screens_architecture_review_and_skip_the_screens_without_an_interface() {
        let mut work = design_work(true);
        assert_eq!(work.architects, ["chief-architect"]);
        assert!(!work.screens_are_due());
        assert_eq!(work.advance_stage(None, Timestamp(3)).unwrap(), WorkStage::Screens);
        assert!(work.screens_are_due());
        assert_eq!(work.advance_stage(None, Timestamp(3)).unwrap(), WorkStage::Architecture);
        assert!(!work.architecture_done);
        assert!(work.advance_stage(None, Timestamp(3)).is_err(), "the review needs its files");
        let review = review_of(&work, "aa");
        assert_eq!(work.advance_stage(Some(review), Timestamp(4)).unwrap(), WorkStage::AwaitingApproval);
        assert!(work.architecture_done);
        assert!(work.advance_stage(None, Timestamp(5)).is_err(), "nothing ends after the review but Start");

        let mut no_screens = design_work(false);
        assert!(!no_screens.screens_are_due());
        assert_eq!(no_screens.advance_stage(None, Timestamp(3)).unwrap(), WorkStage::Architecture);
    }

    #[test]
    fn a_work_made_before_there_were_architects_goes_straight_to_the_review() {
        let mut work = design_work(false);
        work.architects.clear();
        assert_eq!(work.next_stage(), Some(WorkStage::AwaitingApproval));
        let json = serde_json::to_value(&work).unwrap();
        for field in ["architects", "architecture_done", "task_plan", "project", "replan"] {
            assert!(json.get(field).is_none(), "{field}: {json}");
        }
    }

    #[test]
    fn no_round_starts_while_the_person_reviews() {
        let mut work = design_work(false);
        let review = review_of(&work, "aa");
        to_review(&mut work, &review, Timestamp(3));
        let err = work.begin_round(Timestamp(4)).unwrap_err();
        assert!(err.to_string().contains("Start"), "{err}");
    }

    #[test]
    fn a_round_before_the_build_refuses_an_envelope_that_allows_more_than_docs() {
        let mut work = design_work(false);
        work.envelope.access.push("exec:workspace".into());
        work.envelope_hash = work.envelope.hash();
        assert!(work.begin_round(Timestamp(3)).is_err());
    }

    #[test]
    fn a_change_the_person_asks_for_sends_the_work_back_and_drops_the_review() {
        let mut work = design_work(true);
        let review = review_of(&work, "aa");
        to_review(&mut work, &review, Timestamp(4));
        assert!(work.revise("Add a waiting list", "agent:ux-designer", Timestamp(5)).is_err(), "only a person asks");
        assert!(work.revise("  ", "Luis", Timestamp(5)).is_err());
        work.revise("Add a waiting list", "Luis", Timestamp(5)).unwrap();
        assert_eq!(work.stage, WorkStage::Requirements);
        assert!(work.review.is_none());
        // After a change the screens are checked with the requirements, and the architects look again before the review.
        assert!(work.screens_are_due());
        assert!(!work.architecture_done);
        assert_eq!(work.next_stage(), Some(WorkStage::Architecture));
    }

    #[test]
    fn only_the_person_starts_the_build_and_only_on_the_hash_the_files_still_have() {
        let mut work = design_work(false);
        one_round(&mut work, 400_000);
        let review = review_of(&work, "aa");
        let hash = review.hash.clone();
        to_review(&mut work, &review, Timestamp(5));
        let before = work.envelope_hash.clone();
        assert_eq!(work.status, WorkStatus::Running);
        assert!(work.start_build(&hash, &review, "Luis", false, Timestamp(6)).is_err(), "not while the work runs");
        work.become_(WorkStatus::WaitingYou, Some("Review the documents.".into()), Timestamp(5)).unwrap();
        assert!(work.start_build(&hash, &review, "Luis", true, Timestamp(6)).is_err(), "never automatic");
        assert!(work.start_build(&hash, &review, "agent:coordinator", false, Timestamp(6)).is_err());
        assert!(
            work.start_build("0".repeat(64).as_str(), &review, "Luis", false, Timestamp(6)).is_err(),
            "an older hash"
        );
        let edited = review_of(&work, "ab");
        assert!(
            work.start_build(&hash, &edited, "Luis", false, Timestamp(6)).is_err(),
            "a file changed after the review"
        );
        assert_eq!(work.stage, WorkStage::AwaitingApproval);
        assert_eq!(work.envelope_hash, before);

        work.start_build(&hash, &review, "Luis", false, Timestamp(7)).unwrap();
        assert_eq!(work.stage, WorkStage::Building);
        assert_eq!(work.envelope, envelope().normalized());
        assert_eq!(work.approved_by, "Luis");
        let last = work.extensions.last().unwrap();
        assert_eq!((last.from.as_str(), last.to.as_str()), (before.as_str(), work.envelope_hash.as_str()));
        // The design round counts against the design limit, not the build's.
        assert_eq!(work.spent(), (0, 0, 0));
        assert_eq!(work.design_cost_micros(), 400_000);
        assert!(work.revise("more", "Luis", Timestamp(8)).is_err(), "no change to the review after Start");
        assert!(work.start_build(&hash, &review, "Luis", false, Timestamp(8)).is_err(), "started once");
    }

    #[test]
    fn a_new_build_envelope_drops_the_review() {
        let mut work = design_work(false);
        let review = review_of(&work, "aa");
        to_review(&mut work, &review, Timestamp(3));
        let mut bigger = envelope();
        bigger.max_cost_micros = 3_000_000;
        work.set_build(BuildProposal::new(&bigger).unwrap(), Timestamp(4)).unwrap();
        assert!(work.review.is_none());
        let mut forged = BuildProposal::new(&bigger).unwrap();
        forged.envelope.max_cost_micros = 9_000_000;
        assert!(work.set_build(forged, Timestamp(5)).is_err());
    }

    fn plan_task(n: u32, deps: &[u32], title: &str) -> crate::architecture::PlanTask {
        crate::architecture::PlanTask {
            id: format!("T{n}"),
            title: title.into(),
            owner: "coder".into(),
            depends_on: deps.iter().map(|d| format!("T{d}")).collect(),
            acceptance: vec!["it works".into()],
            ..Default::default()
        }
    }

    fn plan_of(tasks: Vec<crate::architecture::PlanTask>) -> crate::architecture::TaskPlan {
        crate::architecture::TaskPlan { tasks, ..Default::default() }
    }

    /// A work whose plan the person approved: in the build, with three tasks.
    fn every() -> BTreeSet<String> {
        (1..=9).map(|n| format!("T{n}")).collect()
    }

    fn started_with_a_plan() -> Work {
        let mut work = design_work(false);
        work.advance_stage(None, Timestamp(3)).unwrap();
        let tasks = vec![plan_task(1, &[], "Store"), plan_task(2, &[1], "Route"), plan_task(3, &[], "Page")];
        work.set_plan(plan_of(tasks), Timestamp(3)).unwrap();
        let review = review_of(&work, "aa");
        work.advance_stage(Some(review.clone()), Timestamp(4)).unwrap();
        work.become_(WorkStatus::Running, None, Timestamp(4)).unwrap();
        work.become_(WorkStatus::WaitingYou, None, Timestamp(4)).unwrap();
        work.start_build(&review.hash, &review, "Luis", false, Timestamp(5)).unwrap();
        work
    }

    #[test]
    fn before_the_build_no_task_of_the_plan_stands_anywhere_whatever_the_coordinator_noted() {
        // Seen in a real run: the coordinator kept its own list while the architects worked, and the plan under review showed
        // task T1 as done because the first note of that list was.
        let mut work = design_work(false);
        work.advance_stage(None, Timestamp(3)).unwrap();
        work.set_plan(plan_of(vec![plan_task(1, &[], "Store")]), Timestamp(3)).unwrap();
        let note = Activity {
            id: 1,
            title: "Data model design".into(),
            owner: None,
            status: ActivityStatus::Done,
            depends_on: Vec::new(),
            note: None,
        };
        work.report_progress(vec![note], &BTreeSet::new(), Timestamp(3)).unwrap();
        assert!(work.task_activities().is_empty());
        assert_eq!(started_with_a_plan().task_activities().len(), 3);
    }

    #[test]
    fn a_task_of_the_plan_is_done_only_when_its_owner_did_it_and_again_after_a_change_touches_it() {
        // Seen in a real run: the coordinator wrote the whole program itself and marked every task done, one of which its owner
        // had run without writing a file.
        let mut work = started_with_a_plan();
        let mut report = work.activities.clone();
        report[0].status = ActivityStatus::Done;
        let refused = work.report_progress(report.clone(), &BTreeSet::new(), Timestamp(6)).unwrap_err().to_string();
        assert!(refused.contains("T1") && refused.contains("plan_task"), "{refused}");
        assert_eq!(work.activities[0].status, ActivityStatus::Todo);
        assert_eq!(work.unbuilt_tasks(), ["T1", "T2", "T3"]);
        work.report_progress(report, &BTreeSet::from(["T1".to_string()]), Timestamp(6)).unwrap();
        assert_eq!(work.unbuilt_tasks(), ["T2", "T3"]);
        assert_eq!(work.task_since("T1"), Timestamp(5), "what counts is what ran since Start");
    }

    #[test]
    fn while_a_plan_is_built_the_coordinator_reports_where_its_tasks_stand_and_nothing_else() {
        let mut work = started_with_a_plan();
        let mut report = work.activities.clone();
        report[1].status = ActivityStatus::Done;
        let early = work.report_progress(report.clone(), &every(), Timestamp(6)).unwrap_err();
        assert!(early.to_string().contains("T2 waits for T1"), "{early}");
        report[0].status = ActivityStatus::Done;
        report[0].title = "Something else".into();
        work.report_progress(report.clone(), &every(), Timestamp(6)).unwrap();
        assert_eq!(work.activities[0].status, ActivityStatus::Done);
        assert_eq!(work.activities[0].title, "Store", "the plan's title stays");
        let mut more = work.activities.clone();
        more[0].id = 9;
        let added = work.report_progress(more, &every(), Timestamp(7)).unwrap_err();
        assert!(added.to_string().contains("no task T9"), "{added}");
        assert_eq!(work.activities.len(), 3);
    }

    #[test]
    fn a_change_to_the_plan_under_review_goes_back_to_the_architects_only() {
        let mut work = design_work(true);
        let review = review_of(&work, "aa");
        assert!(work.revise_plan("split it", "Luis", Timestamp(3)).is_err(), "no plan under review yet");
        to_review(&mut work, &review, Timestamp(3));
        assert!(work.revise_plan("split it", "agent:chief-architect", Timestamp(4)).is_err());
        work.revise_plan("Comments are a task of their own", "Luis", Timestamp(4)).unwrap();
        assert_eq!(work.stage, WorkStage::Architecture);
        assert!(work.review.is_none() && !work.architecture_done);
        assert!(work.revisions.last().unwrap().plan_only);
        assert_eq!(work.next_stage(), Some(WorkStage::AwaitingApproval));
    }

    #[test]
    fn start_turns_the_plan_into_the_activities_and_a_plan_is_set_only_by_the_architects() {
        let work = started_with_a_plan();
        let activities: Vec<(u32, &str, &[u32])> =
            work.activities.iter().map(|a| (a.id, a.title.as_str(), a.depends_on.as_slice())).collect();
        assert_eq!(activities, [(1, "Store", &[][..]), (2, "Route", &[1][..]), (3, "Page", &[][..])]);
        let mut again = work.clone();
        assert!(again.set_plan(plan_of(vec![]), Timestamp(6)).is_err(), "a plan changes by replanning");
        let mut early = design_work(false);
        assert!(early.set_plan(plan_of(vec![]), Timestamp(3)).is_err(), "not while the requirements are written");
    }

    #[test]
    fn a_change_after_start_waits_only_on_the_tasks_it_touches_and_only_a_person_approves_it() {
        let mut work = started_with_a_plan();
        work.activities[0].status = ActivityStatus::Done;
        work.activities[2].status = ActivityStatus::Doing;
        assert!(work.request_replan("filter", "Luis", true, Timestamp(6)).is_err(), "never automatic");
        assert!(work.request_replan("filter", "agent:coordinator", false, Timestamp(6)).is_err());
        assert!(work.request_replan("filter", "ranzip", false, Timestamp(6)).is_err());
        work.request_replan("Filter by priority", "Luis", false, Timestamp(6)).unwrap();
        assert!(work.is_replanning());
        assert!(work.frozen_tasks().is_empty(), "nothing waits before the architects say what changes");
        assert!(work.request_replan("more", "Luis", false, Timestamp(6)).is_err(), "one at a time");

        let same = work.task_plan.clone().unwrap();
        assert!(work.propose_replan(same, &"a".repeat(64), true, Timestamp(7)).is_err(), "nothing changed");
        let mut touching_done = work.task_plan.clone().unwrap();
        touching_done.tasks[0].title = "Another store".into();
        let err = work.propose_replan(touching_done, &"a".repeat(64), true, Timestamp(7)).unwrap_err();
        assert!(err.to_string().contains("T1 is already done"), "{err}");

        let mut proposed = work.task_plan.clone().unwrap();
        proposed.tasks[1].title = "Route with a filter".into();
        proposed.tasks.push(plan_task(4, &[2], "Filter on the page"));
        let (diff, in_force) = work.propose_replan(proposed, &"a".repeat(64), true, Timestamp(7)).unwrap();
        assert!(!in_force);
        assert_eq!(diff.affected, ["T2", "T4"]);
        assert!(!work.is_replanning());
        assert_eq!(work.frozen_tasks().into_iter().collect::<Vec<_>>(), ["T2", "T4"]);
        assert_eq!(work.task_plan.as_ref().unwrap().tasks.len(), 3, "not in force yet");

        assert!(work.approve_replan(&"b".repeat(64), "Luis", false, Timestamp(8)).is_err(), "another change");
        assert!(work.approve_replan(&"a".repeat(64), "Luis", true, Timestamp(8)).is_err());
        assert!(work.approve_replan(&"a".repeat(64), "agent:x", false, Timestamp(8)).is_err());
        work.approve_replan(&"a".repeat(64), "Luis", false, Timestamp(8)).unwrap();
        assert!(work.replan.is_none());
        let status: Vec<(u32, ActivityStatus)> = work.activities.iter().map(|a| (a.id, a.status)).collect();
        assert_eq!(
            status,
            [
                (1, ActivityStatus::Done),
                (2, ActivityStatus::Todo),
                (3, ActivityStatus::Doing),
                (4, ActivityStatus::Todo)
            ]
        );
    }

    #[test]
    fn a_change_can_be_dropped_and_a_split_of_a_task_too_big_goes_in_force_at_once() {
        let mut work = started_with_a_plan();
        work.request_replan("filter", "Luis", false, Timestamp(6)).unwrap();
        assert!(work.drop_replan("agent:x", false, Timestamp(6)).is_err());
        work.drop_replan("Luis", false, Timestamp(6)).unwrap();
        assert!(work.replan.is_none() && work.drop_replan("Luis", false, Timestamp(6)).is_err());

        assert!(work.request_split("T9", "it ran out of steps", Timestamp(7)).is_err());
        work.request_split("T3", "it ran out of steps", Timestamp(7)).unwrap();
        let mut split = work.task_plan.clone().unwrap();
        split.tasks.retain(|t| t.id != "T3");
        let mut first = plan_task(4, &[], "Page: the list");
        first.acceptance = vec!["it works".into()];
        let second = plan_task(5, &[4], "Page: the form");
        split.tasks.extend([first, second]);
        let (diff, in_force) = work.propose_replan(split, &"c".repeat(64), true, Timestamp(8)).unwrap();
        assert!(in_force, "{diff:?}");
        assert!(work.replan.is_none());
        assert_eq!(work.activities.iter().map(|a| a.id).collect::<Vec<_>>(), [1, 2, 4, 5]);
    }

    /// A work in its build where T1 builds the entity E1, done, and T2 uses it.
    fn started_with_a_contract() -> Work {
        let mut work = started_with_a_plan();
        let plan = work.task_plan.as_mut().unwrap();
        plan.tasks[0].provides = vec!["E1".into()];
        plan.tasks[1].uses = vec!["E1".into()];
        plan.contracts.insert("E1".into(), "one".into());
        work.activities[0].status = ActivityStatus::Done;
        work
    }

    #[test]
    fn a_contract_a_done_task_built_changes_when_another_task_builds_the_change() {
        let mut work = started_with_a_contract();
        work.activities[1].status = ActivityStatus::Done;
        work.request_replan("Add a field", "Luis", false, Timestamp(6)).unwrap();
        let mut proposed = work.task_plan.clone().unwrap();
        proposed.contracts.insert("E1".into(), "two".into());
        let nobody = work.propose_replan(proposed.clone(), &"a".repeat(64), true, Timestamp(7)).unwrap_err();
        assert!(nobody.to_string().contains("E1 changes"), "{nobody}");

        let mut with_task = proposed;
        let mut change = plan_task(4, &[1], "Add the field");
        change.uses = vec!["E1".into()];
        with_task.tasks.push(change);
        let (diff, _) = work.propose_replan(with_task, &"a".repeat(64), true, Timestamp(7)).unwrap();
        assert_eq!(diff.affected, ["T4"], "what is done and says the same stays done");
        work.approve_replan(&"a".repeat(64), "Luis", false, Timestamp(8)).unwrap();
        let status: Vec<(u32, ActivityStatus)> = work.activities.iter().map(|a| (a.id, a.status)).collect();
        assert_eq!(
            status,
            [
                (1, ActivityStatus::Done),
                (2, ActivityStatus::Done),
                (3, ActivityStatus::Todo),
                (4, ActivityStatus::Todo)
            ]
        );
    }

    #[test]
    fn a_task_too_big_while_another_change_waits_is_split_once_it_is_settled() {
        let mut work = started_with_a_plan();
        work.activities[2].status = ActivityStatus::Failed;
        work.request_replan("filter", "Luis", false, Timestamp(6)).unwrap();
        work.split_later("T3");
        work.split_later("T3");
        assert_eq!(work.replan.as_ref().unwrap().then_split, ["T3"]);
        work.drop_replan("Luis", false, Timestamp(7)).unwrap();
        let next = work.replan.as_ref().expect("the split is asked");
        assert_eq!(next.split_of.as_deref(), Some("T3"));
        assert!(next.then_split.is_empty());
    }

    #[test]
    fn a_round_that_was_building_when_a_change_was_asked_is_not_the_architects() {
        let mut work = started_with_a_plan();
        work.begin_round(Timestamp(6)).unwrap();
        work.request_replan("filter", "Luis", false, Timestamp(7)).unwrap();
        assert!(!work.architects_are_planning(), "that round was building");
        work.rounds.last_mut().unwrap().started_at = Timestamp(7);
        assert!(work.architects_are_planning());
    }

    fn new_work() -> NewWork {
        NewWork {
            tenant: TenantId::local(),
            title: "Fix the limit".into(),
            goal: "Make the rate limit count per user, and keep the tests green.".into(),
            criteria: vec!["cargo test passes".into()],
            kind: WorkKind::Software,
            conversation: None,
            plan: None,
            envelope: envelope(),
            approved_by: "Luis".into(),
        }
    }

    fn work() -> Work {
        Work::new(new_work(), Timestamp(1000)).unwrap()
    }

    fn outcome(cost: u64, ms: u64) -> RoundOutcome {
        RoundOutcome {
            state: RoundState::Done,
            cost_micros: cost,
            active_ms: ms,
            summary: Some("did it".into()),
            failure: None,
            progress: true,
        }
    }

    #[test]
    fn a_new_piece_of_work_is_planned_with_the_envelope_that_was_approved_and_nothing_spent() {
        let w = work();
        assert_eq!(w.status, WorkStatus::Planned);
        assert!(w.envelope_is_approved() && w.envelope_hash == envelope().hash());
        assert_eq!(w.remaining(), Remaining { cost_micros: 2_000_000, active_ms: 3_600_000, rounds: 3 });
        assert_eq!(w.exhausted(), None);
        let make = |f: &dyn Fn(&mut NewWork)| {
            let mut n = new_work();
            f(&mut n);
            Work::new(n, Timestamp(1))
        };
        assert!(make(&|n| n.title = "  ".into()).is_err());
        assert!(make(&|n| n.goal = "x".repeat(MAX_GOAL + 1)).is_err());
        assert!(make(&|n| n.criteria = vec!["x".into(); MAX_CRITERIA + 1]).is_err());
        assert!(make(&|n| n.approved_by = "".into()).is_err(), "somebody approved it");
        assert!(
            make(&|n| n.envelope.access.push("git-push:origin/main".into())).is_err(),
            "an envelope that could not be approved"
        );
        assert!(make(&|n| n.goal = "a\u{7}b".into()).is_err());
    }

    #[test]
    fn a_piece_of_work_whose_envelope_was_edited_does_not_start_a_round() {
        let mut w = work();
        w.envelope.max_cost_micros += 1;
        assert!(!w.envelope_is_approved());
        assert!(w.begin_round(Timestamp(2000)).unwrap_err().to_string().contains("not the one that was approved"));
    }

    #[test]
    fn rounds_are_numbered_one_at_a_time_and_what_they_cost_is_spent_from_the_envelope() {
        let mut w = work();
        assert_eq!(w.begin_round(Timestamp(2000)).unwrap(), 1);
        assert_eq!(w.status, WorkStatus::Running);
        assert!(w.begin_round(Timestamp(2001)).is_err(), "a round is still running");
        w.attach_execution(1, ExecutionId::new()).unwrap();
        assert!(w.attach_execution(1, ExecutionId::new()).is_err(), "a round has one run");
        w.finish_round(1, outcome(500_000, 600_000), Timestamp(3000)).unwrap();
        assert!(
            w.finish_round(1, outcome(500_000, 600_000), Timestamp(3001)).is_err(),
            "a late report cannot spend twice"
        );
        assert_eq!(w.remaining(), Remaining { cost_micros: 1_500_000, active_ms: 3_000_000, rounds: 2 });
        assert_eq!(w.begin_round(Timestamp(4000)).unwrap(), 2);
        assert!(
            w.finish_round(2, RoundOutcome { state: RoundState::Running, ..outcome(0, 0) }, Timestamp(5000)).is_err()
        );
        let failed =
            RoundOutcome { state: RoundState::Failed, failure: Some("the model refused".into()), ..outcome(100, 10) };
        w.finish_round(2, failed, Timestamp(5000)).unwrap();
        assert_eq!(w.rounds[1].failure.as_deref(), Some("the model refused"));
        assert!(w.finish_round(9, outcome(0, 0), Timestamp(6000)).is_err());
    }

    #[test]
    fn no_round_starts_when_a_limit_is_spent_and_the_first_one_spent_is_named() {
        for (cost, ms, rounds, want) in
            [(2_000_000u64, 0u64, 1usize, Spent::Cost), (0, 3_600_000, 1, Spent::Time), (0, 0, 3, Spent::Rounds)]
        {
            let mut w = work();
            for n in 0..rounds {
                w.begin_round(Timestamp(10 + n as i64)).unwrap();
                let share = |total: u64| if n == 0 { total } else { 0 };
                w.finish_round(n as u32 + 1, outcome(share(cost), share(ms)), Timestamp(20 + n as i64)).unwrap();
            }
            assert_eq!(w.exhausted(), Some(want));
            assert!(w.begin_round(Timestamp(99)).is_err(), "{want:?}");
        }
    }

    #[test]
    fn the_statuses_move_only_the_ways_the_table_says_and_what_ended_can_be_continued() {
        use WorkStatus::*;
        let all = [Planned, Running, WaitingYou, Paused, Done, Failed, Stopped];
        let allowed: &[(WorkStatus, WorkStatus)] = &[
            (Planned, Running),
            (Planned, Stopped),
            (Running, Running),
            (Running, WaitingYou),
            (Running, Paused),
            (Running, Done),
            (Running, Failed),
            (Running, Stopped),
            (WaitingYou, Running),
            (WaitingYou, Paused),
            (WaitingYou, Failed),
            (WaitingYou, Stopped),
            (Paused, Running),
            (Paused, Stopped),
            (Done, Running),
            (Failed, Running),
            (Stopped, Running),
        ];
        for from in all {
            for to in all {
                assert_eq!(from.may_become(to), allowed.contains(&(from, to)), "{from:?} -> {to:?}");
            }
        }
        let mut w = work();
        assert!(w.become_(WorkStatus::Done, None, Timestamp(5)).is_err(), "planned work is not done");
        w.become_(WorkStatus::Stopped, Some("not now".into()), Timestamp(6)).unwrap();
        assert_eq!(w.note.as_deref(), Some("not now"));
        w.begin_round(Timestamp(7)).unwrap();
        assert_eq!(w.status, WorkStatus::Running, "continued from stopped");
        for status in all {
            assert_eq!(WorkStatus::parse(status.as_str()), Some(status));
        }
        for kind in [WorkKind::Software, WorkKind::Research, WorkKind::Automation, WorkKind::Other] {
            assert_eq!(WorkKind::parse(kind.as_str()), Some(kind));
        }
    }

    #[test]
    fn a_question_is_answered_once_by_a_person_with_its_own_hash_and_the_next_round_waits_for_it() {
        let mut w = work();
        w.begin_round(Timestamp(10)).unwrap();
        let id = w.ask(1, "Which database?", &["postgres".into(), "sqlite".into()], Timestamp(11)).unwrap();
        w.finish_round(1, outcome(10, 10), Timestamp(12)).unwrap();
        w.become_(WorkStatus::WaitingYou, None, Timestamp(12)).unwrap();
        let hash = w.decisions[0].hash.clone();
        assert!(w.begin_round(Timestamp(13)).is_err(), "the question is open");
        assert!(w.answer(id, &hash, "sqlite", "Luis", true, Timestamp(14)).is_err(), "no automatic answer");
        assert!(w.answer(id, &"0".repeat(64), "sqlite", "Luis", false, Timestamp(14)).is_err(), "not this question");
        assert!(w.answer(id, &hash, "mysql", "Luis", false, Timestamp(14)).is_err(), "not one of the options");
        assert!(w.answer(id, &hash, "sqlite", " ", false, Timestamp(14)).is_err(), "somebody answers");
        assert!(w.answer(7, &hash, "sqlite", "Luis", false, Timestamp(14)).is_err());
        w.answer(id, &hash, "sqlite", "Luis", false, Timestamp(15)).unwrap();
        assert!(w.answer(id, &hash, "postgres", "Luis", false, Timestamp(16)).is_err(), "answered once");
        assert_eq!(w.decisions[0].answered_by.as_deref(), Some("Luis"));
        assert!(w.open_decisions().is_empty());
        assert_eq!(w.begin_round(Timestamp(17)).unwrap(), 2);
        // Two questions with the same words are different questions.
        let other = w.ask(2, "Which database?", &["postgres".into(), "sqlite".into()], Timestamp(18)).unwrap();
        assert_ne!(w.decisions[1].hash, hash);
        assert_eq!(other, 2);
        assert!(w.ask(2, "x", &["a".into(), "a".into()], Timestamp(19)).is_err());
        assert!(w.ask(2, "x", &vec!["o".to_string(); MAX_OPTIONS + 1], Timestamp(19)).is_err());
        assert!(w.ask(2, "  ", &[], Timestamp(19)).is_err());
        // Free text when no option is offered.
        let free = w.ask(2, "What name?", &[], Timestamp(20)).unwrap();
        let hash = w.decisions[2].hash.clone();
        w.answer(free, &hash, "orion", "Luis", false, Timestamp(21)).unwrap();
    }

    fn activity(id: u32, owner: Option<&str>, depends_on: &[u32]) -> Activity {
        Activity {
            id,
            title: format!("Part {id}"),
            owner: owner.map(str::to_string),
            status: ActivityStatus::Todo,
            depends_on: depends_on.to_vec(),
            note: None,
        }
    }

    #[test]
    fn activities_depend_only_on_each_other_in_a_line_and_belong_to_agents_of_the_work() {
        let mut w = work();
        let good =
            vec![activity(1, Some("coder"), &[]), activity(2, Some("reviewer"), &[1]), activity(3, None, &[1, 2])];
        w.set_activities(good, Timestamp(5)).unwrap();
        assert_eq!(w.activities.len(), 3);
        for (bad, why) in [
            (vec![activity(1, None, &[1])], "itself"),
            (vec![activity(1, None, &[9])], "not in the list"),
            (vec![activity(1, None, &[2]), activity(2, None, &[1])], "a circle"),
            (vec![activity(1, None, &[]), activity(1, None, &[])], "a number twice"),
            (vec![activity(0, None, &[])], "number zero"),
            (vec![activity(1, Some("stranger"), &[])], "an agent the work does not have"),
            (vec![Activity { title: " ".into(), ..activity(1, None, &[]) }], "no title"),
        ] {
            assert!(w.set_activities(bad, Timestamp(6)).is_err(), "{why}");
        }
        assert_eq!(w.activities.len(), 3, "a refused list changes nothing");
        let too_many = (1..=MAX_ACTIVITIES as u32 + 1).map(|i| activity(i, None, &[])).collect();
        assert!(w.set_activities(too_many, Timestamp(7)).is_err());
    }

    #[test]
    fn the_envelope_is_widened_only_by_a_valid_one_that_is_not_below_what_was_used_and_each_change_is_kept() {
        let mut w = work();
        w.begin_round(Timestamp(10)).unwrap();
        w.finish_round(1, outcome(1_500_000, 1_800_000), Timestamp(11)).unwrap();
        let wider = Envelope { max_cost_micros: 5_000_000, max_rounds: 6, ..envelope() };
        let before = w.envelope_hash.clone();
        w.extend(wider.clone(), "Luis", Timestamp(12)).unwrap();
        assert_ne!(w.envelope_hash, before);
        assert!(w.envelope_is_approved());
        assert_eq!(w.extensions.len(), 1);
        assert_eq!((w.extensions[0].from.clone(), w.extensions[0].to.clone()), (before, w.envelope_hash.clone()));
        assert!(w.extend(wider.clone(), "Luis", Timestamp(13)).is_err(), "that is the envelope it has");
        let below = Envelope { max_cost_micros: 1_000_000, ..wider.clone() };
        assert!(w.extend(below, "Luis", Timestamp(13)).is_err(), "below what was spent");
        assert!(w.extend(Envelope { max_rounds: 0, ..wider.clone() }, "Luis", Timestamp(13)).is_err());
        let mut loose = wider.clone();
        loose.access.push("git-push:origin/main".into());
        assert!(w.extend(loose, "Luis", Timestamp(13)).is_err(), "it must be one that could be approved");
        assert!(w.extend(Envelope { max_rounds: 7, ..wider }, "", Timestamp(13)).is_err(), "somebody approves it");
        assert_eq!(w.remaining().cost_micros, 3_500_000);
    }

    fn proof(code: i32) -> Evidence {
        Evidence {
            call_id: "call-1".into(),
            command: vec!["npm".into(), "test".into()],
            exit_code: code,
            at: Timestamp(9),
        }
    }

    #[test]
    fn a_problem_has_a_life_and_is_verified_only_by_a_command_that_passed_after_the_fix() {
        let mut w = work();
        let id = w
            .record_problem(
                2,
                NewProblem {
                    text: "login accepts any password".into(),
                    severity: Severity::Critical,
                    owner: Some("backend".into()),
                    cause: None,
                },
                Timestamp(5),
            )
            .unwrap();
        assert_eq!(id, 1);
        assert_eq!(w.problems[0].status, ProblemStatus::Open);
        assert_eq!(w.problems[0].severity, Severity::Critical);
        let change = |c: ProblemChange| w.clone().change_problem(c, Timestamp(6));
        // A fix is said before it is fixed, and proof comes from a run that passed.
        assert!(change(ProblemChange { id, status: Some(ProblemStatus::Fixed), ..Default::default() }).is_err());
        assert!(
            change(ProblemChange {
                id,
                fix: Some("compare hashes".into()),
                status: Some(ProblemStatus::Verified),
                ..Default::default()
            })
            .is_err(),
            "no retest"
        );
        assert!(
            change(ProblemChange {
                id,
                fix: Some("compare hashes".into()),
                status: Some(ProblemStatus::Verified),
                retest: Some(proof(1)),
                ..Default::default()
            })
            .is_err(),
            "a retest that failed proves nothing"
        );
        assert!(
            change(ProblemChange { id: 7, status: Some(ProblemStatus::Open), ..Default::default() }).is_err(),
            "no such problem"
        );
        assert!(change(ProblemChange { id: 0, status: Some(ProblemStatus::Open), ..Default::default() }).is_err());
        assert!(
            change(ProblemChange { id, status: Some(ProblemStatus::WontFix), ..Default::default() }).is_err(),
            "says why"
        );

        w.change_problem(
            ProblemChange {
                id,
                status: Some(ProblemStatus::Investigating),
                cause: Some("plain comparison".into()),
                ..Default::default()
            },
            Timestamp(6),
        )
        .unwrap();
        w.change_problem(
            ProblemChange {
                id,
                fix: Some("compare hashes".into()),
                status: Some(ProblemStatus::Fixed),
                ..Default::default()
            },
            Timestamp(7),
        )
        .unwrap();
        let status = w
            .change_problem(
                ProblemChange {
                    id,
                    status: Some(ProblemStatus::Verified),
                    retest: Some(proof(0)),
                    ..Default::default()
                },
                Timestamp(8),
            )
            .unwrap();
        assert_eq!(status, ProblemStatus::Verified);
        assert_eq!(w.problems[0].retest.as_ref().map(|e| e.exit_code), Some(0));
        // A different fix is not proved by the old retest.
        let again = w
            .change_problem(ProblemChange { id, fix: Some("use scrypt".into()), ..Default::default() }, Timestamp(9))
            .unwrap();
        assert_eq!(again, ProblemStatus::Fixed, "it has to be proved again");
        assert!(w.problems[0].retest.is_none());
    }

    #[test]
    fn what_a_person_reported_is_not_set_aside_or_made_smaller_by_the_team() {
        // Seen in a real run: the coordinator marked the person's high problem `wont_fix` to get its hand-over through.
        let mut w = work();
        let now = Timestamp(10);
        let new = NewProblem { text: "A fake error shows".into(), severity: Severity::High, ..Default::default() };
        let id = w.record_outside_problem(1, new, now).unwrap();
        let set = |status| ProblemChange {
            id,
            status: Some(status),
            cause: Some("Not worth it".into()),
            ..Default::default()
        };
        let refused = w.change_problem(set(ProblemStatus::WontFix), now).unwrap_err().to_string();
        assert!(refused.contains("person"), "{refused}");
        let smaller = ProblemChange { id, severity: Some(Severity::Low), ..Default::default() };
        assert!(w.change_problem(smaller, now).is_err());
        assert_eq!(w.problems_in_the_way().len(), 1);
        // The team still works on it, and the person, who reported it, may leave it as it is.
        w.change_problem(ProblemChange { id, status: Some(ProblemStatus::Investigating), ..Default::default() }, now)
            .unwrap();
        assert!(w.set_problem_aside(id, "", "Luis", now).is_err(), "with a reason");
        assert!(w.set_problem_aside(id, "Fine for now", "agent:coder", now).is_err(), "by a person");
        w.set_problem_aside(id, "Fine for now", "Luis", now).unwrap();
        assert!(w.problems_in_the_way().is_empty());
        assert!(w.set_problem_aside(99, "Fine", "Luis", now).is_err());
        // What a person decided stays decided: the team does not reopen it, and does not rewrite who left it or why.
        let reopen = ProblemChange { id, status: Some(ProblemStatus::Open), ..Default::default() };
        assert!(w.change_problem(reopen, now).is_err());
        let rewrite = ProblemChange { id, cause: Some("Set aside by you: ship it".into()), ..Default::default() };
        assert!(w.change_problem(rewrite, now).is_err());
        assert!(w.problems[0].cause.as_deref().is_some_and(|c| c.contains("Fine for now")));
        // What the team found itself it may still leave as it is, and an older record reads as not from outside.
        let own = w
            .record_problem(1, NewProblem { text: "x".into(), severity: Severity::High, ..Default::default() }, now)
            .unwrap();
        w.change_problem(
            ProblemChange {
                id: own,
                status: Some(ProblemStatus::WontFix),
                cause: Some("by design".into()),
                ..Default::default()
            },
            now,
        )
        .unwrap();
        assert!(!serde_json::to_string(&w.problems[1]).unwrap().contains("outside"));
    }

    #[test]
    fn a_full_list_of_problems_never_drops_one_that_stands_in_the_way_of_a_hand_over() {
        let new = |text: &str, severity| NewProblem { text: text.into(), severity, ..NewProblem::default() };
        let mut w = work();
        w.record_problem(1, new("the critical one", Severity::Critical), Timestamp(0)).unwrap();
        w.record_problem(1, new("a low one", Severity::Low), Timestamp(1)).unwrap();
        for n in 2..MAX_PROBLEMS {
            w.record_problem(1, new(&format!("high {n}"), Severity::High), Timestamp(n as i64)).unwrap();
        }
        assert_eq!(w.problems.len(), MAX_PROBLEMS);
        // A full list gives up a low problem before anything else, and the open critical one is still there and still in the way.
        w.record_problem(1, new("one more high", Severity::High), Timestamp(500)).unwrap();
        assert_eq!(w.problems.len(), MAX_PROBLEMS);
        assert!(w.problems.iter().all(|p| p.text != "a low one"));
        assert!(w.problems_in_the_way().iter().any(|p| p.text == "the critical one"));
        // With nothing left that may go, the new problem is refused and nothing is lost.
        let before: Vec<u32> = w.problems.iter().map(|p| p.id).collect();
        assert!(w.record_problem(1, new("too many", Severity::Low), Timestamp(501)).is_err());
        assert_eq!(w.problems.iter().map(|p| p.id).collect::<Vec<_>>(), before);
        // A closed one goes first.
        let id = w.problems[3].id;
        w.change_problem(
            ProblemChange {
                id,
                status: Some(ProblemStatus::WontFix),
                cause: Some("by design".into()),
                ..Default::default()
            },
            Timestamp(502),
        )
        .unwrap();
        w.record_problem(1, new("room again", Severity::Critical), Timestamp(503)).unwrap();
        assert!(w.problems.iter().all(|p| p.id != id));
    }

    #[test]
    fn problems_deliverables_and_the_copy_are_kept_within_their_limits() {
        let mut w = work();
        for n in 0..MAX_PROBLEMS + 5 {
            w.report_problem(1, &format!("problem {n}"), Timestamp(n as i64)).unwrap();
        }
        assert_eq!(
            (w.problems.len(), w.problems[0].text.as_str()),
            (MAX_PROBLEMS, "problem 5"),
            "the oldest goes first"
        );
        assert!(w.report_problem(1, "  ", Timestamp(1)).is_err());
        let copy = Workspace {
            repository: "/r".into(),
            copy: "/c".into(),
            branch: "ranzip/work-x-1".into(),
            base: "a".repeat(40),
            dirty: true,
        };
        w.set_workspace(copy.clone(), Timestamp(1)).unwrap();
        assert!(w.set_workspace(copy, Timestamp(2)).is_err(), "one copy for a piece of work");
        let deliverable = |summary: &str, proofs: usize| WorkDeliverable {
            summary: summary.into(),
            evidence: (0..proofs)
                .map(|n| Evidence {
                    call_id: format!("c{n}"),
                    command: vec!["cargo".into(), "test".into()],
                    exit_code: 0,
                    at: Timestamp(1),
                })
                .collect(),
            tip: Some("b".repeat(40)),
            files_changed: 2,
            added: 10,
            removed: 3,
            at: Timestamp(5),
            delivered_at: None,
        };
        assert!(w.set_deliverable(deliverable("  ", 1), Timestamp(5)).is_err());
        assert!(w.set_deliverable(deliverable("done", MAX_EVIDENCE + 1), Timestamp(5)).is_err());
        w.set_deliverable(deliverable("done", 2), Timestamp(5)).unwrap();
        assert_eq!(w.deliverable.as_ref().unwrap().evidence.len(), 2);
    }

    #[test]
    fn a_round_starts_only_from_a_state_the_caller_expected_and_only_for_a_round_that_is_running() {
        let mut w = work();
        w.become_(WorkStatus::Paused, None, Timestamp(2)).unwrap_err();
        w.begin_round(Timestamp(3)).unwrap();
        w.finish_round(1, outcome(1, 1), Timestamp(4)).unwrap();
        // A person paused it while the next round was being decided: that decision does not overrule the pause.
        w.become_(WorkStatus::Paused, None, Timestamp(5)).unwrap();
        assert!(w.begin_round_from(&[WorkStatus::Running], Timestamp(6)).is_err());
        assert_eq!(w.status, WorkStatus::Paused);
        assert!(w.begin_round_from(&[WorkStatus::Paused, WorkStatus::Stopped], Timestamp(7)).is_ok());
        // The run of a round that already ended is not attached.
        w.finish_round(2, outcome(1, 1), Timestamp(8)).unwrap();
        assert!(w.attach_execution(2, ExecutionId::new()).unwrap_err().to_string().contains("over"));
    }

    #[test]
    fn what_was_handed_over_is_not_the_deliverable_of_the_next_round() {
        let mut w = work();
        w.begin_round(Timestamp(3)).unwrap();
        let handed = WorkDeliverable {
            summary: "first".into(),
            evidence: vec![],
            tip: None,
            files_changed: 0,
            added: 0,
            removed: 0,
            at: Timestamp(4),
            delivered_at: None,
        };
        w.set_deliverable(handed, Timestamp(4)).unwrap();
        w.finish_round(1, outcome(1, 1), Timestamp(5)).unwrap();
        w.become_(WorkStatus::Done, None, Timestamp(6)).unwrap();
        w.begin_round(Timestamp(7)).unwrap();
        assert!(w.deliverable.is_none(), "a work that is continued has to hand over again");
    }

    #[test]
    fn a_secret_in_what_is_written_never_gets_into_the_record() {
        let mut w = work();
        w.begin_round(Timestamp(10)).unwrap();
        let token = "ghp_abcdefghijklmnopqrstuvwxyz0123456789";
        w.report_problem(1, &format!("it printed {token}"), Timestamp(11)).unwrap();
        w.ask(1, &format!("Use {token}?"), &[], Timestamp(12)).unwrap();
        let failed = RoundOutcome {
            state: RoundState::Failed,
            summary: Some(format!("saw {token}")),
            failure: Some(format!("because of {token}")),
            ..outcome(1, 1)
        };
        w.finish_round(1, failed, Timestamp(13)).unwrap();
        let stored = serde_json::to_string(&w).unwrap();
        assert!(!stored.contains("ghp_abcdefghij"), "{stored}");
    }

    #[test]
    fn the_record_round_trips_and_a_journal_line_is_cleaned_of_secrets_and_cut() {
        let mut w = work();
        w.begin_round(Timestamp(10)).unwrap();
        w.ask(1, "Which?", &["a".into(), "b".into()], Timestamp(11)).unwrap();
        let stored = serde_json::to_string(&w).unwrap();
        assert_eq!(serde_json::from_str::<Work>(&stored).unwrap(), w);
        let line = WorkEvent::new(
            w.id,
            Timestamp(1),
            WorkEventKind::Note,
            "token ghp_abcdefghijklmnopqrstuvwxyz0123456789 and\u{7} more",
        );
        assert!(!line.text.contains("ghp_abcdefghij") && !line.text.contains('\u{7}'), "{}", line.text);
        assert!(
            WorkEvent::new(w.id, Timestamp(1), WorkEventKind::Note, &"x".repeat(5000)).text.chars().count()
                <= MAX_TEXT / 2
        );
        assert_eq!(line.seq, 0, "the store gives the place");
    }

    fn walk(path: &str) -> crate::proof::ProofKind {
        crate::proof::ProofKind::Browser {
            app: crate::proof::AppSpec {
                program: "node".into(),
                args: vec!["server.js".into()],
                cwd: None,
                ready_seconds: None,
            },
            path: path.into(),
            viewport: None,
            steps: Vec::new(),
            expect: vec!["Welcome".into()],
        }
    }

    fn passed(tree: &str) -> crate::proof::ProofRun {
        crate::proof::ProofRun {
            passed: true,
            tree: tree.into(),
            at: Timestamp(5),
            detail: "ok".into(),
            images: Vec::new(),
        }
    }

    #[test]
    fn a_criterion_is_proved_only_by_a_proof_that_passed_on_the_tree_being_handed_over_or_by_a_person_by_name() {
        let mut w = work();
        let now = Timestamp(9);
        let criteria: Vec<String> = ["R1.1", "R1.2", "R2.1"].map(str::to_string).to_vec();
        let screens = vec!["login.html".to_string()];
        let gaps = w.proof_gaps(&criteria, &screens, "tip1");
        assert_eq!(gaps.len(), 4, "{gaps:?}");
        assert!(gaps[0].contains("R1.1 has no proof") && gaps[3].contains("login.html has no proof"));
        // The same walk given for another criterion is one proof of both.
        let one = w.put_proof(vec!["R1.1".into()], walk("/"), now).unwrap();
        assert_eq!(w.put_proof(vec!["R1.2".into()], walk("/"), now).unwrap(), one);
        assert_eq!(w.proofs.len(), 1);
        assert_eq!(w.proofs[0].criteria, ["R1.1", "R1.2"]);
        // A proof that was never run, or ran on another tree, or failed, proves nothing.
        assert!(
            w.proof_gaps(&criteria, &[], "tip1")[0].contains("has a proof that does not hold")
                || w.proof_gaps(&criteria, &[], "tip1")[0].contains("R1.1")
        );
        w.record_run(one, passed("tip0"), now).unwrap();
        assert!(w.proof_gaps(&criteria[..2], &[], "tip1").iter().all(|g| g.contains("does not hold")));
        let mut failed = passed("tip1");
        failed.passed = false;
        w.record_run(one, failed, now).unwrap();
        assert_eq!(w.proof_gaps(&criteria[..2], &[], "tip1").len(), 2);
        w.record_run(one, passed("tip1"), now).unwrap();
        assert_eq!(w.proof_gaps(&criteria[..2], &[], "tip1"), Vec::<String>::new());
        assert_eq!(w.proof_gaps(&criteria[..2], &[], "tip2").len(), 2, "a later tree needs its own run");
        // The latest proof given for a criterion is its proof: a wrong one does not stay in the way.
        let better = crate::proof::ProofKind::Command { program: "ls".into(), args: vec![], cwd: None };
        let two = w.put_proof(vec!["R1.2".into()], better.clone(), now).unwrap();
        assert_eq!(w.proofs[two].criteria, ["R1.2"]);
        assert_eq!(w.proofs[0].criteria, ["R1.1"], "the walk keeps what it still proves");
        w.put_proof(vec!["R1.1".into()], better, now).unwrap();
        assert_eq!(w.proofs.len(), 1, "a proof left with no criterion goes");
        assert_eq!(w.proofs[0].criteria, ["R1.2", "R1.1"]);
        w.record_run(0, passed("tip1"), now).unwrap();
        // A review counts when it is of this commit, by someone who wrote none of it, and approves.
        let review = |who: &str, tree: &str, approved: bool| crate::code_review::CodeReview {
            reviewer: who.into(),
            tree: tree.into(),
            approved,
            summary: "Looked.".into(),
            findings: vec![],
            at: now,
        };
        let authors = vec!["coder".to_string(), "coordinator".to_string()];
        assert!(w.review_gap("tip1", &authors).unwrap().contains("nobody"));
        w.record_review(review("coder", "tip1", true), now).unwrap();
        assert!(w.review_gap("tip1", &authors).is_some(), "the author's own review is nothing");
        w.record_review(review("reviewer", "tip0", true), now).unwrap();
        assert!(w.review_gap("tip1", &authors).unwrap().contains("older"));
        w.record_review(review("reviewer", "tip1", false), now).unwrap();
        assert!(w.review_gap("tip1", &authors).unwrap().contains("asked for changes"));
        w.record_review(review("reviewer", "tip1", true), now).unwrap();
        assert_eq!(w.review_gap("tip1", &authors), None, "a later review of the same commit replaces the earlier");
        assert!(
            w.review_gap("tip1", &["reviewer".to_string(), "coder".to_string()]).is_some(),
            "an author found out afterwards takes the review away"
        );
        // R2.1 can be accepted by a person, by name and only by name.
        assert!(
            w.accept("R2.1 and R2.2", "Ana", now).is_err()
                && w.accept("", "Ana", now).is_err()
                && w.accept("R2.1", " ", now).is_err()
        );
        w.accept("R2.1", "Ana", now).unwrap();
        w.accept("R2.1", "Bruno", now).unwrap();
        assert_eq!(w.acceptances.len(), 1, "the first person to accept it stays on the record");
        assert_eq!(w.acceptances[0].by, "Ana");
        assert_eq!(w.proof_gaps(&criteria, &[], "tip1"), Vec::<String>::new());
        // A screen is proved by its own proof, on the same tree.
        let screen = crate::proof::ScreenProof {
            screen: "login.html".into(),
            app: crate::proof::AppSpec { program: "node".into(), args: vec![], cwd: None, ready_seconds: None },
            path: "/login".into(),
            viewport: Some("mobile".into()),
            steps: vec![],
            last: None,
        };
        let at = w.put_screen_proof(screen.clone(), now).unwrap();
        assert!(w.proof_gaps(&[], &screens, "tip1")[0].contains("was not found"));
        w.record_screen_run(at, passed("tip1"), now).unwrap();
        assert!(w.proof_gaps(&[], &screens, "tip1").is_empty());
        // A screen no comparison can settle is accepted by a person by its name, as a criterion is.
        let mut by_hand = w.clone();
        by_hand.screen_proofs.clear();
        assert!(!by_hand.proof_gaps(&[], &screens, "tip1").is_empty());
        by_hand.accept("login.html", "Ana", now).unwrap();
        assert!(by_hand.proof_gaps(&[], &screens, "tip1").is_empty());
        for bad in ["../x.html", "a/b.html", "x.txt", ".html", "a\\b.html"] {
            assert!(by_hand.accept(bad, "Ana", now).is_err(), "{bad}");
        }
        // Giving the screen's proof again starts it over: what the old one found says nothing of the new one.
        w.put_screen_proof(crate::proof::ScreenProof { path: "/signin".into(), ..screen }, now).unwrap();
        assert_eq!(w.screen_proofs.len(), 1);
        assert!(w.screen_proofs[0].last.is_none());
        for bad in ["../x.html", "a/b.html", "", "a\\b.html"] {
            let wrong = crate::proof::ScreenProof { screen: bad.into(), ..w.screen_proofs[0].clone() };
            assert!(w.put_screen_proof(wrong, now).is_err(), "{bad:?}");
        }
        assert!(
            w.put_proof(vec![], walk("/"), now).is_err() && w.put_proof(vec!["R1".into()], walk("/"), now).is_err()
        );
        assert!(w.record_run(9, passed("t"), now).is_err());
        // What is kept reads back, and a work written before proofs reads with none and writes none.
        let json = serde_json::to_string(&w).unwrap();
        assert_eq!(serde_json::from_str::<Work>(&json).unwrap().proofs, w.proofs);
        let fresh = serde_json::to_string(&work()).unwrap();
        assert!(!fresh.contains("proofs") && !fresh.contains("acceptances"));
    }
}
