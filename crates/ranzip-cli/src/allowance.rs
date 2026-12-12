//! `ranzip allowance`: the ceiling every envelope is held under (ADR-0103). Looking is free; changing it needs a person at a terminal,
//! because widening it widens what any plan may ask for.

use std::path::Path;

use ranzip_core::{Allowance, SettingsStore, TenantId};
use ranzip_store::{DataDirLock, SqliteSettingsStore, database_path};

use crate::app::CliError;
use crate::cli::{AllowanceCommand, SettingsSetArgs, parse_usd};
use crate::follow::{Exit, Printer};
use crate::render::on_terminal;

/// Run one `allowance` command.
pub async fn allowance(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    command: AllowanceCommand,
) -> Result<Exit, CliError> {
    match command {
        AllowanceCommand::Show => {
            let store = SqliteSettingsStore::open(&database_path(home))?;
            let saved = store.settings(tenant).await?.allowance;
            if printer.json {
                println!("{}", serde_json::to_string(&saved).map_err(|e| CliError(e.to_string()))?);
            } else if let Some(saved) = saved {
                for (key, value) in lines(&saved) {
                    println!("{key:<8} {value}");
                }
            } else {
                eprintln!(
                    "No ceiling is saved yet. The first plan that starts a piece of work proposes one, and approving that plan saves it. \
                     Or set one now with `ranzip allowance set reset default`."
                );
            }
            Ok(Exit::Done)
        }
        AllowanceCommand::Set(args) => {
            if !(on_terminal(&std::io::stdin()) && on_terminal(&std::io::stderr())) {
                return Err(CliError(
                    "Only a person at a terminal may change the ceiling: it decides how far any plan may go.".into(),
                ));
            }
            let _lock = DataDirLock::acquire(home)?;
            let store = SqliteSettingsStore::open(&database_path(home))?;
            let mut settings = store.settings(tenant).await?;
            let changed = apply(settings.allowance.clone().unwrap_or_default(), &args)?;
            changed.validate().map_err(CliError)?;
            settings.allowance = Some(changed.clone());
            store.put_settings(tenant, &settings).await?;
            let shown = lines(&changed).into_iter().find(|(key, _)| *key == args.key).map(|(_, v)| v);
            eprintln!("{} is now {}.", args.key, shown.unwrap_or_else(|| "its default".into()));
            Ok(Exit::Done)
        }
    }
}

fn lines(a: &Allowance) -> Vec<(&'static str, String)> {
    let list = |items: &[String]| if items.is_empty() { "none".to_string() } else { items.join(", ") };
    vec![
        ("cost", format!("${:.2} per piece of work", a.max_cost_micros as f64 / 1_000_000.0)),
        ("minutes", a.max_active_minutes.to_string()),
        ("rounds", a.max_rounds.to_string()),
        ("agents", a.max_agents.to_string()),
        ("disk", format!("{} MB", a.disk_mb)),
        ("access", list(&a.access)),
        ("hosts", list(&a.hosts)),
        ("outbox", list(&a.outbox)),
        ("fetch", if a.fetch_dependencies { "on".into() } else { "off".into() }),
    ]
}

fn number(value: &str, key: &str) -> Result<u32, CliError> {
    value.parse::<u32>().map_err(|_| CliError(format!("{key} takes a whole number, not “{value}”.")))
}

fn names(value: &str) -> Vec<String> {
    if matches!(value.to_ascii_lowercase().as_str(), "none" | "off" | "") {
        return Vec::new();
    }
    value.split(',').map(|v| v.trim().to_ascii_lowercase()).filter(|v| !v.is_empty()).collect()
}

/// `current` with one value changed.
fn apply(mut current: Allowance, args: &SettingsSetArgs) -> Result<Allowance, CliError> {
    let value = args.value.trim();
    match args.key.as_str() {
        "reset" if value == "default" => current = Allowance::default(),
        "reset" => return Err(CliError("reset takes the word default.".into())),
        "cost" => current.max_cost_micros = parse_usd(value).map_err(CliError)?,
        "minutes" => current.max_active_minutes = number(value, "minutes")?,
        "rounds" => current.max_rounds = number(value, "rounds")?,
        "agents" => current.max_agents = number(value, "agents")?,
        "disk" => current.disk_mb = number(value, "disk")?,
        "access" => current.access = names(value),
        "hosts" => current.hosts = names(value),
        "outbox" => current.outbox = names(value),
        "fetch" => {
            current.fetch_dependencies = match value.to_ascii_lowercase().as_str() {
                "on" | "yes" | "true" => true,
                "off" | "no" | "false" => false,
                _ => return Err(CliError("fetch takes on or off.".into())),
            }
        }
        other => {
            return Err(CliError(format!(
                "“{other}” is not part of the ceiling: cost, minutes, rounds, agents, disk, access, hosts, outbox, fetch or reset."
            )));
        }
    }
    Ok(current)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn set(key: &str, value: &str) -> SettingsSetArgs {
        SettingsSetArgs { key: key.into(), value: value.into() }
    }

    #[test]
    fn each_part_of_the_ceiling_is_changed_by_its_own_key_and_what_is_wrong_is_refused() {
        let a = apply(Allowance::default(), &set("cost", "$25")).unwrap();
        assert_eq!(a.max_cost_micros, 25_000_000);
        assert_eq!(apply(a.clone(), &set("hosts", "Docs.rs, crates.io")).unwrap().hosts, ["docs.rs", "crates.io"]);
        assert!(apply(a.clone(), &set("outbox", "none")).unwrap().outbox.is_empty());
        assert!(apply(a.clone(), &set("fetch", "on")).unwrap().fetch_dependencies);
        assert_eq!(apply(a.clone(), &set("reset", "default")).unwrap(), Allowance::default());
        for (key, value) in
            [("cost", "free"), ("minutes", "-1"), ("fetch", "maybe"), ("reset", "all"), ("colour", "red")]
        {
            assert!(apply(a.clone(), &set(key, value)).is_err(), "{key} {value}");
        }
        // A value that parses but makes no sense is caught by the allowance's own check, as the command does.
        assert!(apply(a.clone(), &set("rounds", "0")).unwrap().validate().is_err());
        assert!(apply(a, &set("outbox", "telepathy")).unwrap().validate().is_err());
    }
}
