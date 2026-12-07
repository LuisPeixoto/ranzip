//! `ranzip provider catalogue|connect|accounts|use|disconnect|rename|remove|enable|disable|detect` and `ranzip models enable|disable`.
//!
//! Arguments are checked before anything touches the network or the keychain. A secret is read from a hidden prompt or from
//! standard input, never from an argument. What runs code (a command that prints a key, a program) is shown and approved first.

use std::collections::BTreeMap;
use std::io::{IsTerminal, Read, Write};
use std::path::Path;

use ranzip_connect::flow::{ConnectRequest, Outcome, put_provider};
use ranzip_connect::{Connect, ConnectError, Services, update::DEFAULT_SOURCE};
use ranzip_core::{MemoryStore, Secret, TenantId};
use ranzip_hub::providers::agents_using;
use ranzip_providers::sigv4::AwsCredentials;
use ranzip_providers::{ProviderConfig, ProvidersConfig, config_path, is_built_in};
use ranzip_store::{Account, SqliteMemoryStore, database_path};
use tokio_util::sync::CancellationToken;

use crate::agents::open_hub;
use crate::app::{CliError, connect, load_config};
use crate::cli::{
    AccountArg, AccountsArgs, CatalogueArgs, ConnectArgs, DetectArgs, ModelRefArg, ModelsAction, ProviderRemoveArgs,
    RenameArgs, SignIn,
};
use crate::follow::{Exit, Printer};

fn fail(error: impl std::fmt::Display) -> CliError {
    CliError(error.to_string())
}

fn save(home: &Path, config: &ProvidersConfig) -> Result<(), CliError> {
    config.save(&config_path(home)).map_err(CliError)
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
    Err(CliError(format!("There is no account “{text}”. `ranzip provider accounts` lists them.")))
}

/// `ranzip provider catalogue`.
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

/// What `--method` means to the shared flow.
fn method_of(method: SignIn) -> ranzip_connect::flow::SignIn {
    use ranzip_connect::flow::SignIn as Flow;
    match method {
        SignIn::Key => Flow::Key,
        SignIn::Env => Flow::Env,
        SignIn::Command => Flow::Command,
        SignIn::Entra => Flow::Entra,
        SignIn::AzureCli => Flow::AzureCli,
        SignIn::AwsKeys => Flow::AwsKeys,
        SignIn::AwsProfile => Flow::AwsProfile,
        SignIn::AwsSso => Flow::AwsSso,
        SignIn::AwsWebIdentity => Flow::AwsWebIdentity,
        SignIn::Google => Flow::Google,
    }
}

/// Read what the method needs and was not given as an option. Secrets come from a hidden prompt or standard input.
fn request_of(args: &ConnectArgs, settings: BTreeMap<String, String>) -> Result<ConnectRequest, CliError> {
    let mut request = ConnectRequest {
        service: args.service.clone(),
        name: args.name.clone(),
        label: args.label.clone(),
        activate: args.activate,
        approve: false,
        settings,
        variable: args.variable.clone(),
        argv: args.command.clone(),
        profile: args.profile.clone(),
        tenant: args.entra_tenant.clone(),
        client_id: args.client_id.clone(),
        role_arn: args.role_arn.clone(),
        token_file: args.token_file.clone(),
        ..ConnectRequest::default()
    };
    let provider = args.service.as_str();
    match args.method {
        SignIn::Key => request.secret = Some(Secret::new(read_secret(&format!("Key for {provider}"), args.stdin)?)),
        SignIn::Entra => {
            need(&args.entra_tenant, "--entra-tenant", "entra")?;
            need(&args.client_id, "--client-id", "entra")?;
            request.secret = Some(Secret::new(read_secret("Client secret", args.stdin)?));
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
            request.aws_keys =
                Some(AwsCredentials { access_key_id: id, secret_access_key: secret, session_token: token });
        }
        SignIn::Google => {
            let file = args
                .file
                .as_deref()
                .ok_or_else(|| CliError("--method google needs --file PATH to the credentials file.".into()))?;
            request.file_text = Some(
                std::fs::read_to_string(file)
                    .map_err(|e| CliError(format!("Cannot read {}: {}.", file.display(), e.kind())))?,
            );
        }
        SignIn::Env => {
            need(&args.variable, "--variable NAME", "env")?;
        }
        SignIn::Command => {
            if args.command.is_empty() {
                return Err(CliError(
                    "--method command needs the command after `--`, such as: -- op read op://vault/key".into(),
                ));
            }
        }
        SignIn::AwsProfile | SignIn::AwsSso => {
            need(&args.profile, "--profile", "aws-profile")?;
            eprintln!(
                "Ranzip will read that profile from your AWS files when it needs the keys, and nothing else in them."
            );
        }
        SignIn::AwsWebIdentity => {
            if args.token_file.is_none() || args.role_arn.is_none() {
                return Err(CliError(
                    "--method aws-web-identity needs --role-arn, --token-file and --set region=…".into(),
                ));
            }
        }
        SignIn::AzureCli => {}
    }
    Ok(request)
}

/// `ranzip provider connect`.
pub async fn connect_service(home: &Path, args: ConnectArgs) -> Result<Exit, CliError> {
    let mut config = load_config(home)?;
    let accounts = connect(home, &config)?;
    let settings = settings_of(&args)?;
    let (services, _) = Services::load(home).map_err(CliError)?;
    let id = args.service.as_str();
    let known = matches!(id, "claude-code" | "ollama" | "lmstudio" | "vllm") || services.get(id).is_some();
    if !known {
        return Err(CliError(format!(
            "There is no service called “{id}”. `ranzip provider catalogue {id}` searches the catalogue."
        )));
    }
    let program = id == "claude-code";
    let flow_method = if program { ranzip_connect::flow::SignIn::Program } else { method_of(args.method) };
    // A local server has no key to ask for unless a method says so.
    let needs_secret = !program && matches!(id, "ollama" | "lmstudio" | "vllm") && args.method == SignIn::Key;
    let mut request = if needs_secret {
        ConnectRequest {
            service: id.to_string(),
            name: args.name.clone(),
            label: args.label.clone(),
            ..ConnectRequest::default()
        }
    } else {
        request_of(&args, settings)?
    };
    let mut outcome = accounts.connect_service(&services, flow_method, &request);
    if let Err(ConnectError::NeedsApproval { command, .. }) = &outcome {
        eprintln!("This will run on your computer:\n\n    {command}\n");
        if !(args.yes || confirm("Approve running exactly this?")) {
            return Err(CliError(
                "Not approved, so nothing was added. Add --yes to approve what you have read.".into(),
            ));
        }
        request.approve = true;
        outcome = accounts.connect_service(&services, flow_method, &request);
    }
    let Outcome::Connected { provider, account } = outcome.map_err(fail)?;
    let name = provider.name.clone();
    put_provider(&mut config, provider);
    save(home, &config)?;
    match account {
        Some(account) => eprintln!("Connected {name} (account “{}”). Try: ranzip provider test {name}", account.label),
        None => eprintln!("Connected {name}. Try: ranzip provider test {name}"),
    }
    Ok(Exit::Done)
}

/// `ranzip provider accounts`.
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
            "No accounts yet. `ranzip provider connect <service>` makes one; a key stored with set-key is the provider's default."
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

/// `ranzip provider use`.
pub fn use_account(home: &Path, args: AccountArg) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let account = find_account(&connect, &args.account)?;
    connect.use_account(&account.id).map_err(fail)?;
    eprintln!("{} now uses the account “{}”.", account.provider, account.label);
    Ok(Exit::Done)
}

/// `ranzip provider disconnect`.
pub fn disconnect(home: &Path, args: AccountArg) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let account = find_account(&connect, &args.account)?;
    connect.disconnect(&account.id).map_err(fail)?;
    eprintln!("Removed the account “{}” of {}, and its secret.", account.label, account.provider);
    Ok(Exit::Done)
}

/// `ranzip provider rename`.
pub fn rename(home: &Path, args: RenameArgs) -> Result<Exit, CliError> {
    let config = load_config(home)?;
    let connect = connect(home, &config)?;
    let account = find_account(&connect, &args.account)?;
    connect.rename(&account.id, &args.label).map_err(fail)?;
    eprintln!("Renamed to “{}”.", args.label);
    Ok(Exit::Done)
}

/// `ranzip provider remove`.
pub async fn remove(home: &Path, printer: Printer, args: ProviderRemoveArgs) -> Result<Exit, CliError> {
    let name = args.name.as_str();
    let config = load_config(home)?;
    let mut next = config.clone();
    let removal = next.remove_provider(name).map_err(CliError)?;
    next.validate().map_err(CliError)?;
    let connect = connect(home, &config)?;
    let accounts: Vec<String> = connect.list(Some(name)).map_err(fail)?.into_iter().map(|a| a.label).collect();
    // Without a keychain there is no key to count; removing says so if one cannot be removed.
    let key = connect.has_own_key(name).unwrap_or(false);
    let tenant = TenantId::local();
    let hub = open_hub(home, &tenant)?;
    let agents = agents_using(&*hub.agents, &tenant, &config, name).await?;
    let embeds = SqliteMemoryStore::open(&database_path(home))?
        .settings(&tenant)
        .await?
        .embedding_model
        .is_some_and(|model| config.leads_to(&model, name));

    eprintln!("Removing {name} deletes:");
    eprintln!("  its settings in providers.toml");
    if !accounts.is_empty() {
        eprintln!("  its accounts and their secrets: {}", accounts.join(", "));
    }
    if key {
        eprintln!("  the key kept under its name");
    }
    for (what, names) in
        [("aliases", &removal.aliases_removed), ("routes that have nothing else", &removal.routes_removed)]
    {
        if !names.is_empty() {
            eprintln!("  {what}: {}", names.join(", "));
        }
    }
    if !removal.routes_changed.is_empty() {
        eprintln!("Routes that lose some of their models: {}", removal.routes_changed.join(", "));
    }
    if !agents.is_empty() {
        eprintln!("Agents that use it: {}. Their runs fail until they are given another model.", agents.join(", "));
    }
    if embeds {
        eprintln!(
            "Documents and memory search by meaning with one of its models; that stops until you choose another."
        );
    }
    if !(args.yes || confirm("Remove it?")) {
        return Err(CliError("Nothing was removed. Add --yes to remove without being asked.".into()));
    }
    connect.forget_provider(name).map_err(fail)?;
    save(home, &next)?;
    if printer.json {
        println!("{}", serde_json::json!({"removed": name, "accounts": accounts, "key": key, "changes": removal}));
    } else if is_built_in(name) {
        eprintln!("Removed {name}. `ranzip provider enable {name}` brings it back.");
    } else {
        eprintln!("Removed {name}.");
    }
    Ok(Exit::Done)
}

/// `ranzip provider enable|disable`.
pub fn set_enabled(home: &Path, name: &str, enabled: bool) -> Result<Exit, CliError> {
    let mut config = load_config(home)?;
    if enabled && config.restore_provider(name) {
        save(home, &config)?;
        eprintln!("{name} is back.");
        return Ok(Exit::Done);
    }
    let Some(instance) = config.instances().into_iter().find(|p| p.name == name) else {
        return Err(CliError(format!("There is no provider called “{name}”.")));
    };
    put_provider(&mut config, ProviderConfig { enabled, ..instance });
    save(home, &config)?;
    eprintln!("{name} is {}.", if enabled { "on" } else { "off" });
    Ok(Exit::Done)
}

/// `ranzip provider detect`.
pub async fn detect(home: &Path, args: DetectArgs) -> Result<Exit, CliError> {
    let found = ranzip_connect::detect(&CancellationToken::new()).await;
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

/// `ranzip models enable|disable`.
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
            "Ranzip does not know the model “{}”. `ranzip models --available` lists what providers offer.",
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
