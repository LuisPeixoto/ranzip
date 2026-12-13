//! A browser inside a work (ADR-0108).
//!
//! The application a work builds is started in the same confinement as every command (its copy's folders, no network) with one more
//! thing: one port of the loopback, chosen by Ranzip. A browser is started in a confinement that can reach that port and nothing else,
//! and driven through the pipes of the DevTools protocol. The agents of the work then use the system the way a person would: open a
//! page, read it, click, type, look at a picture of it. Nothing of it can reach the network.

// Where the confinement cannot keep a browser to one port (everywhere but macOS today) the browser is never launched, so the code that
// drives it is not reached there; it is kept compiling on every system and refused at the one place that would start it.
#![cfg_attr(not(unix), allow(dead_code))]

pub mod cdp;
pub mod chrome;
pub mod proof;
pub mod session;
mod tools;

pub use chrome::find_chrome;
pub use proof::{ScreenOutcome, WalkOutcome, run_screen, run_walk};
pub use session::{Browser, Launch, PageReport, Viewport, allowed_request, app_url};
pub use tools::{Sessions, browser_tools, sessions, stop_all, stop_under};

/// Whether this computer can run the system of a work and a browser that reaches nothing but it: a confinement that can keep a program
/// to one port of the loopback, and a browser to start. Where it cannot, nothing of the kind is started and the approved screens are not
/// compared with the built ones (the review says so).
pub fn available() -> bool {
    ranzip_sandbox::confine::enforced().loopback && find_chrome().is_some()
}
