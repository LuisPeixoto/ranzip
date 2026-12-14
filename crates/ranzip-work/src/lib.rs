//! Ranzip work (ADR-0092): a goal handed over and done in rounds by a team of agents, in a copy of a repository, inside an envelope a
//! person approved.
//!
//! [`WorkService`] makes a piece of work and its copy, runs a round of the coordinator, follows it to the end, decides what comes next
//! inside the envelope and takes a person's questions, answers, pauses and wider envelopes. The coordinator's tools ([`tools`]) change
//! only the record of the piece of work their run belongs to.

pub mod architecture;
pub mod calls;
pub mod coordinator;
pub mod design;
pub mod judge;
pub mod outbox;
pub mod preflight;
pub mod report;
pub mod review_tools;
pub mod runtime;
pub mod service;
pub mod tools;

mod lessons;
pub use lessons::MemoryLessons;
pub use outbox::{OutboxRunner, RegistryRunner};
pub use preflight::{Finding, Preflight};
pub use review_tools::review_tools;
pub use service::{ChangeView, ContractChange, PlanCost};
pub use service::{
    CreateWork, CriterionState, DesignStart, Lessons, Next, NoLessons, ProofsView, ReviewView, ScreenState,
    WorkService, WorkSettings, branch_name, next_step,
};
pub use tools::{WorkTicker, work_tools};
