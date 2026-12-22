//! Choosing a model for an activity, and deciding whether a failed one is tried again on a stronger class (ADR-0098).
//!
//! Both are pure: the caller gathers the facts (which models are allowed and what they cost, what past work shows, what has been spent)
//! and this module only decides, so every rule can be tested with a table. The choice **only narrows**: it returns a model from the
//! list it was given, which the caller has already cut down to what the agent, the run that asked it and the policy allow. A model
//! that is not on that list is never returned; with none usable it gives back the agent's own model and says so.

use serde::{Deserialize, Serialize};

use crate::allocation::{ActivityKind, ActivityProfile, AllocationPolicy, Degree, ModelClass, Rank};
use crate::execution::{FailureKind, LimitKind};

/// The share of choices, in percent, that try one class cheaper than the rule says so that the cheaper class is measured. Which
/// choices is decided by a number the caller derives from the task, so the same task always gets the same answer.
pub const EXPLORE_PERCENT: u32 = 5;
/// How many recent samples a class or a model needs before the record changes a choice.
pub const MIN_STAT_SAMPLES: u32 = 5;
/// The share of first-time successes at which a cheaper class is used.
pub const STEP_DOWN_SUCCESS: f64 = 0.9;
/// The share of first-time successes below which a model is skipped.
pub const SKIP_BELOW_SUCCESS: f64 = 0.5;
/// A child's share of money is spread over at least this many calls of the model it gets.
pub const CALLS_PER_SHARE: u64 = 3;

/// A model that may be used, as the caller sees it.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelOption {
    /// What the router resolves: `provider/model`.
    pub selector: String,
    /// Its class.
    pub class: ModelClass,
    /// What a typical call costs, in millionths of a dollar, when the price is known.
    pub call_cost_micros: Option<u64>,
}

/// Where the models that may be used come from: the router. Kept as a trait so allocation can be given to the workforce without it
/// knowing about providers.
pub trait ModelCatalog: Send + Sync {
    /// The models a task could be given: connected, enabled and allowed by `allowed` (empty means any), cheapest known price first.
    fn usable_models(&self, allowed: &[String]) -> Vec<ModelOption>;
}

/// What past work shows about a class on a kind of activity.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ClassStat {
    /// The class.
    pub class: ModelClass,
    /// The kind of activity.
    pub kind: ActivityKind,
    /// How hard it was.
    pub complexity: Degree,
    /// How many recent tasks.
    pub samples: u32,
    /// How many of them were right the first time.
    pub first_try_ok: u32,
}

/// What past work shows about one model on a kind of activity.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ModelStat {
    /// The model, as the router resolves it.
    pub selector: String,
    /// The kind of activity.
    pub kind: ActivityKind,
    /// How many recent tasks.
    pub samples: u32,
    /// How many of them were right the first time.
    pub first_try_ok: u32,
}

fn rate(ok: u32, samples: u32) -> f64 {
    if samples == 0 { 0.0 } else { f64::from(ok.min(samples)) / f64::from(samples) }
}

/// The record of a class on a kind and complexity of task: every entry that matches, added up, so that the answer does not depend on
/// how the entries came or on a repeated one.
fn class_record(stats: &[ClassStat], class: ModelClass, kind: ActivityKind, complexity: Degree) -> (u32, u32) {
    stats
        .iter()
        .filter(|s| s.class == class && s.kind == kind && s.complexity == complexity)
        .fold((0u32, 0u32), |(n, ok), s| {
            (n.saturating_add(s.samples), ok.saturating_add(s.first_try_ok.min(s.samples)))
        })
}

/// Why a choice came out as it did. Typed, recorded on the task and shown, never free text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "why", rename_all = "snake_case")]
pub enum Why {
    /// Allocation is off: the agent's own model.
    Off,
    /// The worker's own model was used.
    WorkerModel,
    /// The class came from the structure of the project or the work.
    StructureClass,
    /// The class came from the worker.
    WorkerClass,
    /// The class came from the worker's rank.
    Rank {
        /// The rank.
        rank: Rank,
    },
    /// The task is hard or risky: one class up.
    Raised,
    /// The task is easy and safe: one class down.
    Lowered,
    /// A stronger class was asked for because an attempt failed.
    Escalated,
    /// The policy's highest class held it down.
    PolicyCap,
    /// The week's money for advanced models is spent.
    AdvancedBudget,
    /// The share of money the task has is too small for the class.
    Share,
    /// A cheaper class has done this kind of task right the first time often enough.
    LearnedStepDown {
        /// The share, in percent.
        success_percent: u32,
    },
    /// A model that did this kind of task badly was skipped.
    SkippedModel {
        /// The model.
        selector: String,
    },
    /// This choice tries a cheaper class so that it is measured.
    Explored,
    /// The policy listed the model.
    Listed,
    /// No allowed model of the class: the nearest class that has one.
    NearestClass,
    /// No allowed model at all: the agent's own.
    NoModel,
}

impl Why {
    /// A short code for events and metadata.
    pub fn code(&self) -> &'static str {
        match self {
            Why::Off => "off",
            Why::WorkerModel => "worker_model",
            Why::StructureClass => "structure_class",
            Why::WorkerClass => "worker_class",
            Why::Rank { .. } => "rank",
            Why::Raised => "raised",
            Why::Lowered => "lowered",
            Why::Escalated => "escalated",
            Why::PolicyCap => "policy_cap",
            Why::AdvancedBudget => "advanced_budget",
            Why::Share => "share",
            Why::LearnedStepDown { .. } => "learned_step_down",
            Why::SkippedModel { .. } => "skipped_model",
            Why::Explored => "explored",
            Why::Listed => "listed",
            Why::NearestClass => "nearest_class",
            Why::NoModel => "no_model",
        }
    }
}

/// What the choice is made from.
#[derive(Clone, Debug)]
pub struct AllocationInput<'a> {
    /// What the delegating agent said about the task.
    pub profile: ActivityProfile,
    /// The rank of whoever does the task.
    pub rank: Rank,
    /// The worker's class, when it has one.
    pub worker_class: Option<ModelClass>,
    /// The worker's preferred model, when it has one.
    pub worker_model: Option<&'a str>,
    /// The class the structure of the project or the work gives this member, when there is one.
    pub structure_class: Option<ModelClass>,
    /// The agent's own model: what is used when nothing else can be.
    pub agent_default: &'a str,
    /// The policy.
    pub policy: &'a AllocationPolicy,
    /// The models that may be used, already cut down to what is allowed.
    pub models: &'a [ModelOption],
    /// What past work shows about each class.
    pub class_stats: &'a [ClassStat],
    /// What past work shows about each model.
    pub model_stats: &'a [ModelStat],
    /// What the advanced models cost this week, in millionths of a dollar.
    pub advanced_spent_micros: u64,
    /// The money the task has, in millionths of a dollar, when it is limited.
    pub share_micros: Option<u64>,
    /// A number from 0 to 99 made from the task, for the exploration.
    pub roll: u32,
    /// The least class the choice may have: set when a failed attempt is tried again.
    pub at_least: Option<ModelClass>,
}

/// What was chosen.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choice {
    /// The model, as the router resolves it.
    pub selector: String,
    /// Its class. When `allocated` is false it is only the class that was wanted.
    pub class: ModelClass,
    /// Why, in the order it was decided.
    pub reasons: Vec<Why>,
    /// Whether the model is one of those given (true), or the agent's own because allocation is off or no model could be used (false).
    /// Only an allocated choice is one that escalation may change.
    pub allocated: bool,
}

/// The class the task starts from, before the policy, the money and the record are weighed.
fn wanted_class(input: &AllocationInput<'_>, reasons: &mut Vec<Why>) -> ModelClass {
    let p = input.profile;
    let hard = p.complexity == Degree::High || p.risk == Degree::High;
    let easy = p.complexity == Degree::Low && p.risk == Degree::Low;
    let mut class = if let Some(c) = input.structure_class {
        reasons.push(Why::StructureClass);
        c
    } else if let Some(c) = input.worker_class {
        reasons.push(Why::WorkerClass);
        c
    } else {
        reasons.push(Why::Rank { rank: input.rank });
        // A strategic worker plans and decides with the best; its ordinary tasks do not need it.
        if input.rank == Rank::Strategic && p.kind != ActivityKind::Plan && !hard {
            ModelClass::Standard
        } else {
            input.rank.class()
        }
    };
    if hard {
        if let Some(up) = class.up() {
            class = up;
            reasons.push(Why::Raised);
        }
    } else if easy && let Some(down) = class.down() {
        class = down;
        reasons.push(Why::Lowered);
    }
    class
}

fn option_of(models: &[ModelOption], class: ModelClass) -> impl Iterator<Item = &ModelOption> {
    models.iter().filter(move |m| m.class == class)
}

/// Whether a model's calls fit the money the task has. A model with no known price cannot be shown to fit a limited share, so it does
/// not: its calls would be recorded as free and the limit would never stop it.
fn fits(option: &ModelOption, share: Option<u64>) -> bool {
    match (share, option.call_cost_micros) {
        (Some(share), Some(call)) => call.saturating_mul(CALLS_PER_SHARE) <= share,
        (Some(_), None) => false,
        (None, _) => true,
    }
}

/// Choose a model for a task. Pure; see the module's text for what it promises.
pub fn allocate(input: &AllocationInput<'_>) -> Choice {
    let policy = input.policy;
    let mut reasons = Vec::new();
    if !policy.enabled {
        return Choice {
            selector: input.agent_default.to_string(),
            class: ModelClass::Standard,
            reasons: vec![Why::Off],
            allocated: false,
        };
    }
    let floor = input.at_least;
    // The policy's own lists say which class a model belongs to, whatever the catalogue's tier says.
    let models: Vec<ModelOption> = input
        .models
        .iter()
        .map(|m| {
            let listed = policy.class_models.iter().find(|(_, names)| names.contains(&m.selector)).map(|(c, _)| *c);
            ModelOption { class: listed.unwrap_or(m.class), ..m.clone() }
        })
        .collect();
    // The week's money for the advanced models: once it is spent they are out for every task, a retry included.
    // It is also out when the task's own share could take it past the cap, or when the share is unlimited or the price unknown: the
    // spend of such a task could not be shown to stay under the cap.
    let advanced_blocked = |m: &ModelOption| {
        policy.advanced_weekly_cap_micros.is_some_and(|cap| {
            input.advanced_spent_micros >= cap
                || input.share_micros.is_none_or(|share| input.advanced_spent_micros.saturating_add(share) > cap)
                || m.call_cost_micros.is_none()
        })
    };
    let usable =
        |m: &ModelOption| m.class <= policy.max_class && !(m.class == ModelClass::Advanced && advanced_blocked(m));
    let skipped = |m: &ModelOption| {
        let (mut n, mut ok) = (0u32, 0u32);
        for s in input.model_stats.iter().filter(|s| s.selector == m.selector && s.kind == input.profile.kind) {
            n = n.saturating_add(s.samples);
            ok = ok.saturating_add(s.first_try_ok.min(s.samples));
        }
        n >= MIN_STAT_SAMPLES && rate(ok, n) < SKIP_BELOW_SUCCESS
    };

    // A model the worker prefers wins, unless a failed attempt asks for a stronger class than it is, or it is out of what is allowed to
    // be spent, or it has done this kind of task badly.
    if let Some(wanted) = input.worker_model
        && let Some(found) = models.iter().find(|m| m.selector == wanted)
        && floor.is_none_or(|f| found.class >= f)
        && usable(found)
        && fits(found, input.share_micros)
        && !skipped(found)
    {
        return Choice {
            selector: found.selector.clone(),
            class: found.class,
            reasons: vec![Why::WorkerModel],
            allocated: true,
        };
    }

    let mut class = wanted_class(input, &mut reasons);
    if let Some(f) = floor
        && class < f
    {
        class = f;
        reasons.push(Why::Escalated);
    }

    // The policy's highest class, and the week's money for the advanced ones.
    if class > policy.max_class {
        class = policy.max_class;
        reasons.push(Why::PolicyCap);
    }
    if class == ModelClass::Advanced
        && policy.advanced_weekly_cap_micros.is_some()
        && !models.iter().any(|m| m.class == ModelClass::Advanced && usable(m))
    {
        class = ModelClass::Standard;
        reasons.push(Why::AdvancedBudget);
    }

    // What past work shows: a cheaper class that does this kind of task right the first time is used. Never for a risky task and
    // never when a failed attempt asks for more. Only a class that has a model to give.
    let mut stepped = false;
    if floor.is_none()
        && input.profile.risk != Degree::High
        && let Some(down) = class.down()
        && models.iter().any(|m| m.class == down && usable(m))
    {
        let (samples, ok) = class_record(input.class_stats, down, input.profile.kind, input.profile.complexity);
        if samples >= MIN_STAT_SAMPLES && rate(ok, samples) >= STEP_DOWN_SUCCESS {
            class = down;
            stepped = true;
            reasons.push(Why::LearnedStepDown { success_percent: (rate(ok, samples) * 100.0).round() as u32 });
        }
    }

    // A small, fixed share of choices tries a cheaper class so that it is measured on harder work too. Not on top of a step down: the
    // class below that one has no record to learn from yet.
    if !stepped
        && floor.is_none()
        && input.profile.risk != Degree::High
        && input.roll < EXPLORE_PERCENT
        && let Some(down) = class.down()
        && models.iter().any(|m| m.class == down && usable(m))
    {
        class = down;
        reasons.push(Why::Explored);
    }

    // The money the task has: a class whose call costs too much for the share goes down, but never below what a failed attempt asks.
    let lowest = floor.unwrap_or(ModelClass::Economy);
    while class > lowest {
        let cheapest_fits = option_of(&models, class).any(|m| usable(m) && fits(m, input.share_micros));
        if cheapest_fits || option_of(&models, class).next().is_none() {
            break;
        }
        let Some(down) = class.down() else { break };
        class = down;
        reasons.push(Why::Share);
    }

    // A model of the class: the policy's list first, then the cheapest that has not done this kind of task badly.
    let pick = |class: ModelClass, reasons: &mut Vec<Why>| -> Option<ModelOption> {
        let note = |reasons: &mut Vec<Why>, m: &ModelOption| {
            let why = Why::SkippedModel { selector: m.selector.clone() };
            if !reasons.contains(&why) {
                reasons.push(why);
            }
        };
        for name in policy.class_models.get(&class).into_iter().flatten() {
            if let Some(m) = models
                .iter()
                .find(|m| &m.selector == name && m.class == class && usable(m) && fits(m, input.share_micros))
            {
                if skipped(m) {
                    note(reasons, m);
                    continue;
                }
                reasons.push(Why::Listed);
                return Some(m.clone());
            }
        }
        let mut candidates: Vec<&ModelOption> =
            option_of(&models, class).filter(|m| usable(m) && fits(m, input.share_micros)).collect();
        // Known prices first, cheapest first; then by name so that the answer never depends on the order given.
        candidates.sort_by(|a, b| {
            a.call_cost_micros
                .is_none()
                .cmp(&b.call_cost_micros.is_none())
                .then(a.call_cost_micros.cmp(&b.call_cost_micros))
                .then(a.selector.cmp(&b.selector))
        });
        for m in candidates {
            if skipped(m) {
                note(reasons, m);
                continue;
            }
            return Some(m.clone());
        }
        None
    };
    if let Some(m) = pick(class, &mut reasons) {
        return Choice { selector: m.selector, class: m.class, reasons, allocated: true };
    }

    // None of that class: the nearest class that has one, going up first (never past the policy) and then down.
    let mut tried = Vec::new();
    let mut up = class.up();
    while let Some(c) = up {
        if c <= policy.max_class {
            tried.push(c);
        }
        up = c.up();
    }
    let mut down = class.down();
    while let Some(c) = down {
        if floor.is_none_or(|f| c >= f) {
            tried.push(c);
        }
        down = c.down();
    }
    for c in tried {
        if let Some(m) = pick(c, &mut reasons) {
            reasons.push(Why::NearestClass);
            return Choice { selector: m.selector, class: m.class, reasons, allocated: true };
        }
    }
    reasons.push(Why::NoModel);
    Choice { selector: input.agent_default.to_string(), class, reasons, allocated: false }
}

/// What to do about a task that failed.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "decision", rename_all = "snake_case")]
pub enum Escalation {
    /// Try again on this class, at least.
    Retry {
        /// The class to try.
        class: ModelClass,
    },
    /// Leave it failed, for this reason.
    Stay {
        /// Why.
        reason: StayReason,
    },
}

/// Why a failed task is not tried again on a stronger class.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StayReason {
    /// Escalation is off in the policy, or allocation is.
    Off,
    /// The task did not use a model chosen by allocation, so it is not for allocation to change.
    NotAllocated,
    /// A stronger model cannot change this kind of failure (an outage, a refusal, money, tokens or time ran out, a cancel).
    NotCapability,
    /// The task has already been tried the most times the policy allows.
    TriedEnough,
    /// It is on the strongest class the policy allows.
    AtTheTop,
    /// The tree has no room for another task.
    NoRoom,
    /// The parent has no money left for it.
    NoMoney,
}

impl StayReason {
    /// A short code for events and metadata.
    pub fn code(self) -> &'static str {
        match self {
            StayReason::Off => "off",
            StayReason::NotAllocated => "not_allocated",
            StayReason::NotCapability => "not_capability",
            StayReason::TriedEnough => "tried_enough",
            StayReason::AtTheTop => "at_the_top",
            StayReason::NoRoom => "no_room",
            StayReason::NoMoney => "no_money",
        }
    }
}

/// Whether a failure is one that a more capable model can change: an answer that kept being rejected, a tool that kept failing, or
/// running out of steps or tool calls, or going round in circles. An outage, a refusal, an internal error, running out of money, tokens or time, and a person
/// saying no are not.
pub fn is_capability_failure(kind: FailureKind, limit: Option<LimitKind>) -> bool {
    match kind {
        FailureKind::Validation | FailureKind::Tool => true,
        FailureKind::LimitExceeded => {
            matches!(limit, Some(LimitKind::Iterations | LimitKind::ToolCalls | LimitKind::Repetition))
        }
        FailureKind::Model | FailureKind::Rejected | FailureKind::Internal => false,
    }
}

/// Decide what to do about a failed task. `unavailable` says the model could not be reached or no longer exists. `class` is the class it ran on and `tries` how many times it was already tried again.
/// `allocated` says whether allocation chose its model (a model a person named is left alone).
pub fn decide(
    kind: FailureKind,
    limit: Option<LimitKind>,
    unavailable: bool,
    class: ModelClass,
    tries: u8,
    allocated: bool,
    policy: &AllocationPolicy,
) -> Escalation {
    if !policy.enabled || !policy.escalation {
        return Escalation::Stay { reason: StayReason::Off };
    }
    if !allocated {
        return Escalation::Stay { reason: StayReason::NotAllocated };
    }
    // A model that could not be reached, or no longer exists, is replaced, so the task is not lost to an outage or to the limit of one
    // provider. A refusal, a wrong key or an invalid request still never moves it.
    let replace = unavailable && kind == FailureKind::Model;
    if !(is_capability_failure(kind, limit) || replace) {
        return Escalation::Stay { reason: StayReason::NotCapability };
    }
    if tries >= policy.max_escalations {
        return Escalation::Stay { reason: StayReason::TriedEnough };
    }
    // Another model of the same class first: the choice goes to a class above when the class has no other.
    if replace {
        return Escalation::Retry { class: class.min(policy.max_class) };
    }
    match class.up() {
        Some(next) if next <= policy.max_class => Escalation::Retry { class: next },
        _ => Escalation::Stay { reason: StayReason::AtTheTop },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(selector: &str, class: ModelClass, call: Option<u64>) -> ModelOption {
        ModelOption { selector: selector.into(), class, call_cost_micros: call }
    }

    fn models() -> Vec<ModelOption> {
        vec![
            opt("a/small", ModelClass::Economy, Some(1_000)),
            opt("a/tiny", ModelClass::Economy, Some(500)),
            opt("a/mid", ModelClass::Standard, Some(10_000)),
            opt("a/big", ModelClass::Advanced, Some(100_000)),
        ]
    }

    fn input<'a>(
        profile: ActivityProfile,
        rank: Rank,
        policy: &'a AllocationPolicy,
        models: &'a [ModelOption],
    ) -> AllocationInput<'a> {
        AllocationInput {
            profile,
            rank,
            worker_class: None,
            worker_model: None,
            structure_class: None,
            agent_default: "a/default",
            policy,
            models,
            class_stats: &[],
            model_stats: &[],
            advanced_spent_micros: 0,
            share_micros: None,
            roll: 99,
            at_least: None,
        }
    }

    fn profile(kind: ActivityKind, complexity: Degree, risk: Degree) -> ActivityProfile {
        ActivityProfile { kind, complexity, risk }
    }

    #[test]
    fn a_rank_chooses_the_class_and_the_cheapest_model_of_it() {
        let policy = AllocationPolicy::default();
        let m = models();
        let med = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        assert_eq!(allocate(&input(med, Rank::Operational, &policy, &m)).selector, "a/tiny");
        assert_eq!(allocate(&input(med, Rank::Specialist, &policy, &m)).selector, "a/mid");
        // A strategic worker plans with the best and does ordinary tasks with the middle class.
        let plan = profile(ActivityKind::Plan, Degree::Medium, Degree::Medium);
        assert_eq!(allocate(&input(plan, Rank::Strategic, &policy, &m)).selector, "a/big");
        assert_eq!(allocate(&input(med, Rank::Strategic, &policy, &m)).selector, "a/mid");
    }

    #[test]
    fn hard_or_risky_raises_a_class_and_easy_and_safe_lowers_one() {
        let policy = AllocationPolicy::default();
        let m = models();
        let hard = profile(ActivityKind::Code, Degree::High, Degree::Low);
        let c = allocate(&input(hard, Rank::Specialist, &policy, &m));
        assert_eq!((c.class, c.reasons.contains(&Why::Raised)), (ModelClass::Advanced, true));
        let risky = profile(ActivityKind::Review, Degree::Low, Degree::High);
        assert_eq!(allocate(&input(risky, Rank::Specialist, &policy, &m)).class, ModelClass::Advanced);
        let easy = profile(ActivityKind::Operate, Degree::Low, Degree::Low);
        let c = allocate(&input(easy, Rank::Specialist, &policy, &m));
        assert_eq!((c.class, c.reasons.contains(&Why::Lowered)), (ModelClass::Economy, true));
        // Nothing goes below economy or above advanced.
        assert_eq!(allocate(&input(easy, Rank::Operational, &policy, &m)).class, ModelClass::Economy);
        assert_eq!(allocate(&input(hard, Rank::Strategic, &policy, &m)).class, ModelClass::Advanced);
    }

    #[test]
    fn the_policy_caps_the_class_and_the_advanced_budget_holds_the_expensive_ones() {
        let m = models();
        let hard = profile(ActivityKind::Plan, Degree::High, Degree::High);
        let capped = AllocationPolicy { max_class: ModelClass::Standard, ..AllocationPolicy::default() };
        let c = allocate(&input(hard, Rank::Strategic, &capped, &m));
        assert_eq!(c.class, ModelClass::Standard);
        assert!(c.reasons.contains(&Why::PolicyCap));
        let budget = AllocationPolicy { advanced_weekly_cap_micros: Some(100_000_000), ..AllocationPolicy::default() };
        let mut i = input(hard, Rank::Strategic, &budget, &m);
        i.share_micros = Some(10_000_000);
        assert_eq!(allocate(&i).class, ModelClass::Advanced);
        // A task whose share could take the week past the cap, or whose share is not limited, is not given the expensive class.
        i.advanced_spent_micros = 95_000_000;
        let c = allocate(&i);
        assert_eq!(c.class, ModelClass::Standard);
        assert!(c.reasons.contains(&Why::AdvancedBudget));
        i.advanced_spent_micros = 0;
        i.share_micros = None;
        assert_eq!(allocate(&i).class, ModelClass::Standard, "no limit on the task, so no showing that the cap holds");
        i.advanced_spent_micros = 100_000_000;
        i.share_micros = Some(1_000_000);
        assert_eq!(allocate(&i).class, ModelClass::Standard, "the week is spent");
    }

    #[test]
    fn a_model_with_no_known_price_is_not_given_to_a_task_with_a_limited_share() {
        let m = vec![opt("a/new", ModelClass::Standard, None), opt("a/mid", ModelClass::Standard, Some(10_000))];
        let policy = AllocationPolicy::default();
        let mut i = input(ActivityProfile::default(), Rank::Specialist, &policy, &m);
        i.share_micros = Some(10_000_000);
        assert_eq!(allocate(&i).selector, "a/mid", "its calls would be recorded as free, so no limit could stop it");
        i.share_micros = None;
        assert!(allocate(&i).allocated);
    }

    #[test]
    fn a_choice_never_costs_more_as_a_task_gets_easier_and_never_leaves_the_list_it_was_given() {
        let policy = AllocationPolicy::default();
        let m = models();
        let allowed: Vec<&str> = m.iter().map(|o| o.selector.as_str()).collect();
        for rank in Rank::ALL {
            for kind in ActivityKind::ALL {
                let mut last: Option<u64> = None;
                for degree in [Degree::High, Degree::Medium, Degree::Low] {
                    let c = allocate(&input(profile(kind, degree, degree), rank, &policy, &m));
                    assert!(allowed.contains(&c.selector.as_str()), "{c:?}");
                    let cost = m.iter().find(|o| o.selector == c.selector).unwrap().call_cost_micros.unwrap();
                    if let Some(last) = last {
                        assert!(cost <= last, "{rank:?} {kind:?} {degree:?}: {cost} after {last}");
                    }
                    last = Some(cost);
                }
            }
        }
    }

    #[test]
    fn a_worker_model_wins_when_it_is_allowed_and_not_below_what_a_failure_asks() {
        let policy = AllocationPolicy::default();
        let m = models();
        let p = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        let mut i = input(p, Rank::Specialist, &policy, &m);
        i.worker_model = Some("a/small");
        let c = allocate(&i);
        assert_eq!((c.selector.as_str(), c.reasons.as_slice()), ("a/small", [Why::WorkerModel].as_slice()));
        // A model that is not on the allowed list is never used, however it was asked for.
        i.worker_model = Some("evil/model");
        assert_eq!(allocate(&i).selector, "a/mid");
        // After a failure on its class, the worker's model gives way to a stronger class.
        i.worker_model = Some("a/small");
        i.at_least = Some(ModelClass::Standard);
        assert_eq!(allocate(&i).selector, "a/mid");
    }

    #[test]
    fn the_policy_lists_models_first_and_a_listed_model_that_is_not_allowed_is_ignored() {
        let mut policy = AllocationPolicy::default();
        policy.class_models.insert(ModelClass::Economy, vec!["a/ghost".into(), "a/small".into()]);
        let m = models();
        let p = profile(ActivityKind::Operate, Degree::Medium, Degree::Medium);
        let c = allocate(&input(p, Rank::Operational, &policy, &m));
        assert_eq!(c.selector, "a/small");
        assert!(c.reasons.contains(&Why::Listed));
    }

    #[test]
    fn a_cheaper_class_that_succeeds_is_learned_and_a_bad_model_is_skipped() {
        let policy = AllocationPolicy::default();
        let m = models();
        let p = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        let stat = |samples, ok| ClassStat {
            class: ModelClass::Economy,
            kind: ActivityKind::Code,
            complexity: Degree::Medium,
            samples,
            first_try_ok: ok,
        };
        let few = [stat(4, 4)];
        let mut i = input(p, Rank::Specialist, &policy, &m);
        i.class_stats = &few;
        assert_eq!(allocate(&i).class, ModelClass::Standard, "too few samples change nothing");
        let enough = [stat(10, 9)];
        i.class_stats = &enough;
        let c = allocate(&i);
        assert_eq!(c.class, ModelClass::Economy);
        assert!(c.reasons.iter().any(|w| matches!(w, Why::LearnedStepDown { success_percent: 90 })));
        let weak = [stat(10, 8)];
        i.class_stats = &weak;
        assert_eq!(allocate(&i).class, ModelClass::Standard);
        // A risky task is never stepped down by the record.
        let risky = profile(ActivityKind::Code, Degree::Medium, Degree::High);
        let mut r = input(risky, Rank::Specialist, &policy, &m);
        r.class_stats = &enough;
        assert_eq!(allocate(&r).class, ModelClass::Advanced);
        // A model below half is skipped for the next one.
        let bad = [ModelStat { selector: "a/tiny".into(), kind: ActivityKind::Operate, samples: 8, first_try_ok: 2 }];
        let op = profile(ActivityKind::Operate, Degree::Medium, Degree::Medium);
        let mut o = input(op, Rank::Operational, &policy, &m);
        o.model_stats = &bad;
        let c = allocate(&o);
        assert_eq!(c.selector, "a/small");
        assert!(c.reasons.contains(&Why::SkippedModel { selector: "a/tiny".into() }));
    }

    #[test]
    fn a_small_fixed_share_of_choices_tries_a_cheaper_class_and_the_same_task_always_gets_the_same_one() {
        let policy = AllocationPolicy::default();
        let m = models();
        let p = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        let mut i = input(p, Rank::Specialist, &policy, &m);
        i.roll = EXPLORE_PERCENT - 1;
        let c = allocate(&i);
        assert_eq!(c.class, ModelClass::Economy);
        assert!(c.reasons.contains(&Why::Explored));
        assert_eq!(allocate(&i), c);
        i.roll = EXPLORE_PERCENT;
        assert_eq!(allocate(&i).class, ModelClass::Standard);
        // Never for a risky task, and never when a failed attempt asks for more.
        i.roll = 0;
        i.profile.risk = Degree::High;
        assert_ne!(allocate(&i).class, ModelClass::Economy);
        i.profile.risk = Degree::Medium;
        i.at_least = Some(ModelClass::Standard);
        assert_eq!(allocate(&i).class, ModelClass::Standard);
    }

    #[test]
    fn a_small_share_of_money_lowers_the_class_but_never_below_what_a_failure_asks() {
        let policy = AllocationPolicy::default();
        let m = models();
        let p = profile(ActivityKind::Plan, Degree::High, Degree::High);
        let mut i = input(p, Rank::Strategic, &policy, &m);
        i.share_micros = Some(40_000);
        let c = allocate(&i);
        assert_eq!(c.class, ModelClass::Standard, "{c:?}");
        assert!(c.reasons.contains(&Why::Share));
        i.share_micros = Some(4_000);
        assert_eq!(allocate(&i).class, ModelClass::Economy);
        i.at_least = Some(ModelClass::Standard);
        i.share_micros = Some(4_000);
        assert_eq!(allocate(&i).class, ModelClass::Standard);
    }

    #[test]
    fn a_class_with_no_allowed_model_takes_the_nearest_and_none_at_all_takes_the_agents_own() {
        let policy = AllocationPolicy::default();
        let only_economy = vec![opt("a/small", ModelClass::Economy, Some(1_000))];
        let p = profile(ActivityKind::Plan, Degree::High, Degree::High);
        let c = allocate(&input(p, Rank::Strategic, &policy, &only_economy));
        assert_eq!(c.selector, "a/small");
        assert!(c.reasons.contains(&Why::NearestClass));
        let c = allocate(&input(p, Rank::Strategic, &policy, &[]));
        assert_eq!((c.selector.as_str(), c.reasons.last()), ("a/default", Some(&Why::NoModel)));
        // Going up never passes the policy's highest class.
        let capped = AllocationPolicy { max_class: ModelClass::Standard, ..AllocationPolicy::default() };
        let big = vec![opt("a/big", ModelClass::Advanced, Some(1))];
        let c = allocate(&input(
            profile(ActivityKind::Code, Degree::Medium, Degree::Medium),
            Rank::Operational,
            &capped,
            &big,
        ));
        assert_eq!(c.selector, "a/default");
    }

    #[test]
    fn with_allocation_off_the_agents_own_model_is_used() {
        let policy = AllocationPolicy { enabled: false, ..AllocationPolicy::default() };
        let m = models();
        let c = allocate(&input(ActivityProfile::default(), Rank::Strategic, &policy, &m));
        assert_eq!((c.selector.as_str(), c.reasons), ("a/default", vec![Why::Off]));
    }

    #[test]
    fn the_answer_does_not_depend_on_the_order_the_models_are_given_in() {
        let policy = AllocationPolicy::default();
        let m = models();
        let mut reversed = m.clone();
        reversed.reverse();
        let p = profile(ActivityKind::Operate, Degree::Medium, Degree::Medium);
        assert_eq!(
            allocate(&input(p, Rank::Operational, &policy, &m)),
            allocate(&input(p, Rank::Operational, &policy, &reversed))
        );
    }

    #[test]
    fn a_spent_advanced_budget_holds_for_the_nearest_class_search_and_for_a_retry() {
        let policy = AllocationPolicy { advanced_weekly_cap_micros: Some(1_000), ..AllocationPolicy::default() };
        let m = vec![opt("a/tiny", ModelClass::Economy, Some(1)), opt("a/big", ModelClass::Advanced, Some(2))];
        let hard = profile(ActivityKind::Code, Degree::High, Degree::High);
        let mut i = input(hard, Rank::Specialist, &policy, &m);
        i.share_micros = Some(500);
        i.advanced_spent_micros = 1_000;
        let c = allocate(&i);
        assert_ne!(c.selector, "a/big", "{c:?}");
        assert_eq!(c.selector, "a/tiny");
        // A retry that asks for the advanced class gets none of it either: the money for it is spent.
        i.at_least = Some(ModelClass::Advanced);
        assert_ne!(allocate(&i).selector, "a/big");
        // Before it is spent, the same task gets the advanced model.
        i.at_least = None;
        i.advanced_spent_micros = 400;
        assert_eq!(allocate(&i).selector, "a/big");
        // And not when the task's share could take the week past the cap.
        i.advanced_spent_micros = 999;
        assert_ne!(allocate(&i).selector, "a/big");
    }

    #[test]
    fn a_worker_model_is_held_to_the_money_the_week_and_the_task_have_and_to_its_record() {
        let policy = AllocationPolicy { advanced_weekly_cap_micros: Some(100_000_000), ..AllocationPolicy::default() };
        let m = models();
        let p = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        let mut i = input(p, Rank::Specialist, &policy, &m);
        i.worker_model = Some("a/big");
        i.share_micros = Some(10_000_000);
        assert_eq!(allocate(&i).selector, "a/big");
        i.advanced_spent_micros = 100_000_000;
        assert_ne!(allocate(&i).selector, "a/big", "the week's money for advanced models is spent");
        i.advanced_spent_micros = 0;
        i.share_micros = Some(1);
        assert_ne!(allocate(&i).selector, "a/big", "the task has no money for it");
        i.share_micros = Some(10_000_000);
        let bad = [ModelStat { selector: "a/big".into(), kind: ActivityKind::Code, samples: 9, first_try_ok: 1 }];
        i.model_stats = &bad;
        assert_ne!(allocate(&i).selector, "a/big", "it did this kind of task badly");
    }

    #[test]
    fn a_step_down_and_an_exploration_do_not_stack_and_a_step_down_needs_a_model_below() {
        let policy = AllocationPolicy::default();
        let m = models();
        let plan = profile(ActivityKind::Plan, Degree::High, Degree::Medium);
        let stat = ClassStat {
            class: ModelClass::Standard,
            kind: ActivityKind::Plan,
            complexity: Degree::High,
            samples: 10,
            first_try_ok: 9,
        };
        let stats = [stat];
        let mut i = input(plan, Rank::Strategic, &policy, &m);
        i.class_stats = &stats;
        i.roll = 0;
        let c = allocate(&i);
        assert_eq!(c.class, ModelClass::Standard, "one class below the rule at most: {c:?}");
        assert!(!c.reasons.contains(&Why::Explored));
        // Standard did well, but there is no standard model: nothing pretends to step down.
        let no_mid: Vec<ModelOption> = m.iter().filter(|o| o.class != ModelClass::Standard).cloned().collect();
        let mut j = input(plan, Rank::Strategic, &policy, &no_mid);
        j.class_stats = &stats;
        let c = allocate(&j);
        assert!(!c.reasons.iter().any(|w| matches!(w, Why::LearnedStepDown { .. })), "{c:?}");
        assert_eq!(c.class, ModelClass::Advanced);
    }

    #[test]
    fn the_policy_list_decides_the_class_of_a_model_over_the_catalogue() {
        let mut policy = AllocationPolicy::default();
        policy.class_models.insert(ModelClass::Advanced, vec!["a/mid".into()]);
        let m = models();
        let hard = profile(ActivityKind::Plan, Degree::High, Degree::High);
        let c = allocate(&input(hard, Rank::Strategic, &policy, &m));
        assert_eq!((c.selector.as_str(), c.class), ("a/mid", ModelClass::Advanced));
        assert!(c.reasons.contains(&Why::Listed));
        // And it is no longer a standard model: with none of that class the nearest one above it is used, and said to be.
        let ordinary = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        let c = allocate(&input(ordinary, Rank::Specialist, &policy, &m));
        assert_eq!(c.class, ModelClass::Advanced);
        assert!(c.reasons.contains(&Why::NearestClass));
    }

    #[test]
    fn a_skipped_model_is_said_once_and_the_record_does_not_depend_on_repeats_or_inflated_counts() {
        let mut policy = AllocationPolicy::default();
        policy.class_models.insert(ModelClass::Economy, vec!["a/tiny".into()]);
        let m = models();
        let bad = [ModelStat { selector: "a/tiny".into(), kind: ActivityKind::Operate, samples: 8, first_try_ok: 1 }];
        let op = profile(ActivityKind::Operate, Degree::Medium, Degree::Medium);
        let mut o = input(op, Rank::Operational, &policy, &m);
        o.model_stats = &bad;
        let c = allocate(&o);
        let said = c.reasons.iter().filter(|w| matches!(w, Why::SkippedModel { .. })).count();
        assert_eq!((said, c.selector.as_str()), (1, "a/small"));
        // Two entries add up, so splitting a record cannot change the answer; a count above the samples is clipped.
        let half = |ok| ClassStat {
            class: ModelClass::Economy,
            kind: ActivityKind::Code,
            complexity: Degree::Medium,
            samples: 3,
            first_try_ok: ok,
        };
        let p = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        let two = [half(3), half(3)];
        let plain = AllocationPolicy::default();
        let mut i = input(p, Rank::Specialist, &plain, &m);
        i.class_stats = &two;
        assert_eq!(allocate(&i).class, ModelClass::Economy);
        let lying = [half(1000)];
        i.class_stats = &lying;
        assert_eq!(allocate(&i).class, ModelClass::Standard, "3 samples are too few, however many it claims");
    }

    #[test]
    fn only_a_real_choice_is_marked_allocated() {
        let policy = AllocationPolicy::default();
        let m = models();
        let p = profile(ActivityKind::Code, Degree::Medium, Degree::Medium);
        assert!(allocate(&input(p, Rank::Specialist, &policy, &m)).allocated);
        assert!(!allocate(&input(p, Rank::Specialist, &policy, &[])).allocated);
        let off = AllocationPolicy { enabled: false, ..AllocationPolicy::default() };
        assert!(!allocate(&input(p, Rank::Specialist, &off, &m)).allocated);
    }

    #[test]
    fn only_failures_a_stronger_model_can_change_are_tried_again() {
        use FailureKind::*;
        let policy = AllocationPolicy::default();
        let go = |kind, limit| decide(kind, limit, false, ModelClass::Economy, 0, true, &policy);
        let retry = Escalation::Retry { class: ModelClass::Standard };
        assert_eq!(go(Validation, None), retry);
        assert_eq!(go(Tool, None), retry);
        assert_eq!(go(LimitExceeded, Some(LimitKind::Iterations)), retry);
        assert_eq!(go(LimitExceeded, Some(LimitKind::ToolCalls)), retry);
        assert_eq!(go(LimitExceeded, Some(LimitKind::Repetition)), retry);
        for (kind, limit) in [
            (Model, None),
            (Rejected, None),
            (Internal, None),
            (LimitExceeded, Some(LimitKind::Cost)),
            (LimitExceeded, Some(LimitKind::Tokens)),
            (LimitExceeded, Some(LimitKind::ActiveTime)),
            (LimitExceeded, None),
        ] {
            assert_eq!(go(kind, limit), Escalation::Stay { reason: StayReason::NotCapability }, "{kind:?} {limit:?}");
        }
    }

    #[test]
    fn a_model_that_could_not_be_reached_is_replaced_in_its_own_class_first_and_nothing_else_about_a_model_is() {
        use FailureKind::*;
        let policy = AllocationPolicy::default();
        let retry = Escalation::Retry { class: ModelClass::Economy };
        assert_eq!(decide(Model, None, true, ModelClass::Economy, 0, true, &policy), retry);
        // Only a model failure is moved by an outage: nothing else says it is one, and an answer or a limit is not.
        assert_eq!(
            decide(Internal, None, true, ModelClass::Economy, 0, true, &policy),
            Escalation::Stay { reason: StayReason::NotCapability }
        );
        // The same limits as for any escalation: a person's model, the count, a policy that is off; the top class has other models too.
        assert_eq!(
            decide(Model, None, true, ModelClass::Economy, 0, false, &policy),
            Escalation::Stay { reason: StayReason::NotAllocated }
        );
        assert_eq!(
            decide(Model, None, true, ModelClass::Economy, 2, true, &policy),
            Escalation::Stay { reason: StayReason::TriedEnough }
        );
        assert_eq!(
            decide(Model, None, true, ModelClass::Advanced, 0, true, &policy),
            Escalation::Retry { class: ModelClass::Advanced }
        );
        let off = AllocationPolicy { escalation: false, ..AllocationPolicy::default() };
        assert_eq!(
            decide(Model, None, true, ModelClass::Economy, 0, true, &off),
            Escalation::Stay { reason: StayReason::Off }
        );
    }

    #[test]
    fn escalation_goes_one_class_at_a_time_up_to_the_policy_and_the_count() {
        let policy = AllocationPolicy::default();
        let d = |class, tries| decide(FailureKind::Validation, None, false, class, tries, true, &policy);
        assert_eq!(d(ModelClass::Economy, 0), Escalation::Retry { class: ModelClass::Standard });
        assert_eq!(d(ModelClass::Standard, 1), Escalation::Retry { class: ModelClass::Advanced });
        assert_eq!(d(ModelClass::Standard, 2), Escalation::Stay { reason: StayReason::TriedEnough });
        assert_eq!(d(ModelClass::Advanced, 0), Escalation::Stay { reason: StayReason::AtTheTop });
        let capped = AllocationPolicy { max_class: ModelClass::Standard, ..AllocationPolicy::default() };
        assert_eq!(
            decide(FailureKind::Tool, None, false, ModelClass::Standard, 0, true, &capped),
            Escalation::Stay { reason: StayReason::AtTheTop }
        );
    }

    #[test]
    fn escalation_is_off_when_the_policy_says_so_and_for_a_model_a_person_named() {
        let off = AllocationPolicy { escalation: false, ..AllocationPolicy::default() };
        assert_eq!(
            decide(FailureKind::Validation, None, false, ModelClass::Economy, 0, true, &off),
            Escalation::Stay { reason: StayReason::Off }
        );
        let disabled = AllocationPolicy { enabled: false, ..AllocationPolicy::default() };
        assert_eq!(
            decide(FailureKind::Validation, None, false, ModelClass::Economy, 0, true, &disabled),
            Escalation::Stay { reason: StayReason::Off }
        );
        assert_eq!(
            decide(FailureKind::Validation, None, false, ModelClass::Economy, 0, false, &AllocationPolicy::default()),
            Escalation::Stay { reason: StayReason::NotAllocated }
        );
    }
}
