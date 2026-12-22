//! Ranzip's code sandbox (ADR-0022): JavaScript and Python run in WebAssembly, so the same module behaves the same on every
//! system. A run has no network, no environment variables and no clock beyond WASI's; it sees a scratch folder that is deleted
//! afterwards and, when a person allows it, a folder mounted read-only. Memory, time and output are limited.

mod check_tool;
pub mod confine;
pub mod exec;
mod exec_tool;
pub mod install;
#[cfg(windows)]
pub mod job;
pub mod runner;
pub mod service;
pub mod tool;
pub mod trial;

pub mod container;
pub use check_tool::CheckTool;
pub use exec_tool::{AppPlan, ExecConfig, exec_state_dir, exec_tools, plan_trial, shown_line};
pub use runner::{Language, Limits, Outcome, Run, Sandbox, SandboxError, StopReason};
pub use tool::sandbox_tools;
