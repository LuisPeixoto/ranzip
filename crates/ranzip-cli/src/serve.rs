//! `ranzip serve`: the workflow host, headless (ADR-0034).
//!
//! It takes the data folder like any other program that runs things, starts the schedules, the event triggers and the runs that
//! were waiting, and stays until Ctrl-C. Webhooks listen only when asked, and on this computer unless an address says otherwise.

use std::path::Path;
use std::sync::Arc;

use ranzip_core::{StepKind, TenantId, WorkflowStore};
use ranzip_workflows::{DEFAULT_WEBHOOK_ADDRESS, parse_address};

use crate::app::{CliError, open_engine, secrets};
use crate::cli::ServeArgs;
use crate::follow::{Exit, Printer};

pub async fn serve(home: &Path, tenant: TenantId, printer: Printer, args: ServeArgs) -> Result<Exit, CliError> {
    let webhook = match (&args.bind, args.webhooks) {
        (Some(address), _) => Some(parse_address(address).map_err(|e| CliError(e.to_string()))?),
        (None, true) => Some(parse_address(DEFAULT_WEBHOOK_ADDRESS).map_err(|e| CliError(e.to_string()))?),
        (None, false) => None,
    };
    let app = open_engine(home, &tenant, &args.model)?;
    let config = crate::app::load_config(home)?;
    let workflows = app.workflows.clone();
    let tickers: Vec<Arc<dyn ranzip_workflows::host::Ticker>> = vec![
        ranzip_projects::runtime::ticker(&app.projects),
        ranzip_workforce::runtime::ticker(&app.workforce),
        ranzip_work::runtime::ticker(&app.work),
    ];
    // The servers that were left on, as in the app: workflows use their tools. This does not wait for them; a run that needs one does.
    if let Err(error) = app.hub.manager.start_all().await {
        eprintln!("ranzip: some MCP servers did not start: {error}");
    }
    let host = workflows
        .start_host_with(secrets(home, &config)?, webhook, tickers)
        .await
        .map_err(|e| CliError(e.to_string()))?;
    // Plans a program that stopped was applying go on from where they were.
    match app.assistant.executor.recover().await {
        Ok(recovery) => {
            for (id, why) in &recovery.failed {
                eprintln!("ranzip: the plan {id} could not be taken up: {why}");
            }
        }
        Err(error) => eprintln!("ranzip: plans were not taken up: {error}"),
    }

    let all = workflows.store.workflows(&tenant).await.map_err(|e| CliError(e.to_string()))?;
    let on = all.iter().filter(|w| w.enabled).count();
    let listening = host.webhook_addr();
    if printer.json {
        println!(
            "{}",
            serde_json::json!({"serving": true, "workflows_on": on, "webhooks": listening.map(|a| a.to_string())})
        );
    } else {
        println!(
            "ranzip: serving {on} workflow{} (schedules, events and runs that were waiting).",
            if on == 1 { "" } else { "s" }
        );
        match listening {
            Some(address) => {
                let hooks = all
                    .iter()
                    .filter(|w| w.enabled)
                    .any(|w| w.draft.triggers().any(|t| matches!(t.kind, StepKind::Webhook { .. })));
                println!("ranzip: webhooks arrive on http://{address}/hooks/<workflow>/<secret>.");
                if hooks {
                    println!("ranzip: `ranzip workflow webhook <name>` shows a workflow's address.");
                }
            }
            None => println!("ranzip: webhooks are off (add --webhooks to receive them)."),
        }
        println!("ranzip: press Ctrl-C to stop.");
    }
    // Old runs are compacted or deleted as the settings say, once a day while this program runs.
    let stop = tokio_util::sync::CancellationToken::new();
    let retention =
        ranzip_store::SqliteRetention::open(&ranzip_store::database_path(home)).map_err(|e| CliError(e.to_string()))?;
    let job =
        retention.run_daily(tenant.clone(), app.settings.clone(), Arc::new(ranzip_core::SystemClock), stop.clone());
    let _ = tokio::signal::ctrl_c().await;
    stop.cancel();
    let _ = job.await;
    host.shutdown().await;
    app.shutdown().await;
    Ok(Exit::Done)
}
