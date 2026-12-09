//! `ranzip usage`: what the ledger says (ADR-0099). It reads the database and needs no engine, so it works while the desktop app is open.

use std::path::Path;

use ranzip_core::{ActivityKind, Degree, TenantId, UsageBy};
use ranzip_workforce::reports::{Estimate, QualityRow, Reports, SavingsReport, UsageReport};

use crate::app::CliError;
use crate::cli::{UsageArgs, UsageCommand};
use crate::follow::{Exit, Printer};
use crate::render::shorten;

fn usd(micros: u64) -> String {
    // Small amounts are the usual case for one call, so show cents only above a cent.
    if micros < 10_000 {
        format!("${:.4}", micros as f64 / 1_000_000.0)
    } else {
        format!("${:.2}", micros as f64 / 1_000_000.0)
    }
}

fn print_json(value: &impl serde::Serialize) -> Result<(), CliError> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

fn percent(rate: f64) -> String {
    format!("{}%", (rate * 100.0).round() as u32)
}

pub async fn usage(home: &Path, tenant: TenantId, printer: Printer, args: UsageArgs) -> Result<Exit, CliError> {
    let reports = ranzip_workforce::runtime::reports(home, tenant)?;
    match args.command {
        None => {
            let by: UsageBy = args.by.parse()?;
            let report = reports.usage(by, args.days).await?;
            if printer.json {
                print_json(&report)?;
            } else {
                print_usage(&report);
            }
        }
        Some(UsageCommand::Quality(days)) => {
            let rows = reports.quality(days.days).await?;
            if printer.json {
                print_json(&rows)?;
            } else {
                print_quality(days.days, &rows);
            }
        }
        Some(UsageCommand::Savings(days)) => {
            let report = reports.savings(days.days).await?;
            if printer.json {
                print_json(&report)?;
            } else {
                print_savings(&report);
            }
        }
        Some(UsageCommand::Estimate(args)) => estimate(&reports, printer, args).await?,
    }
    Ok(Exit::Done)
}

async fn estimate(reports: &Reports, printer: Printer, args: crate::cli::UsageEstimateArgs) -> Result<(), CliError> {
    let kind: ActivityKind = args.kind.parse()?;
    let complexity: Option<Degree> = args.complexity.as_deref().map(str::parse).transpose()?;
    let rows = reports.estimate(kind, complexity, args.days).await?;
    if printer.json {
        return print_json(&rows);
    }
    print_estimate(kind, complexity, args.days, &rows);
    Ok(())
}

fn print_usage(report: &UsageReport) {
    println!(
        "Spend by {} · last {} day{} · {} in {} call{}{}",
        report.by,
        report.days,
        if report.days == 1 { "" } else { "s" },
        usd(report.total.cost_micros),
        report.total.calls,
        if report.total.calls == 1 { "" } else { "s" },
        if report.total.approximate { " · some figures are rebuilt from older records and may be short" } else { "" }
    );
    if report.rows.is_empty() {
        println!("Nothing was spent in that time.");
        return;
    }
    for row in &report.rows {
        println!(
            "  {:<30} {:>9} {:>6} calls {:>10} tokens {:>5}{}",
            if row.key.is_empty() { "(none)".to_string() } else { shorten(&row.key, 30) },
            usd(row.cost_micros),
            row.calls,
            row.input_tokens.saturating_add(row.output_tokens),
            percent(row.share),
            if row.approximate { " ~" } else { "" }
        );
    }
}

fn print_quality(days: u32, rows: &[QualityRow]) {
    println!("Quality · last {days} days · delegated tasks by the model they were first given to");
    if rows.is_empty() {
        println!("No delegated task with a chosen model and kind ended in that time.");
        return;
    }
    println!("  {:<9} {:<34} {:>6} {:>11} {:>9} {:>11}", "kind", "model", "tasks", "first try", "retried", "avg cost");
    for row in rows {
        println!(
            "  {:<9} {:<34} {:>6} {:>11} {:>9} {:>11}",
            row.kind,
            shorten(&row.model, 34),
            row.tasks,
            percent(row.rate),
            row.escalated,
            usd(row.avg_cost_micros)
        );
    }
    println!(
        "Right the first time means the task finished without needing a stronger model; it is a measure of fit, not of the answer."
    );
}

fn print_savings(report: &SavingsReport) {
    if report.savings.is_empty() {
        println!(
            "Nothing to suggest yet: no more capable class was used where a cheaper one has been measured to do as well."
        );
        return;
    }
    println!("Savings · last {} days · {} could have been saved", report.days, usd(report.saved_micros));
    for s in &report.savings {
        println!(
            "  {} {} work: {} used for {} task{}, {} got {} of {} right first time → about {}",
            s.kind,
            s.complexity,
            s.from,
            s.tasks,
            if s.tasks == 1 { "" } else { "s" },
            s.to,
            percent(s.rate),
            s.measured,
            usd(s.saved_micros)
        );
    }
    println!(
        "These are estimates from averages. Ranzip steps down by itself where the record allows it; nothing is changed by this report."
    );
}

fn print_estimate(kind: ActivityKind, complexity: Option<Degree>, days: u32, rows: &[Estimate]) {
    let what = complexity.map_or_else(|| format!("{kind}"), |c| format!("{c} {kind}"));
    if rows.is_empty() {
        println!("No {what} task has ended in the last {days} days, so there is nothing to estimate from.");
        return;
    }
    println!("A {what} task, from the last {days} days");
    for row in rows {
        println!(
            "  {:<9} about {:>9} (from {} task{}, {} right first time)",
            row.class,
            usd(row.median_micros),
            row.samples,
            if row.samples == 1 { "" } else { "s" },
            percent(row.rate)
        );
    }
}
