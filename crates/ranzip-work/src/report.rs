//! The report of a piece of work (`ranzip work report`): written only from records, never from what a model said about itself.
//!
//! It takes the record of the work, what the ledger says it cost and the tasks that were delegated, and gives Markdown: the goal and how
//! it was to be tested, who did what with which model, the rounds, the problems and how each one ended, the commands that proved the
//! work, what it cost by agent, model and provider, and what had to be tried again.

use std::fmt::Write;

use ranzip_core::{Assignment, ProblemStatus, Severity, UsageRow, Work, WorkEvent};

/// What the report is made from.
pub struct ReportData<'a> {
    /// The record of the work.
    pub work: &'a Work,
    /// What the ledger says it cost, by agent.
    pub by_agent: Vec<UsageRow>,
    /// By the model that answered.
    pub by_model: Vec<UsageRow>,
    /// By the provider that answered.
    pub by_provider: Vec<UsageRow>,
    /// The tasks delegated in the rounds, in the order they began.
    pub assignments: Vec<Assignment>,
    /// The journal, oldest first.
    pub events: Vec<WorkEvent>,
}

/// The most journal lines the report quotes.
const JOURNAL: usize = 60;

fn usd(micros: u64) -> String {
    format!("${}.{:04}", micros / 1_000_000, (micros % 1_000_000) / 100)
}

/// One line of text for a table cell: no line breaks, no bars, cut.
fn cell(text: &str, most: usize) -> String {
    let flat: String = text.chars().map(|c| if c.is_control() || c == '|' { ' ' } else { c }).collect();
    let flat = flat.split_whitespace().collect::<Vec<_>>().join(" ");
    if flat.chars().count() > most { format!("{}…", flat.chars().take(most).collect::<String>()) } else { flat }
}

fn minutes(ms: u64) -> String {
    format!("{:.1} min", ms as f64 / 60_000.0)
}

fn usage_table(out: &mut String, title: &str, rows: &[UsageRow]) {
    let _ = writeln!(out, "### {title}\n");
    if rows.is_empty() {
        let _ = writeln!(out, "Nothing was recorded.\n");
        return;
    }
    let _ = writeln!(out, "| | Calls | Tokens in | Tokens out | Cost |\n|---|---:|---:|---:|---:|");
    for row in rows {
        let key = if row.key.is_empty() { "(none)" } else { row.key.as_str() };
        let _ = writeln!(
            out,
            "| {} | {} | {} | {} | {}{} |",
            cell(key, 80),
            row.calls,
            row.input_tokens,
            row.output_tokens,
            usd(row.cost_micros),
            if row.approximate { " ≈" } else { "" }
        );
    }
    let calls: u64 = rows.iter().map(|r| r.calls).sum();
    let cost: u64 = rows.iter().map(|r| r.cost_micros).sum();
    let _ = writeln!(out, "| **Total** | **{calls}** | | | **{}** |\n", usd(cost));
}

/// The report as Markdown.
pub fn render(data: &ReportData<'_>) -> String {
    let work = data.work;
    let mut out = String::new();
    let (cost, active, rounds) = work.spent();
    let _ = writeln!(out, "# Report of the work: {}\n", cell(&work.title, 200));
    let _ = writeln!(
        out,
        "- Work: `{}`\n- Status: {}{}\n- Rounds: {rounds} · agents worked {} · spent {} of {}\n",
        work.id,
        work.status.as_str(),
        work.note.as_deref().map(|n| format!(" ({})", cell(n, 200))).unwrap_or_default(),
        minutes(active),
        usd(cost),
        usd(work.envelope.max_cost_micros)
    );
    let _ = writeln!(
        out,
        "This report is made from the records of Ranzip: the work, the ledger, the runs and the journal.\n"
    );

    let _ = writeln!(out, "## Goal\n\n{}\n", work.goal.trim());
    if !work.criteria.is_empty() {
        let _ = writeln!(out, "### How to tell it was met\n");
        for criterion in &work.criteria {
            let _ = writeln!(out, "- {}", cell(criterion, 500));
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Organisation\n");
    match &work.structure {
        Some(structure) if !structure.members.is_empty() => {
            let _ = writeln!(out, "| Agent | Rank | Class | Reports to | Responsible for |\n|---|---|---|---|---|");
            for member in &structure.members {
                let class = structure.class_of(member.agent.as_str()).map(|c| c.to_string()).unwrap_or_default();
                let _ = writeln!(
                    out,
                    "| {} | {} | {} | {} | {} |",
                    member.agent,
                    member.rank,
                    class,
                    member.reports_to.as_ref().map(ToString::to_string).unwrap_or_default(),
                    cell(&member.responsibility, 160)
                );
            }
            let _ = writeln!(out);
        }
        _ => {
            let _ = writeln!(out, "The agents of the envelope: {}.\n", work.envelope.agents.join(", "));
        }
    }

    let _ = writeln!(out, "## Rounds\n");
    let _ =
        writeln!(out, "| Round | State | Agents worked | Cost | What the coordinator said |\n|---:|---|---:|---:|---|");
    for round in &work.rounds {
        let said = round.summary.as_deref().or(round.failure.as_deref()).unwrap_or("");
        let _ = writeln!(
            out,
            "| {} | {:?} | {} | {} | {} |",
            round.number,
            round.state,
            minutes(round.active_ms),
            usd(round.cost_micros),
            cell(said, 300)
        );
    }
    let _ = writeln!(out);

    let _ = writeln!(out, "## Activities\n");
    if work.activities.is_empty() {
        let _ = writeln!(out, "None were listed.\n");
    } else {
        let _ = writeln!(out, "| # | Activity | Owner | Status | After |\n|---:|---|---|---|---|");
        for a in &work.activities {
            let after = a.depends_on.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
            let _ = writeln!(
                out,
                "| {} | {} | {} | {:?} | {} |",
                a.id,
                cell(&a.title, 160),
                a.owner.as_deref().unwrap_or(""),
                a.status,
                after
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Problems found\n");
    if work.problems.is_empty() {
        let _ = writeln!(out, "None were recorded.\n");
    } else {
        let count = |s: Severity| work.problems.iter().filter(|p| p.severity == s).count();
        let verified = work.problems.iter().filter(|p| p.status == ProblemStatus::Verified).count();
        let open: Vec<_> = work.problems.iter().filter(|p| !p.status.is_closed()).collect();
        let _ = writeln!(
            out,
            "{} found (critical {}, high {}, medium {}, low {}); {} verified by a command that passed after the fix; {} not closed.\n",
            work.problems.len(),
            count(Severity::Critical),
            count(Severity::High),
            count(Severity::Medium),
            count(Severity::Low),
            verified,
            open.len()
        );
        let _ = writeln!(
            out,
            "| # | Severity | Status | Owner | Round | Problem | Cause | Fix | Retest |\n|---:|---|---|---|---:|---|---|---|---|"
        );
        for p in &work.problems {
            let retest = p
                .retest
                .as_ref()
                .map(|e| format!("`{}` exit {}", cell(&e.command.join(" "), 60), e.exit_code))
                .unwrap_or_default();
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} | {} | {} |",
                p.id,
                p.severity.as_str(),
                p.status.as_str(),
                p.owner.as_deref().unwrap_or(""),
                p.round,
                cell(&p.text, 200),
                cell(p.cause.as_deref().unwrap_or(""), 160),
                cell(p.fix.as_deref().unwrap_or(""), 160),
                retest
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Proof\n");
    match &work.deliverable {
        Some(d) => {
            let _ = writeln!(out, "{}\n", d.summary.trim());
            let _ = writeln!(
                out,
                "Files changed {}, lines added {}, removed {}.{}\n",
                d.files_changed,
                d.added,
                d.removed,
                d.tip
                    .as_deref()
                    .map(|t| format!(" Branch tip `{}`.", t.chars().take(12).collect::<String>()))
                    .unwrap_or_default()
            );
            if d.evidence.is_empty() {
                let _ = writeln!(out, "No command was given as proof.\n");
            } else {
                let _ = writeln!(out, "| Command | Exit code | Call |\n|---|---:|---|");
                for e in &d.evidence {
                    let _ = writeln!(
                        out,
                        "| `{}` | {} | `{}` |",
                        cell(&e.command.join(" "), 120),
                        e.exit_code,
                        cell(&e.call_id, 60)
                    );
                }
                let _ = writeln!(out);
            }
        }
        None => {
            let _ = writeln!(out, "Nothing was handed over.\n");
        }
    }

    let _ = writeln!(out, "## What it cost\n");
    usage_table(&mut out, "By agent", &data.by_agent);
    usage_table(&mut out, "By model", &data.by_model);
    usage_table(&mut out, "By provider", &data.by_provider);

    let _ = writeln!(out, "## Tasks delegated, tries and escalations\n");
    if data.assignments.is_empty() {
        let _ = writeln!(out, "None were recorded.\n");
    } else {
        let again = data.assignments.iter().filter(|a| a.attempt > 1).count();
        let failed = data.assignments.iter().filter(|a| a.failure_kind.is_some()).count();
        let _ = writeln!(
            out,
            "{} attempts, {} of them a second try or later (escalations), {} ended in a failure.\n",
            data.assignments.len(),
            again,
            failed
        );
        let _ = writeln!(
            out,
            "| Agent | Kind | Class | Model | Try | Outcome | Failure | Cost |\n|---|---|---|---|---:|---|---|---:|"
        );
        for a in &data.assignments {
            let _ = writeln!(
                out,
                "| {} | {} | {} | {} | {} | {} | {} | {} |",
                cell(&a.agent, 60),
                a.kind.as_deref().unwrap_or(""),
                a.class.as_deref().unwrap_or(""),
                cell(a.model.as_deref().unwrap_or(""), 60),
                a.attempt,
                cell(&a.outcome, 30),
                a.failure_kind.as_deref().unwrap_or(""),
                usd(a.cost_micros)
            );
        }
        let _ = writeln!(out);
    }

    let _ = writeln!(out, "## Journal\n");
    let skip = data.events.len().saturating_sub(JOURNAL);
    if skip > 0 {
        let _ = writeln!(out, "(The last {JOURNAL} of {} lines.)\n", data.events.len());
    }
    for event in data.events.iter().skip(skip) {
        let _ = writeln!(out, "- {} · {:?} · {}", event.at.millis(), event.kind, cell(&event.text, 300));
    }
    out
}
