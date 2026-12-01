//! `zorix provider catalogue|connect|accounts|use|disconnect|rename|enable|disable|detect` and `zorix models enable|disable`.
//!
//! Arguments are checked before anything touches the network or the keychain. A secret is read from a hidden prompt or from
//! standard input, never from an argument. What runs code (a command that prints a key, a program) is shown and approved first.

use std::collections::BTreeMap;
use std::io::{IsTerminal, Read, Write};
use std::path::Path;

use tokio_util::sync::CancellationToken;
use zorix_connect::{Connect, ConnectError, EntraApp, Services, WebIdentity, update::DEFAULT_SOURCE};
use zorix_core::Secret;
use zorix_providers::sigv4::AwsCredentials;
use zorix_providers::{ProviderConfig, ProviderKind, ProvidersConfig, config_path};
use zorix_store::Account;

use crate::app::{CliError, connect, load_config};
use crate::cli::{
    AccountArg, AccountsArgs, CatalogueArgs, ConnectArgs, DetectArgs, ModelRefArg, ModelsAction, RenameArgs, SignIn,
};
use crate::follow::{Exit, Printer};

fn fail(error: impl std::fmt::Display) -> CliError {
    CliError(error.to_string())
}

fn save(home: &Path, config: &ProvidersConfig) -> Result<(), CliError> {
    config.save(&config_path(home)).map_err(CliError)
}

/// Add a provider to the file, replacing one of the same name.
fn put_provider(config: &mut ProvidersConfig, provider: ProviderConfig) {
    match config.providers.iter_mut().find(|p| p.name == provider.name) {
        Some(existing) => *existing = provider,
        None => config.providers.push(provider),
    }
}

/// The first line of standard input (or a hidden prompt), for a secret.
fn read_secret(prompt: &str, from_stdin: bool) -> Result<String, CliError> {
    if from_stdin {
        let mut text = String::new();
        std::io::stdin().take(8192).read_to_string(&mut text)?;
        return Ok(text.lines().next().unwrap_or("").trim().to_string());
    }
    if !std::io::stdin().is_terminal() {
        return Err(CliError("There is no terminal to ask on. Pipe the secret and add --stdin.".into()));
    }
    rpassword::prompt_password(format!("{prompt} (hidden): ")).map_err(CliError::from)
}

fn read_line(prompt: &str) -> Result<String, CliError> {
    if !std::io::stdin().is_terminal() {
        return Err(CliError(format!("{prompt}: there is no terminal to ask on.")));
    }
    eprint!("{prompt}: ");
    std::io::stderr().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(line.trim().to_string())
}

/// Ask a yes/no question. Without a terminal the answer is no.
fn confirm(question: &str) -> bool {
    if !std::io::stdin().is_terminal() {
        return false;
    }
    eprint!("{question} [y/N] ");
    let _ = std::io::stderr().flush();
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer).is_ok() && matches!(answer.trim().to_lowercase().as_str(), "y" | "yes")
}

fn settings_of(args: &ConnectArgs) -> Result<BTreeMap<String, String>, CliError> {
    let mut out = BTreeMap::new();
    for pair in &args.settings {
        let (key, value) = pair
            .split_once('=')
            .ok_or_else(|| CliError(format!("“{pair}” is not key=value, such as region=eu-west-1.")))?;
        if out.insert(key.trim().to_string(), value.trim().to_string()).is_some() {
            return Err(CliError(format!("--set {key} is given twice.")));
        }
    }
    Ok(out)
}

fn need<'a>(value: &'a Option<String>, flag: &str, method: &str) -> Result<&'a str, CliError> {
    value.as_deref().ok_or_else(|| CliError(format!("--method {method} needs {flag}.")))
}

/// The account a person means: an id, or `provider/label`.
fn find_account(connect: &Connect, text: &str) -> Result<Account, CliError> {
    let all = connect.list(None).map_err(fail)?;
    if let Some(found) = all.iter().find(|a| a.id == text) {
        return Ok(found.clone());
    }
    if let Some((provider, label)) = text.split_once('/')
        && let Some(found) = all.iter().find(|a| a.provider == provider && a.label == label)
    {
        return Ok(found.clone());
    }
    Err(CliError(format!("There is no account “{text}”. `zorix provider accounts` lists them.")))
}

/// Handle a command that asked for approval: show it, ask, or refuse.
fn approval<T>(
    result: Result<T, ConnectError>,
    yes: bool,
    again: impl FnOnce() -> Result<T, ConnectError>,
) -> Result<T, CliError> {
    match result {
        Err(ConnectError::NeedsApproval { command, .. }) => {
            eprintln!("This will run on your computer, whenever ZORIX needs the key:\n\n    {command}\n");
            if yes || confirm("Approve running exactly this?") {
                again().map_err(fail)
            } else {
                Err(CliError("Not approved, so nothing was added. Add --yes to approve what you have read.".into()))
            }
        }
        other => other.map_err(fail),
    }
}

/// `zorix provider catalogue`.
pub async fn catalogue(home: &Path, printer: Printer, args: CatalogueArgs) -> Result<Exit, CliError> {
    if args.update {
        let cancel = CancellationToken::new();
        let pending = Services::check_for_update(home, DEFAULT_SOURCE, &cancel).await.map_err(CliError)?;
        let Some(pending) = pending else {
            eprintln!("The catalogue is already the newest.");
            return Ok(Exit::Done);
        };
        let d = &pending.diff;
        eprintln!(
            "Catalogue of {}: {} services added, {} removed; {} models added, {} removed; {} prices changed.",
            pending.services.as_of(),
            d.services_added.len(),
            d.services_removed.len(),
            d.models_added,
            d.models_removed,
            d.price_changes_total
        );
        for change in d.price_changes.iter().take(20) {
            let show = |p: Option<f64>| p.map_or("unknown".to_string(), |v| format!("${v}"));
            eprintln!("  {}/{}: output {} -> {}", change.service, change.model, show(change.from), show(change.to));
        }
        if args.check {
            return Ok(Exit::Done);
        }
        if !(args.yes || confirm("Keep this catalogue?")) {
            return Err(CliError("Not kept. Nothing changed.".into()));
        }
        pending.apply(home).map_err(CliError)?;
        eprintln!("Kept. It is used the next time providers are loaded.");
        return Ok(Exit::Done);
    }
    let (services, why) = Services::load(home).map_err(CliError)?;
    if let Some(why) = why {
        eprintln!("{why}");
    }
    let found = services.search(args.search.as_deref().unwrap_or(""));
    if printer.json {
        let rows: Vec<_> = found
            .iter()
            .map(|s| serde_json::json!({"id": s.id, "name": s.name, "kind": s.kind, "models": s.models.len(), "supported": s.provider_kind().is_some(), "reason": s.unsupported_reason()}))
            .collect();
        println!("{}", serde_json::Value::Array(rows));
        return Ok(Exit::Done);
    }
    for service in found.iter().take(60) {
        println!(
            "{:<28} {:<34} {:<22} {:>5} models  {}",
            service.id,
            service.name.chars().take(34).collect::<String>(),
            service.kind,
            service.models.len(),
            service.unsupported_reason().map(|_| "not in this version").unwrap_or("")
        );
    }
    if found.len() > 60 {
        eprintln!("…and {} more. Narrow the search.", found.len() - 60);
    }
    eprintln!("{} services, from {}. {}", services.all().len(), services.as_of(), services.source());
    Ok(Exit::Done)
}

/// `zorix provider connect`.
pub async fn connect_service(home: &Path, args: ConnectArgs) -> Result<Exit, CliError> {
    let mut config = load_config(home)?;
    let accounts = connect(home, &config)?;
    let settings = settings_of(&args)?;
    let id = args.service.as_str();
    if id == "claude-code" {
        return connect_claude_code(home, &mut config, &accounts, &args);
    }
    let (services, _) = Services::load(home).map_err(CliError)?;
    let local_kind = match id {
        "ollama" => Some(ProviderKind::Ollama),
        "lmstudio" => Some(ProviderKind::Lmstudio),
        "vllm" => Some(ProviderKind::Vllm),
        _ => None,
    };
    let provider = match (local_kind, services.get(id)) {
        (Some(kind), _) => ProviderConfig {
            name: args.name.clone().unwrap_or_else(|| id.to_string()),
            ..ProviderConfig::builtin(kind)
        },
        (None, Some(service)) => service.provider_config(args.name.as_deref(), &settings).map_err(CliError)?,
        (None, None) => {
            return Err(CliError(format!(
                "There is no service called “{id}”. `zorix provider catalogue {id}` searches the catalogue."
            )));
        }
    };
    let name = provider.name.clone();
    let key_needed = provider.kind.needs_key() || args.method != SignIn::Key;
    let activate = args.activate;
    let label = args.label.as_str();
    if key_needed {
        sign_in(&accounts, &name, label, activate, &args)?;
    }
    put_provider(&mut config, provider);
    save(home, &config)?;
    eprintln!(
        "Connected {name}{}. Try: zorix provider test {name}",
        if key_needed { format!(" (account “{label}”)") } else { String::new() }
    );
    Ok(Exit::Done)
}

fn sign_in(
    accounts: &Connect,
    provider: &str,
    label: &str,
    activate: bool,
    args: &ConnectArgs,
) -> Result<(), CliError> {
    let yes = args.yes;
    match args.method {
        SignIn::Key => {
            let key = read_secret(&format!("Key for {provider}"), args.stdin)?;
            accounts.connect_key(provider, label, &Secret::new(key), activate).map_err(fail)?;
        }
        SignIn::Env => {
            let variable = need(&args.variable, "--variable NAME", "env")?;
            accounts.connect_env(provider, label, variable, activate).map_err(fail)?;
        }
        SignIn::Command => {
            if args.command.is_empty() {
                return Err(CliError(
                    "--method command needs the command after `--`, such as: -- op read op://vault/key".into(),
                ));
            }
            let argv = args.command.clone();
            approval(accounts.connect_command(provider, label, &argv, false, activate), yes, || {
                accounts.connect_command(provider, label, &argv, true, activate)
            })?;
        }
        SignIn::AzureCli => {
            approval(accounts.connect_azure_cli(provider, label, false, activate), yes, || {
                accounts.connect_azure_cli(provider, label, true, activate)
            })?;
        }
        SignIn::Entra => {
            let tenant = need(&args.entra_tenant, "--entra-tenant", "entra")?;
            let client_id = need(&args.client_id, "--client-id", "entra")?;
            let secret = read_secret("Client secret", args.stdin)?;
            accounts
                .connect_entra(
                    provider,
                    label,
                    &EntraApp { tenant, client_id, authority: None },
                    &Secret::new(secret),
                    activate,
                )
                .map_err(fail)?;
        }
        SignIn::AwsKeys => {
            let (id, secret, token) = if args.stdin {
                let mut text = String::new();
                std::io::stdin().take(8192).read_to_string(&mut text)?;
                let mut lines = text.lines().map(str::trim);
                (
                    lines.next().unwrap_or("").to_string(),
                    lines.next().unwrap_or("").to_string(),
                    lines.next().filter(|l| !l.is_empty()).map(str::to_string),
                )
            } else {
                let id = read_line("Access key id")?;
                let secret = read_secret("Secret access key", false)?;
                let token = read_secret("Session token (leave empty if none)", false)?;
                (id, secret, Some(token).filter(|t| !t.is_empty()))
            };
            accounts
                .connect_aws_keys(
                    provider,
                    label,
                    &AwsCredentials { access_key_id: id, secret_access_key: secret, session_token: token },
                    activate,
                )
                .map_err(fail)?;
        }
        SignIn::AwsProfile | SignIn::AwsSso => {
            let profile = need(&args.profile, "--profile", "aws-profile")?;
            eprintln!(
                "ZORIX will read the profile “{profile}” from your AWS files when it needs the keys, and nothing else in them."
            );
            accounts
                .connect_aws_profile(provider, label, profile, args.method == SignIn::AwsSso, None, activate)
                .map_err(fail)?;
        }
        SignIn::AwsWebIdentity => {
            let role = need(&args.role_arn, "--role-arn", "aws-web-identity")?;
            let file = args
                .token_file
                .as_deref()
                .ok_or_else(|| CliError("--method aws-web-identity needs --token-file.".into()))?;
            let region = args
                .settings
                .iter()
                .find_map(|s| s.strip_prefix("region="))
                .ok_or_else(|| CliError("--method aws-web-identity needs --set region=…".into()))?;
            accounts
                .connect_aws_web_identity(
                    provider,
                    label,
                    &WebIdentity { role_arn: role, token_file: file, region, sts_url: None },
                    activate,
                )
                .map_err(fail)?;
        }
        SignIn::Google => {
            let file = args
                .file
                .as_deref()
                .ok_or_else(|| CliError("--method google needs --file PATH to the credentials file.".into()))?;
            let text = std::fs::read_to_string(file)
                .map_err(|e| CliError(format!("Cannot read {}: {}.", file.display(), e.kind())))?;
            accounts.connect_google(provider, label, &text, activate).map_err(fail)?;
        }
    }
    Ok(())
}

fn connect_claude_code(
    home: &Path,
    config: &mut ProvidersConfig,
    accounts: &Connect,
    args: &ConnectArgs,
) -> Result<Exit, CliError> {
    let Some(found) = accounts.find_claude_code() else {
        return Err(CliError("Claude Code was not found on this computer. Install it, and run this again.".into()));
    };
    eprintln!(
        "Found Claude Code at {}{}.\nZORIX will run this program to answer in text, in an empty folder, with its tools, plugins and settings switched off. It uses your own sign-in and your subscription.",
        found.path.display(),
        found.version.as_ref().map(|v| format!(" (it says: {v})")).unwrap_or_default()
    );
    if !(args.yes || confirm("Approve running exactly this program?")) {
        return Err(CliError("Not approved, so nothing was added. Add --yes to approve what you have read.".into()));
    }
    let mut provider = accounts.approve_claude_code(&found.path).map_err(fail)?;
    if let Some(name) = &args.name {
        provider.name = name.clone();
    }
    let name = provider.name.clone();
    put_provider(config, provider);
    save(home, config)?;
    eprintln!("Connected {name}. It answers in text only, so it is offered for work that needs no tools.");
    Ok(Exit::Done)
}

/// `zorix provider accounts`.
pub fn accounts(home: &Path, printer: Printer, args: AccountsArgs) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let list = connect.list(args.provider.as_deref()).map_err(fail)?;
    if printer.json {
        println!("{}", serde_json::to_string(&list)?);
        return Ok(Exit::Done);
    }
    if list.is_empty() {
        eprintln!(
            "No accounts yet. `zorix provider connect <service>` makes one; a key stored with set-key is the provider's default."
        );
    }
    for a in &list {
        println!(
            "{} {:<22} {:<16} {:<14} {}",
            if a.active { "*" } else { " " },
            a.id,
            format!("{}/{}", a.provider, a.label),
            a.method,
            a.last_used_at.map_or("never used".into(), |_| "used".to_string())
        );
    }
    Ok(Exit::Done)
}

/// `zorix provider use`.
pub fn use_account(home: &Path, args: AccountArg) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let account = find_account(&connect, &args.account)?;
    connect.use_account(&account.id).map_err(fail)?;
    eprintln!("{} now uses the account “{}”.", account.provider, account.label);
    Ok(Exit::Done)
}

/// `zorix provider disconnect`.
pub fn disconnect(home: &Path, args: AccountArg) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let account = find_account(&connect, &args.account)?;
    connect.disconnect(&account.id).map_err(fail)?;
    eprintln!("Removed the account “{}” of {}, and its secret.", account.label, account.provider);
    Ok(Exit::Done)
}

/// `zorix provider rename`.
pub fn rename(home: &Path, args: RenameArgs) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let account = find_account(&connect, &args.account)?;
    connect.rename(&account.id, &args.label).map_err(fail)?;
    eprintln!("Renamed to “{}”.", args.label);
    Ok(Exit::Done)
}

/// `zorix provider enable|disable`.
pub fn set_enabled(home: &Path, name: &str, enabled: bool) -> Result<Exit, CliError> {
    let mut config = load_config(home)?;
    let Some(instance) = config.instances().into_iter().find(|p| p.name == name) else {
        return Err(CliError(format!("There is no provider called “{name}”.")));
    };
    put_provider(&mut config, ProviderConfig { enabled, ..instance });
    save(home, &config)?;
    eprintln!("{name} is {}.", if enabled { "on" } else { "off" });
    Ok(Exit::Done)
}

/// `zorix provider detect`.
pub async fn detect(home: &Path, args: DetectArgs) -> Result<Exit, CliError> {
    let found = zorix_connect::detect(&CancellationToken::new()).await;
    if found.is_empty() {
        eprintln!("No local model server answered at its usual port (Ollama 11434, LM Studio 1234, vLLM 8000).");
        return Ok(Exit::Done);
    }
    let mut config = load_config(home)?;
    for server in &found {
        println!("{:<10} {}  {} model(s)", server.kind.as_str(), server.url, server.models.len());
        if args.add {
            put_provider(&mut config, server.provider_config());
        }
    }
    if args.add {
        save(home, &config)?;
        eprintln!("Added to providers.toml.");
    }
    Ok(Exit::Done)
}

/// `zorix models enable|disable`.
pub async fn model_action(home: &Path, action: ModelsAction) -> Result<Exit, CliError> {
    let (reference, off): (ModelRefArg, bool) = match action {
        ModelsAction::Enable(r) => (r, false),
        ModelsAction::Disable(r) => (r, true),
    };
    let (provider, model) = reference
        .model
        .split_once('/')
        .ok_or_else(|| CliError("Name a model as provider/model, such as anthropic/claude-opus-5-5.".into()))?;
    let mut config = load_config(home)?;
    let router = crate::app::open_router(home, &crate::cli::ModelArgs::default_demo())?;
    let mut info = router.model_info(provider, model).ok_or_else(|| {
        CliError(format!(
            "ZORIX does not know the model “{}”. `zorix models --available` lists what providers offer.",
            reference.model
        ))
    })?;
    info.disabled = off;
    config.models.retain(|m| !(m.provider == provider && m.id == model));
    config.models.push(info);
    save(home, &config)?;
    eprintln!("{} is {}.", reference.model, if off { "turned off" } else { "allowed" });
    Ok(Exit::Done)
}
