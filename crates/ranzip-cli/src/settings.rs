//! `ranzip settings`: show and change the settings of the program that are kept in the database ([`AppSettings`]).

use std::path::Path;

use ranzip_core::{AppSettings, Clock, RetentionMode, RetentionReport, SettingsStore, SystemClock, TenantId};
use ranzip_store::{DataDirLock, SqliteRetention, SqliteSettingsStore, database_path};

use crate::app::CliError;
use crate::cli::{BackupsCommand, RetentionCommand, RetentionRunArgs, SettingsCommand, SettingsSetArgs, parse_usd};
use crate::follow::{Exit, Printer};

/// Run one `settings` command. Changing a setting holds the data-folder lock, like every command that writes.
pub async fn settings(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    command: SettingsCommand,
) -> Result<Exit, CliError> {
    match command {
        SettingsCommand::Show => {
            let store = SqliteSettingsStore::open(&database_path(home))?;
            let current = store.settings(tenant).await?;
            if printer.json {
                println!("{}", serde_json::to_string(&current).map_err(|e| CliError(e.to_string()))?);
            } else {
                for (key, value) in lines(&current) {
                    println!("{key:<20} {value}");
                }
            }
            Ok(Exit::Done)
        }
        SettingsCommand::Set(args) => {
            let _lock = DataDirLock::acquire(home)?;
            let store = SqliteSettingsStore::open(&database_path(home))?;
            let mut changed = apply(store.settings(tenant).await?, &args)?;
            if args.key == "telemetry.header" {
                changed = set_header(home, changed, &args.value)?;
            }
            // Turning scans on fetches and checks the models first: the setting is never on without them.
            if args.key == "knowledge.ocr" && changed.knowledge.ocr {
                fetch_models(home).await?;
            }
            store.put_settings(tenant, &changed).await?;
            let shown = lines(&changed).into_iter().find(|(key, _)| *key == args.key).map(|(_, value)| value);
            eprintln!("{} is now {}.", args.key, shown.unwrap_or_default());
            Ok(Exit::Done)
        }
    }
}

/// Run `ranzip retention`.
pub async fn retention(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    command: RetentionCommand,
) -> Result<Exit, CliError> {
    let (dry_run, write) = match command {
        RetentionCommand::Show => (true, false),
        RetentionCommand::Run(RetentionRunArgs { dry_run }) => (dry_run, !dry_run),
    };
    // Changing anything holds the data-folder lock; looking does not.
    let _lock = if write { Some(DataDirLock::acquire(home)?) } else { None };
    let database = database_path(home);
    let settings = SqliteSettingsStore::open(&database)?.load(tenant)?;
    let store = SqliteRetention::open(&database)?;
    let Some(report) = store.pass(tenant, &settings, SystemClock.now(), dry_run).await? else {
        if printer.json {
            println!("{}", serde_json::json!({"enabled": false}));
        } else {
            eprintln!(
                "Retention is off: runs are kept for ever. Turn it on with `ranzip settings set retention.days 90`."
            );
        }
        return Ok(Exit::Done);
    };
    if printer.json {
        println!("{}", serde_json::json!({"enabled": true, "dry_run": dry_run, "report": report}));
    } else {
        println!("{}", describe(&report, &settings, dry_run));
    }
    Ok(Exit::Done)
}

/// Run `ranzip backups`.
pub async fn backups(home: &Path, printer: Printer, command: BackupsCommand) -> Result<Exit, CliError> {
    let database = database_path(home);
    let read = |e: std::io::Error| CliError(format!("The copies could not be read: {e}"));
    let copies = ranzip_store::schema_copies(&database).map_err(read)?;
    match command {
        BackupsCommand::List if printer.json => {
            let items: Vec<_> = copies
                .iter()
                .map(
                    |c| serde_json::json!({"path": c.path, "schema": c.schema, "bytes": c.bytes, "made_at": c.made_at}),
                )
                .collect();
            println!("{}", serde_json::Value::Array(items));
        }
        BackupsCommand::List if copies.is_empty() => {
            eprintln!("No copies. One is made before a newer Ranzip upgrades the database.");
        }
        BackupsCommand::List => {
            for c in &copies {
                println!("schema {:<4} {:>8.1} MB  {}", c.schema, c.bytes as f64 / 1e6, c.path.display());
            }
        }
        BackupsCommand::Delete if copies.is_empty() => eprintln!("There is no copy to delete."),
        BackupsCommand::Delete => {
            crate::work::require_person("Deleting the copies removes your way back, so it needs you at a terminal.")?;
            eprintln!(
                "{} cop(ies) would be deleted. After that an earlier version cannot open your data.",
                copies.len()
            );
            if !crate::follow::ask("Delete them?".into()).await {
                eprintln!("Nothing was deleted.");
                return Ok(Exit::Waiting);
            }
            let removed = ranzip_store::remove_schema_copies(&database)
                .map_err(|e| CliError(format!("Not every copy could be deleted: {e}")))?;
            eprintln!("{removed} deleted.");
        }
    }
    Ok(Exit::Done)
}

fn describe(report: &RetentionReport, settings: &AppSettings, dry_run: bool) -> String {
    let days = settings.retention.days.unwrap_or(0);
    let verb = match (dry_run, settings.retention.mode) {
        (true, RetentionMode::Compact) => "would compact",
        (true, RetentionMode::Delete) => "would delete",
        (false, RetentionMode::Compact) => "compacted",
        (false, RetentionMode::Delete) => "deleted",
    };
    if report.runs == 0 {
        return format!("No run is older than {days} days and finished, so there is nothing to do.");
    }
    let mut text = format!(
        "{} {verb} {} run(s) older than {days} days: {} event(s), {} step(s), {} approval(s) and {} recall(s), about {:.1} MB.",
        if dry_run { "It" } else { "Ranzip" },
        report.runs,
        report.events,
        report.tool_calls,
        report.approvals,
        report.snapshots,
        report.bytes as f64 / 1_048_576.0
    );
    if report.kept_because_referenced > 0 {
        text.push_str(&format!(
            "\n{} run(s) are referred to by a task, a workflow run or a report, so they are compacted, not deleted.",
            report.kept_because_referenced
        ));
    }
    text
}

/// Download the OCR models (when they are not there), check them against their fixed hashes and make sure the engine starts with them.
async fn fetch_models(home: &Path) -> Result<(), CliError> {
    use std::sync::atomic::{AtomicU64, Ordering};
    eprintln!("Downloading the OCR models (about 12 MB, checked against a fixed hash)…");
    let tenth = AtomicU64::new(0);
    let files = ranzip_hub::ocr::install(home, &|p| {
        let now = p.done * 10 / p.total.max(1);
        if tenth.swap(now, Ordering::Relaxed) != now {
            eprintln!("  {}%", now * 10);
        }
    })
    .await?;
    tokio::task::spawn_blocking(move || {
        ranzip_memory::index::ocr::OcrReader::from_files(&files.detection, &files.recognition).map(|_| ())
    })
    .await
    .map_err(|e| CliError(e.to_string()))?
    .map_err(CliError)?;
    eprintln!("The OCR models are ready in {}.", ranzip_hub::ocr::folder(home).display());
    Ok(())
}

/// `telemetry.header` takes `Name: value`, or `off`. The value goes to the system keychain, never to the database or the screen.
fn set_header(home: &Path, mut current: AppSettings, text: &str) -> Result<AppSettings, CliError> {
    let secrets = crate::app::secrets(home, &crate::app::load_config(home)?)?;
    if is_off(text.trim()) {
        let _ = secrets.remove(ranzip_hub::telemetry::HEADER_SECRET);
        current.telemetry.header = None;
        return Ok(current);
    }
    let (name, value) = text
        .split_once(':')
        .map(|(n, v)| (n.trim(), v.trim()))
        .ok_or_else(|| CliError("telemetry.header takes “Name: value”, or off.".into()))?;
    ranzip_hub::telemetry::check_header(name, value)?;
    secrets
        .set(ranzip_hub::telemetry::HEADER_SECRET, &ranzip_core::Secret::new(value))
        .map_err(|e| CliError(format!("The value could not be kept in {}: {e}", secrets.describe())))?;
    current.telemetry.header = Some(name.to_string());
    current.validate()?;
    Ok(current)
}

fn on_off(text: &str, key: &str) -> Result<bool, CliError> {
    match text.to_ascii_lowercase().as_str() {
        "on" | "true" | "yes" => Ok(true),
        "off" | "false" | "no" => Ok(false),
        _ => Err(CliError(format!("{key} takes on or off, not “{text}”."))),
    }
}

fn is_off(text: &str) -> bool {
    matches!(text.to_ascii_lowercase().as_str(), "off" | "none" | "never")
}

/// `current` with one setting changed.
fn apply(mut current: AppSettings, args: &SettingsSetArgs) -> Result<AppSettings, CliError> {
    let value = args.value.trim();
    match args.key.as_str() {
        "context.summaries" => current.context.summaries = on_off(value, &args.key)?,
        "knowledge.ocr" => current.knowledge.ocr = on_off(value, &args.key)?,
        "retention.days" => {
            current.retention.days = if is_off(value) {
                None
            } else {
                Some(value.parse::<u32>().map_err(|_| {
                    CliError("retention.days takes a number of days, or off to keep runs for ever.".into())
                })?)
            };
        }
        "retention.mode" => {
            current.retention.mode = match value.to_ascii_lowercase().as_str() {
                "compact" => RetentionMode::Compact,
                "delete" => RetentionMode::Delete,
                _ => return Err(CliError("retention.mode is compact or delete.".into())),
            };
        }
        "telemetry.endpoint" => {
            current.telemetry.endpoint = if is_off(value) { None } else { Some(value.to_string()) };
        }
        // The name goes in the settings and the value in the keychain: see `set_header`.
        "telemetry.header" => {}
        "assistant.model" => {
            current.assistant.model = (!is_off(value) && value != "default").then(|| value.to_string())
        }
        "assistant.max_steps" => {
            current.assistant.max_iterations = value
                .parse::<u32>()
                .map_err(|_| CliError("assistant.max_steps takes a number from 1 to 100.".into()))?;
        }
        "assistant.max_cost" => {
            current.assistant.no_cost_limit = is_off(value);
            current.assistant.max_cost_micros =
                if is_off(value) { None } else { Some(parse_usd(value).map_err(CliError)?) };
        }
        // The most the requirements and screens of one new system may spend before its build (ADR-0105). It is always limited.
        "design.max_cost" => current.design.max_cost_micros = parse_usd(value).map_err(CliError)?,
        other => {
            return Err(CliError(format!(
                "There is no setting “{other}”. The keys are context.summaries, retention.days, retention.mode, telemetry.endpoint, telemetry.header, knowledge.ocr, assistant.model, assistant.max_steps, assistant.max_cost and design.max_cost."
            )));
        }
    }
    current.validate()?;
    Ok(current)
}

fn lines(settings: &AppSettings) -> Vec<(&'static str, String)> {
    let on = |value: bool| if value { "on" } else { "off" }.to_string();
    vec![
        ("context.summaries", on(settings.context.summaries)),
        ("retention.days", settings.retention.days.map_or_else(|| "off".to_string(), |d| d.to_string())),
        (
            "retention.mode",
            match settings.retention.mode {
                RetentionMode::Compact => "compact",
                RetentionMode::Delete => "delete",
            }
            .to_string(),
        ),
        ("telemetry.endpoint", settings.telemetry.endpoint.clone().unwrap_or_else(|| "off".into())),
        (
            "telemetry.header",
            settings
                .telemetry
                .header
                .as_ref()
                .map_or_else(|| "off".to_string(), |name| format!("{name} (the value is in the keychain)")),
        ),
        ("knowledge.ocr", on(settings.knowledge.ocr)),
        ("assistant.model", settings.assistant.model.clone().unwrap_or_else(|| "default".into())),
        ("assistant.max_steps", settings.assistant.max_iterations.to_string()),
        (
            "assistant.max_cost",
            // What holds for a model with a known price.
            settings
                .assistant
                .cost_limit(true)
                .map_or_else(|| "off".to_string(), |micros| format!("${:.2}", micros as f64 / 1_000_000.0)),
        ),
        ("design.max_cost", format!("${:.2}", settings.design.max_cost_micros as f64 / 1_000_000.0)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(key: &str, value: &str) -> SettingsSetArgs {
        SettingsSetArgs { key: key.into(), value: value.into() }
    }

    #[test]
    fn each_key_changes_its_setting_and_a_bad_value_or_key_says_what_to_use() {
        let start = AppSettings::default();
        assert_eq!(apply(start.clone(), &set("retention.days", "90")).unwrap().retention.days, Some(90));
        assert_eq!(apply(start.clone(), &set("retention.days", "off")).unwrap().retention.days, None);
        assert_eq!(
            apply(start.clone(), &set("retention.mode", "delete")).unwrap().retention.mode,
            RetentionMode::Delete
        );
        assert!(apply(start.clone(), &set("knowledge.ocr", "on")).unwrap().knowledge.ocr);
        assert!(!apply(start.clone(), &set("context.summaries", "off")).unwrap().context.summaries);
        let with_endpoint = apply(start.clone(), &set("telemetry.endpoint", "http://127.0.0.1:4318")).unwrap();
        assert_eq!(with_endpoint.telemetry.endpoint.as_deref(), Some("http://127.0.0.1:4318"));
        let assistant = |key: &str, value: &str| apply(start.clone(), &set(key, value)).unwrap().assistant;
        assert_eq!(assistant("assistant.model", "local/small").model.as_deref(), Some("local/small"));
        assert_eq!(assistant("assistant.model", "off").model, None);
        assert_eq!(assistant("assistant.max_steps", "12").max_iterations, 12);
        assert_eq!(assistant("assistant.max_cost", "0.25").max_cost_micros, Some(250_000));
        assert_eq!(assistant("assistant.max_cost", "off").max_cost_micros, None);
        let shown = lines(&apply(start.clone(), &set("assistant.max_cost", "$2")).unwrap());
        assert!(shown.contains(&("assistant.max_cost", "$2.00".to_string())), "{shown:?}");
        assert!(
            lines(&start).contains(&("design.max_cost", "$1.00".to_string())),
            "the default limit of requirements and screens"
        );
        assert_eq!(apply(start.clone(), &set("design.max_cost", "2.50")).unwrap().design.max_cost_micros, 2_500_000);
        for (key, value) in [
            ("assistant.max_steps", "0"),
            ("assistant.max_steps", "many"),
            ("assistant.max_cost", "-1"),
            ("design.max_cost", "off"),
            ("design.max_cost", "0"),
            ("design.max_cost", "51"),
            ("retention.days", "0"),
            ("retention.days", "soon"),
            ("retention.mode", "shred"),
            ("knowledge.ocr", "maybe"),
            ("telemetry.endpoint", "collector.example.com"),
            ("nothing.here", "on"),
        ] {
            assert!(apply(start.clone(), &set(key, value)).is_err(), "{key} {value}");
        }
    }
}
