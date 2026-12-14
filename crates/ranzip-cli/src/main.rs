//! The `ranzip` command line.

mod agents;
mod allowance;
mod app;
mod asks;
mod assistant;
mod cli;
mod commands;
mod conversations;
mod estimate;
mod follow;
mod integrations;
mod mcp_serve;
mod memory;
mod outbox;
mod projects;
mod provider_connect;
mod providers;
mod render;
mod serve;
mod settings;
mod usage;
mod work;
mod workflows;
mod workforce;

use std::process::ExitCode;

use clap::Parser;

use crate::cli::Cli;

fn run(cli: Cli) -> ExitCode {
    // Logs go to stderr, so they never mix with the answer on stdout. Prompts, arguments and results are never logged.
    ranzip_hub::telemetry::init_tracing("warn", true);
    let runtime = match tokio::runtime::Builder::new_multi_thread().enable_all().build() {
        Ok(runtime) => runtime,
        Err(error) => {
            eprintln!("ranzip: could not start: {error}");
            return ExitCode::from(1);
        }
    };
    let outcome = runtime.block_on(commands::dispatch(cli));
    // An application or a browser a command started is a process group of its own: it ends with the command.
    runtime.block_on(ranzip_hub::stop_work_programs());
    // Reading standard input happens on a thread that cannot be interrupted; do not wait for it when we are done.
    runtime.shutdown_timeout(std::time::Duration::from_secs(2));
    match outcome {
        Ok(exit) => ExitCode::from(exit as u8),
        Err(error) => {
            // A message may quote what a model wrote: nothing in it reaches the terminal as a command to it.
            eprintln!("ranzip: {}", render::visible(&error.to_string()));
            ExitCode::from(1)
        }
    }
}

fn main() -> ExitCode {
    // Parse first: a bad command line is reported (exit code 2) before anything else happens.
    let cli = Cli::parse();
    // The default stack of the main thread is only 1 MB on Windows. Work on a thread with room to spare.
    let worker = std::thread::Builder::new().name("ranzip".into()).stack_size(16 * 1024 * 1024).spawn(move || run(cli));
    match worker {
        Ok(handle) => handle.join().unwrap_or(ExitCode::from(1)),
        Err(error) => {
            eprintln!("ranzip: could not start: {error}");
            ExitCode::from(1)
        }
    }
}
