//! `ranzip work plan` and the changes to a plan: what the architects closed, who does what and what it costs, and the person's
//! yes to a change asked for after the build started (ADR-0112).

use std::collections::BTreeMap;
use std::fmt::Write;
use std::path::Path;

use ranzip_core::{PlanDiff, PlanTask, TenantId, Work, WorkId, WorkStatus};

use super::{money, one_line, require_person, say};
use crate::app::{App, CliError, open_engine};
use crate::cli::{ModelArgs, WorkReplanArgs, WorkStartArgs};
use crate::follow::{Exit, Printer, ask as yes_or_no, decider};
use crate::render::shorten;

/// Each task with its owner, what it waits for, what it must satisfy and how to know it is done.
pub(super) fn tasks_text(out: &mut String, tasks: &[PlanTask], states: &BTreeMap<String, String>) {
    for task in tasks {
        let state = states.get(&task.id).map(|s| format!(" [{s}]")).unwrap_or_default();
        let size = task.size();
        let _ = writeln!(
            out,
            "  {}{state} {} · {} · about {} steps",
            one_line(&task.id),
            shorten(&one_line(&task.title), 120),
            one_line(&task.owner),
            size.steps
        );
        let list = |out: &mut String, what: &str, items: &[String]| {
            if !items.is_empty() {
                let _ = writeln!(out, "      {what}: {}", shorten(&one_line(&items.join(", ")), 300));
            }
        };
        list(out, "after", &task.depends_on);
        list(out, "meets", &task.requirements);
        list(out, "builds", &task.provides);
        list(out, "uses", &task.uses);
        for criterion in &task.acceptance {
            let _ = writeln!(out, "      done when: {}", shorten(&one_line(criterion), 300));
        }
    }
}

fn cost_line(cost: &ranzip_work::PlanCost) -> String {
    let price = match cost.cost_micros {
        Some(micros) => format!("about {}", money(micros)),
        None => "no known price for its models".to_string(),
    };
    format!("{} steps and {} tool calls expected, {price}", cost.steps, cost.tool_calls)
}

fn diff_text(out: &mut String, diff: &PlanDiff) {
    for (what, ids) in
        [("new", &diff.added), ("changed", &diff.changed), ("removed", &diff.removed), ("touched", &diff.affected)]
    {
        if !ids.is_empty() {
            let _ = writeln!(out, "  {what}: {}", one_line(&ids.join(", ")));
        }
    }
}

/// What the architects closed and the build's tasks, as part of the review a person reads.
pub(super) fn review_plan(out: &mut String, review: &ranzip_work::ReviewView) {
    if let Some(architecture) = &review.architecture {
        if !architecture.endpoints.is_empty() {
            let _ = writeln!(out, "API:");
            for e in &architecture.endpoints {
                let _ = writeln!(out, "  {} {} {}", one_line(&e.id), one_line(&e.method), one_line(&e.path));
            }
        }
        if !architecture.entities.is_empty() {
            let _ = writeln!(out, "data:");
            for e in &architecture.entities {
                let fields: Vec<String> = e.fields.iter().map(|f| one_line(&f[0])).collect();
                let _ =
                    writeln!(out, "  {} {}: {}", one_line(&e.id), one_line(&e.name), shorten(&fields.join(", "), 200));
            }
        }
        if !architecture.decisions.is_empty() {
            let _ = writeln!(out, "decisions:");
            for d in &architecture.decisions {
                let _ = writeln!(
                    out,
                    "  {} {} ({})",
                    one_line(&d.id),
                    shorten(&one_line(&d.title), 160),
                    one_line(&d.owner)
                );
            }
        }
        for conflict in &architecture.conflicts {
            let _ = writeln!(out, "conflict settled: {}", shorten(&one_line(conflict), 300));
        }
        for assumption in &architecture.assumptions {
            let _ = writeln!(out, "assumed: {}", shorten(&one_line(assumption), 300));
        }
    }
    if !review.tasks.is_empty() {
        let _ = writeln!(out, "tasks, by who does them:");
        tasks_text(out, &review.tasks, &BTreeMap::new());
        let _ = writeln!(out, "what each may reach:");
        for (owner, access) in &review.access {
            let _ = writeln!(out, "  {}: {}", one_line(owner), one_line(&access.join(", ")));
        }
        if let Some(cost) = &review.cost {
            let _ = writeln!(out, "size: {}", cost_line(cost));
        }
    }
    if let Some(changed) = review.changed.as_ref().filter(|c| !c.affected.is_empty() || !c.removed.is_empty()) {
        let _ = writeln!(out, "changed since your last request:");
        diff_text(out, changed);
    }
    if let Some(change) = &review.change {
        change_text(out, change);
    }
}

fn change_text(out: &mut String, change: &ranzip_work::ChangeView) {
    let _ = writeln!(out, "change asked by {}: {}", one_line(&change.by), shorten(&one_line(&change.request), 600));
    let Some(hash) = &change.hash else {
        let _ = writeln!(out, "  the architects are still planning it");
        return;
    };
    diff_text(out, &change.diff);
    for item in &change.contracts {
        let said = |text: &str| shorten(&one_line(text), 400);
        let _ = match (&item.before, &item.after) {
            (None, None) => writeln!(out, "  the text of {} changed", one_line(&item.id)),
            (None, Some(now)) => writeln!(out, "  new {}: {}", one_line(&item.id), said(now)),
            (Some(was), None) => writeln!(out, "  gone {}: {}", one_line(&item.id), said(was)),
            (Some(was), Some(now)) => {
                writeln!(
                    out,
                    "  {} was: {}\n  {} will be: {}",
                    one_line(&item.id),
                    said(was),
                    one_line(&item.id),
                    said(now)
                )
            }
        };
    }
    tasks_text(out, &change.tasks, &BTreeMap::new());
    for (owner, access) in &change.access {
        let _ = writeln!(out, "  {} may reach: {}", one_line(owner), one_line(&access.join(", ")));
    }
    let _ = writeln!(out, "  {}; the work has {} left", cost_line(&change.cost), money(change.left_micros));
    let _ = writeln!(out, "  hash: {hash}");
}

/// The status of each task of the plan, with its task on the project's board.
async fn states(app: &App, work: &Work) -> Result<BTreeMap<String, String>, CliError> {
    let mut states = BTreeMap::new();
    for activity in work.task_activities() {
        let status = format!("{:?}", activity.status).to_lowercase();
        states.insert(format!("T{}", activity.id), status);
    }
    if let Some(project) = &work.project {
        for view in app.projects.tasks(project).await.map_err(|e| CliError(e.to_string()))? {
            if let Some(link) = view.task.work.as_ref().filter(|l| l.work == work.id && l.live)
                && let Some(state) = states.get_mut(&link.task)
            {
                *state = format!("{state}, {}", view.task.key);
            }
        }
    }
    for task in work.frozen_tasks() {
        if let Some(state) = states.get_mut(&task) {
            state.push_str(", waits for your answer to a change");
        }
    }
    Ok(states)
}

/// `ranzip work plan`.
pub(super) async fn plan(home: &Path, tenant: &TenantId, printer: Printer, id: WorkId) -> Result<Exit, CliError> {
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let work = app.work.get(id).await?;
    let Some(plan) = &work.task_plan else {
        app.shutdown().await;
        return Err(CliError("That piece of work has no plan of tasks yet.".into()));
    };
    let states = states(&app, &work).await?;
    if printer.json {
        let value = serde_json::json!({
            "work": work.id.to_string(), "project": work.project, "tasks": plan.tasks, "states": states,
        });
        println!("{value}");
    } else {
        let mut out = String::new();
        if let Some(project) = &work.project {
            let _ = writeln!(out, "board: project {project}");
        }
        tasks_text(&mut out, &plan.tasks, &states);
        if let Some(change) = app.work.review(id).await?.change {
            change_text(&mut out, &change);
        }
        print!("{out}");
    }
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work replan`: ask for a change to what is being built.
pub(super) async fn replan(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: WorkReplanArgs,
) -> Result<Exit, CliError> {
    require_person("Asking for a change needs you at a terminal.")?;
    let app = open_engine(home, tenant, &args.model)?;
    let work = app.work.get(args.id).await?;
    eprintln!("Change to ask of “{}”: {}", one_line(&work.title), one_line(&args.text));
    if !yes_or_no("Ask for it? The architects plan it; you approve what changes before it is built.".into()).await {
        eprintln!("Nothing was asked.");
        app.shutdown().await;
        return Ok(Exit::Waiting);
    }
    let work = app.work.replan(args.id, &args.text, &decider(), false).await?;
    let said = if work.status == WorkStatus::Running {
        "Asked. The architects plan it in the next round; `ranzip serve` keeps it moving."
    } else {
        "Asked. It is planned once the work runs again: `ranzip work continue`."
    };
    say(printer, &work, said);
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work replan-approve`: the person's yes to exactly the change they read.
pub(super) async fn approve(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: WorkStartArgs,
) -> Result<Exit, CliError> {
    require_person("Approving a change needs you at a terminal, so that you read what you approve first.")?;
    let app = open_engine(home, tenant, &args.model)?;
    let change = app.work.review(args.id).await?.change;
    let Some(change) = change.filter(|c| c.hash.as_deref() == Some(args.hash.as_str())) else {
        app.shutdown().await;
        return Err(CliError("That is not the change that waits. Run `ranzip work plan` again and read it.".into()));
    };
    let mut out = String::new();
    change_text(&mut out, &change);
    eprint!("{out}");
    if !yes_or_no("Approve the change? The build then follows it.".into()).await {
        eprintln!("Nothing was approved.");
        app.shutdown().await;
        return Ok(Exit::Waiting);
    }
    let work = app.work.approve_replan(args.id, &args.hash, &decider(), false).await?;
    let said = if work.status == WorkStatus::Running {
        "The change is approved."
    } else {
        "The change is approved. It is built once the work runs again: `ranzip work continue`."
    };
    say(printer, &work, said);
    app.shutdown().await;
    Ok(Exit::Done)
}

/// `ranzip work replan-drop`: leave the plan as it was.
pub(super) async fn drop_change(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    id: WorkId,
) -> Result<Exit, CliError> {
    require_person("Dropping a change needs you at a terminal.")?;
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let work = app.work.drop_replan(id, &decider(), false).await?;
    say(printer, &work, "The change was dropped: the plan stays as it was.");
    app.shutdown().await;
    Ok(Exit::Done)
}
