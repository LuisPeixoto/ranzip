//! The commands behind connecting to model providers (ADR-0073 to 0078): the catalogue, the ways to sign in, the accounts of
//! a provider, the local servers, and what a person turns off. The rules are in `ranzip-connect`; these only ask and answer.
//!
//! A change to `providers.toml`, to a key or to an account is used from the next call on: the router reads the
//! configuration again, and calls under way finish as they started. A secret goes from the field to the keychain and is
//! not logged or returned.

use std::collections::BTreeMap;

use ranzip_connect::flow::{ConnectRequest, Outcome, SignIn, put_provider};
use ranzip_connect::{ConnectError, Services as Catalogue};
use ranzip_core::{MemoryStore, Secret};
use ranzip_hub::providers::agents_using;
use ranzip_providers::sigv4::AwsCredentials;
use ranzip_providers::{ProvidersConfig, config_path, is_built_in};
use serde::{Deserialize, Serialize};
use tauri::State;

use crate::state::{AppState, Services};
use crate::ui_error::{UiError, ui};

fn services(state: &AppState) -> Result<&Services, UiError> {
    state.services()
}

fn load(services: &Services) -> Result<ProvidersConfig, UiError> {
    ProvidersConfig::load(&config_path(&services.home)).map_err(UiError::message)
}

/// Read `providers.toml`, change it, use it and keep it. One change at a time, so that none is lost.
fn change(services: &Services, edit: impl FnOnce(&mut ProvidersConfig) -> Result<(), UiError>) -> Result<(), UiError> {
    let _one = services.providers_file.lock();
    let mut config = load(services)?;
    edit(&mut config)?;
    ranzip_connect::apply_config(
        &services.router,
        &config,
        &services.accounts,
        Some(services.sim.clone()),
        &config_path(&services.home),
    )
    .map_err(UiError::message)
}

/// Build the router again from the file as it is, because a key, an account or the catalogue changed.
pub(crate) fn reread(services: &Services) -> Result<(), UiError> {
    let _one = services.providers_file.lock();
    let config = load(services)?;
    ranzip_connect::reload_router(&services.router, &config, &services.accounts, Some(services.sim.clone()))
        .map_err(UiError::message)
}

/// Run a change away from the threads that answer the window: it may ask the keychain, which can be slow.
async fn in_background<T: Send + 'static>(
    state: &AppState,
    work: impl FnOnce(&Services) -> Result<T, UiError> + Send + 'static,
) -> Result<T, UiError> {
    let services = state.services_arc()?;
    tokio::task::spawn_blocking(move || work(&services)).await.map_err(ui)?
}

/// Ask the servers on this computer which models they have, so that they can be chosen (see `Connect::learn_local`).
async fn learn_local(state: &AppState) -> Result<(), UiError> {
    let services = state.services_arc()?;
    services.accounts.learn_local(&services.router, &tokio_util::sync::CancellationToken::new()).await;
    Ok(())
}

/// Use what was changed in `providers.toml` outside the app. Says whether anything had changed.
#[tauri::command]
pub async fn reload_providers(state: State<'_, AppState>) -> Result<bool, UiError> {
    let changed = in_background(&state, |services| {
        if load(services)? == *services.router.config() {
            return Ok(false);
        }
        reread(services)?;
        Ok(true)
    })
    .await?;
    learn_local(&state).await?;
    Ok(changed)
}

/// A setting a service asks for.
#[derive(Serialize)]
pub struct SettingRow {
    key: String,
    label: String,
}

/// A service in the catalogue.
#[derive(Serialize)]
pub struct ServiceRow {
    id: String,
    name: String,
    kind: String,
    models: usize,
    /// Whether this version can connect to it.
    supported: bool,
    reason: Option<String>,
    settings: Vec<SettingRow>,
    /// The ways to sign in, best first.
    methods: Vec<String>,
}

/// The result of a search.
#[derive(Serialize)]
pub struct ServiceSearch {
    total: usize,
    as_of: String,
    note: Option<String>,
    rows: Vec<ServiceRow>,
}

fn methods_for(kind: &str) -> Vec<&'static str> {
    match kind {
        "azure" => vec!["key", "entra", "azure-cli", "env", "command"],
        "bedrock" => vec!["key", "aws-keys", "aws-profile", "aws-sso", "aws-web-identity", "command"],
        "vertex" => vec!["google"],
        "claude-code" => vec!["program"],
        "lmstudio" | "vllm" | "ollama" => vec!["none", "key", "env"],
        _ => vec!["key", "env", "command"],
    }
}

fn row(service: &ranzip_connect::Service) -> ServiceRow {
    let reason = service.unsupported_reason();
    ServiceRow {
        id: service.id.clone(),
        name: service.name.clone(),
        kind: service.kind.clone(),
        models: service.models.len(),
        supported: reason.is_none(),
        reason,
        settings: service.settings.iter().map(|s| SettingRow { key: s.key.clone(), label: s.label.clone() }).collect(),
        methods: methods_for(&service.kind).into_iter().map(String::from).collect(),
    }
}

/// Look through the catalogue by name. Claude Code, which is not a service, is offered when the search could mean it.
#[tauri::command]
pub fn search_services(state: State<'_, AppState>, query: String) -> Result<ServiceSearch, UiError> {
    let services = services(&state)?;
    let (catalogue, note) = Catalogue::load(&services.home).map_err(UiError::message)?;
    let mut found = catalogue.search(&query);
    // With nothing typed, the services most people come for are first; the rest follow in the order of the catalogue.
    if query.trim().is_empty() {
        const FIRST: &[&str] = &[
            "anthropic",
            "openai",
            "google",
            "groq",
            "openrouter",
            "amazon-bedrock",
            "azure",
            "google-vertex",
            "mistral",
            "deepseek",
            "togetherai",
            "xai",
        ];
        found.sort_by_key(|s| FIRST.iter().position(|id| *id == s.id).unwrap_or(FIRST.len()));
    }
    let mut rows: Vec<ServiceRow> = Vec::new();
    if "claude code".contains(&query.trim().to_lowercase()) {
        rows.push(ServiceRow {
            id: "claude-code".into(),
            name: "Claude Code (on this computer)".into(),
            kind: "claude-code".into(),
            models: 3,
            supported: true,
            reason: None,
            settings: Vec::new(),
            methods: methods_for("claude-code").into_iter().map(String::from).collect(),
        });
    }
    let total = found.len();
    rows.extend(found.into_iter().take(60).map(row));
    Ok(ServiceSearch { total, as_of: catalogue.as_of().to_string(), note, rows })
}

/// An account, as the screen shows it. Never carries a secret or a command's arguments beyond what is shown for approval.
#[derive(Serialize)]
pub struct AccountRow {
    id: String,
    provider: String,
    label: String,
    method: String,
    active: bool,
    last_used_at: Option<i64>,
    /// For a command account: the command, as the person approved it.
    command: Option<String>,
    approved: Option<bool>,
}

#[tauri::command]
pub async fn list_accounts(state: State<'_, AppState>) -> Result<Vec<AccountRow>, UiError> {
    let services = services(&state)?;
    let accounts = services.accounts.clone();
    tokio::task::spawn_blocking(move || {
        let list = accounts.list(None).map_err(ui)?;
        Ok::<_, UiError>(
            list.into_iter()
                .map(|a| {
                    let argv: Option<Vec<String>> = a.detail["argv"]
                        .as_array()
                        .map(|v| v.iter().filter_map(|x| x.as_str().map(String::from)).collect());
                    let approved = argv.as_ref().map(|argv| accounts.command_is_approved(&a.provider, argv));
                    AccountRow {
                        id: a.id,
                        provider: a.provider,
                        label: a.label,
                        method: a.method,
                        active: a.active,
                        last_used_at: a.last_used_at,
                        command: argv.map(|argv| ranzip_connect::command::display(&argv)),
                        approved,
                    }
                })
                .collect(),
        )
    })
    .await
    .map_err(ui)?
}

#[tauri::command]
pub async fn use_account(state: State<'_, AppState>, id: String) -> Result<(), UiError> {
    in_background(&state, move |services| {
        services.accounts.use_account(&id).map_err(ui)?;
        reread(services)
    })
    .await
}

#[tauri::command]
pub async fn rename_account(state: State<'_, AppState>, id: String, label: String) -> Result<(), UiError> {
    let accounts = services(&state)?.accounts.clone();
    tokio::task::spawn_blocking(move || accounts.rename(&id, &label).map_err(ui)).await.map_err(ui)?
}

#[tauri::command]
pub async fn remove_account(state: State<'_, AppState>, id: String) -> Result<(), UiError> {
    in_background(&state, move |services| {
        services.accounts.disconnect(&id).map_err(ui)?;
        reread(services)
    })
    .await
}

#[tauri::command]
pub async fn revoke_account_command(state: State<'_, AppState>, id: String) -> Result<(), UiError> {
    let accounts = services(&state)?.accounts.clone();
    tokio::task::spawn_blocking(move || accounts.revoke_command(&id).map_err(ui)).await.map_err(ui)?
}

/// What a person entered to connect. Secrets are in `secret`, `aws_secret_access_key` and `file_text`.
#[derive(Deserialize)]
pub struct ConnectInput {
    /// Add an account to this provider, which exists already, instead of connecting to a service.
    provider: Option<String>,
    service: String,
    method: String,
    name: Option<String>,
    label: String,
    activate: bool,
    approve: bool,
    settings: BTreeMap<String, String>,
    secret: Option<String>,
    variable: Option<String>,
    command: Option<String>,
    profile: Option<String>,
    tenant: Option<String>,
    client_id: Option<String>,
    role_arn: Option<String>,
    token_file: Option<String>,
    aws_access_key_id: Option<String>,
    aws_secret_access_key: Option<String>,
    aws_session_token: Option<String>,
    file_text: Option<String>,
}

/// How a connect ended.
#[derive(Serialize)]
#[serde(tag = "status", rename_all = "snake_case")]
pub enum ConnectOutcome {
    /// Done. The provider is in the file and in use.
    Connected { provider: String },
    /// A command or a program runs code: show it and ask.
    NeedsApproval { command: String },
}

#[tauri::command]
pub async fn connect_provider(state: State<'_, AppState>, input: ConnectInput) -> Result<ConnectOutcome, UiError> {
    let method: SignIn =
        if input.method == "none" { SignIn::Key } else { input.method.parse().map_err(UiError::message)? };
    let secret_free = input.method == "none";
    let mut request = ConnectRequest {
        service: input.service.clone(),
        name: input.name.filter(|n| !n.trim().is_empty()),
        label: input.label,
        activate: input.activate,
        approve: input.approve,
        settings: input.settings,
        secret: input.secret.filter(|s| !s.is_empty()).map(Secret::new),
        variable: input.variable.filter(|v| !v.trim().is_empty()),
        argv: input.command.map(|c| shell_words(&c)).unwrap_or_default(),
        profile: input.profile.filter(|v| !v.trim().is_empty()),
        tenant: input.tenant.filter(|v| !v.trim().is_empty()),
        client_id: input.client_id.filter(|v| !v.trim().is_empty()),
        role_arn: input.role_arn.filter(|v| !v.trim().is_empty()),
        token_file: input.token_file.filter(|v| !v.trim().is_empty()).map(Into::into),
        file_text: input.file_text.filter(|v| !v.trim().is_empty()),
        ..ConnectRequest::default()
    };
    if let (Some(id), Some(secret)) =
        (input.aws_access_key_id.filter(|v| !v.is_empty()), input.aws_secret_access_key.filter(|v| !v.is_empty()))
    {
        request.aws_keys = Some(AwsCredentials {
            access_key_id: id,
            secret_access_key: secret,
            session_token: input.aws_session_token.filter(|t| !t.is_empty()),
        });
    }
    let existing = input.provider.filter(|p| !p.trim().is_empty());
    in_background(&state, move |services| {
        if let Some(provider) = existing {
            return match services.accounts.add_account(&provider, method, &request) {
                Ok(_) => {
                    reread(services)?;
                    Ok(ConnectOutcome::Connected { provider })
                }
                Err(ConnectError::NeedsApproval { command, .. }) => Ok(ConnectOutcome::NeedsApproval { command }),
                Err(other) => Err(ui(other)),
            };
        }
        let (catalogue, _) = Catalogue::load(&services.home).map_err(UiError::message)?;
        // A local server with nothing to sign in with is only added.
        let result = if secret_free {
            local_provider(&request)
        } else {
            services.accounts.connect_service(&catalogue, method, &request)
        };
        match result {
            Ok(Outcome::Connected { provider, .. }) => {
                let name = provider.name.clone();
                change(services, |config| {
                    put_provider(config, provider);
                    Ok(())
                })?;
                Ok(ConnectOutcome::Connected { provider: name })
            }
            Err(ConnectError::NeedsApproval { command, .. }) => Ok(ConnectOutcome::NeedsApproval { command }),
            Err(other) => Err(ui(other)),
        }
    })
    .await
}

/// A local server added without a credential.
fn local_provider(request: &ConnectRequest) -> Result<Outcome, ConnectError> {
    let kind = match request.service.as_str() {
        "ollama" => ranzip_providers::ProviderKind::Ollama,
        "lmstudio" => ranzip_providers::ProviderKind::Lmstudio,
        "vllm" => ranzip_providers::ProviderKind::Vllm,
        other => return Err(ConnectError::Invalid(format!("“{other}” needs a way to sign in."))),
    };
    let provider = ranzip_providers::ProviderConfig {
        name: request.name.clone().unwrap_or_else(|| request.service.clone()),
        ..ranzip_providers::ProviderConfig::builtin(kind)
    };
    Ok(Outcome::Connected { provider, account: None })
}

/// Split a command line into words, honouring double quotes. No shell is involved: this only separates the arguments.
fn shell_words(text: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut current = String::new();
    let (mut quoted, mut any) = (false, false);
    for c in text.chars() {
        match c {
            '"' => {
                quoted = !quoted;
                any = true;
            }
            c if c.is_whitespace() && !quoted => {
                if any {
                    words.push(std::mem::take(&mut current));
                    any = false;
                }
            }
            c => {
                current.push(c);
                any = true;
            }
        }
    }
    if any {
        words.push(current);
    }
    words
}

#[tauri::command]
pub async fn set_provider_enabled(state: State<'_, AppState>, name: String, enabled: bool) -> Result<(), UiError> {
    in_background(&state, move |services| {
        change(services, |config| {
            let instance = config
                .instances()
                .into_iter()
                .find(|p| p.name == name)
                .ok_or_else(|| UiError::message(format!("There is no provider called “{name}”.")))?;
            put_provider(config, ranzip_providers::ProviderConfig { enabled, ..instance });
            Ok(())
        })
    })
    .await?;
    learn_local(&state).await
}

#[tauri::command]
pub async fn set_model_enabled(
    state: State<'_, AppState>,
    provider: String,
    model: String,
    enabled: bool,
) -> Result<(), UiError> {
    in_background(&state, move |services| {
        let mut info = services
            .router
            .model_info(&provider, &model)
            .ok_or_else(|| UiError::message(format!("Ranzip does not know the model “{provider}/{model}”.")))?;
        info.disabled = !enabled;
        change(services, |config| {
            config.models.retain(|m| !(m.provider == provider && m.id == model));
            config.models.push(info);
            Ok(())
        })
    })
    .await
}

/// What `default` means: the model a task, the assistant and a piece of work use when none is named.
#[tauri::command]
pub async fn set_default_model(state: State<'_, AppState>, reference: Option<String>) -> Result<(), UiError> {
    in_background(&state, move |services| {
        change(services, |config| config.set_default(reference.as_deref()).map_err(UiError::message))
    })
    .await
}

#[tauri::command]
pub async fn set_local_only(state: State<'_, AppState>, on: bool) -> Result<(), UiError> {
    in_background(&state, move |services| {
        change(services, |config| {
            config.local_only = on;
            Ok(())
        })
    })
    .await
}

/// What removing a provider would take, for the dialog that asks.
#[derive(Serialize)]
pub struct ProviderRemoval {
    built_in: bool,
    /// The labels of its accounts, which go with their secrets.
    accounts: Vec<String>,
    /// A key is kept under its name.
    key: bool,
    routes_changed: Vec<String>,
    routes_removed: Vec<String>,
    aliases_removed: Vec<String>,
    /// Agents whose usual model can go to it.
    agents: Vec<String>,
    /// Search by meaning (documents and memory) uses one of its models.
    embeddings: bool,
}

#[tauri::command]
pub async fn provider_removal(state: State<'_, AppState>, name: String) -> Result<ProviderRemoval, UiError> {
    let services = services(&state)?;
    let config = load(services)?;
    let mut next = config.clone();
    let removal = next.remove_provider(&name).map_err(UiError::message)?;
    next.validate().map_err(UiError::message)?;
    let agents = agents_using(&*services.hub.agents, &services.tenant, &config, &name).await.map_err(ui)?;
    let embeddings = services
        .memory_store
        .settings(&services.tenant)
        .await
        .map_err(ui)?
        .embedding_model
        .is_some_and(|model| config.leads_to(&model, &name));
    let (accounts, key, name) = in_background(&state, move |services| {
        let accounts: Vec<String> =
            services.accounts.list(Some(&name)).map_err(ui)?.into_iter().map(|a| a.label).collect();
        // Without a keychain there is no key to count; removing says so if one cannot be removed.
        let key = services.accounts.has_own_key(&name).unwrap_or(false);
        Ok((accounts, key, name))
    })
    .await?;
    Ok(ProviderRemoval {
        built_in: is_built_in(&name),
        accounts,
        key,
        routes_changed: removal.routes_changed,
        routes_removed: removal.routes_removed,
        aliases_removed: removal.aliases_removed,
        agents,
        embeddings,
    })
}

/// Remove a provider: its accounts and keys, and what in `providers.toml` only pointed at it.
#[tauri::command]
pub async fn remove_provider(state: State<'_, AppState>, name: String) -> Result<(), UiError> {
    in_background(&state, move |services| {
        change(services, |config| {
            config.remove_provider(&name).map_err(UiError::message)?;
            // Checked before anything is deleted: a key does not go for a change that cannot be made.
            config.validate().map_err(UiError::message)?;
            services.accounts.forget_provider(&name).map_err(ui)?;
            Ok(())
        })
    })
    .await
}

/// The built-in providers that were removed, which can be brought back.
#[tauri::command]
pub fn removed_providers(state: State<'_, AppState>) -> Result<Vec<String>, UiError> {
    Ok(services(&state)?.router.config().removed.clone())
}

#[tauri::command]
pub async fn restore_provider(state: State<'_, AppState>, name: String) -> Result<(), UiError> {
    in_background(&state, move |services| {
        change(services, |config| {
            if config.restore_provider(&name) {
                Ok(())
            } else {
                Err(UiError::message(format!("{name} was not removed.")))
            }
        })
    })
    .await
}

/// A model of one provider.
#[derive(Serialize)]
pub struct ProviderModel {
    id: String,
    name: String,
    context_window: u64,
    input_price: Option<f64>,
    output_price: Option<f64>,
    enabled: bool,
    /// The variants that can follow `#`: the effort levels of a model that thinks, and those written in the file.
    variants: Vec<String>,
}

#[tauri::command]
pub fn list_provider_models(state: State<'_, AppState>, provider: String) -> Result<Vec<ProviderModel>, UiError> {
    let services = services(&state)?;
    let mut rows: Vec<ProviderModel> = services
        .router
        .known_models()
        .into_iter()
        .filter(|m| m.provider == provider && m.kind == ranzip_providers::ModelKind::Chat)
        .map(|m| {
            let mut variants: Vec<String> = if m.thinking {
                ["low", "medium", "high", "xhigh", "max"].map(String::from).to_vec()
            } else {
                Vec::new()
            };
            let own = services.router.provider(&provider).map(|p| p.config.variants.clone()).unwrap_or_default();
            for v in own.iter().chain(m.variants.iter()) {
                if !variants.contains(&v.name) {
                    variants.push(v.name.clone());
                }
            }
            ProviderModel {
                id: m.id.clone(),
                name: if m.display_name.is_empty() { m.id.clone() } else { m.display_name.clone() },
                context_window: m.context_window,
                input_price: m.price.map(|p| p.input),
                output_price: m.price.map(|p| p.output),
                enabled: !m.disabled,
                variants,
            }
        })
        .collect();
    rows.sort_by(|a, b| a.id.cmp(&b.id));
    Ok(rows)
}

/// A local server that answered.
#[derive(Serialize)]
pub struct DetectedRow {
    kind: String,
    url: String,
    models: usize,
    added: bool,
}

#[tauri::command]
pub async fn detect_local(state: State<'_, AppState>) -> Result<Vec<DetectedRow>, UiError> {
    let services = services(&state)?;
    let config = load(services)?;
    let found = ranzip_connect::detect(&tokio_util::sync::CancellationToken::new()).await;
    Ok(found
        .into_iter()
        .map(|d| DetectedRow {
            kind: d.kind.as_str().to_string(),
            url: d.url.clone(),
            models: d.models.len(),
            added: config
                .providers
                .iter()
                .any(|p| p.kind == d.kind && p.base_url.as_deref().is_none_or(|u| u == d.url)),
        })
        .collect())
}

#[tauri::command]
pub async fn add_local(state: State<'_, AppState>, kind: String, url: String) -> Result<(), UiError> {
    let kind = match kind.as_str() {
        "ollama" => ranzip_providers::ProviderKind::Ollama,
        "lmstudio" => ranzip_providers::ProviderKind::Lmstudio,
        "vllm" => ranzip_providers::ProviderKind::Vllm,
        other => return Err(UiError::message(format!("“{other}” is not a local server Ranzip looks for."))),
    };
    in_background(&state, move |services| {
        change(services, |config| {
            put_provider(
                config,
                ranzip_providers::ProviderConfig {
                    base_url: Some(url),
                    ..ranzip_providers::ProviderConfig::builtin(kind)
                },
            );
            Ok(())
        })
    })
    .await?;
    learn_local(&state).await
}

/// What a new catalogue changes.
#[derive(Serialize)]
pub struct CatalogueDiff {
    as_of: String,
    services_added: usize,
    services_removed: usize,
    models_added: usize,
    models_removed: usize,
    price_changes_total: usize,
    price_changes: Vec<PriceChangeRow>,
}

#[derive(Serialize)]
pub struct PriceChangeRow {
    model: String,
    from: Option<f64>,
    to: Option<f64>,
}

/// Download the newest catalogue and say what it changes. Nothing is kept until `apply_catalogue`.
#[tauri::command]
pub async fn check_catalogue(state: State<'_, AppState>) -> Result<Option<CatalogueDiff>, UiError> {
    let services = services(&state)?;
    let pending = Catalogue::check_for_update(
        &services.home,
        ranzip_connect::update::DEFAULT_SOURCE,
        &tokio_util::sync::CancellationToken::new(),
    )
    .await
    .map_err(UiError::message)?;
    let Some(pending) = pending else {
        *services.pending_catalogue.lock() = None;
        return Ok(None);
    };
    let d = &pending.diff;
    let out = CatalogueDiff {
        as_of: pending.services.as_of().to_string(),
        services_added: d.services_added.len(),
        services_removed: d.services_removed.len(),
        models_added: d.models_added,
        models_removed: d.models_removed,
        price_changes_total: d.price_changes_total,
        price_changes: d
            .price_changes
            .iter()
            .take(30)
            .map(|c| PriceChangeRow { model: format!("{}/{}", c.service, c.model), from: c.from, to: c.to })
            .collect(),
    };
    *services.pending_catalogue.lock() = Some(pending);
    Ok(Some(out))
}

#[tauri::command]
pub async fn apply_catalogue(state: State<'_, AppState>) -> Result<(), UiError> {
    in_background(&state, |services| {
        let pending = services
            .pending_catalogue
            .lock()
            .take()
            .ok_or_else(|| UiError::message("There is no new catalogue waiting. Check for one first."))?;
        pending.apply(&services.home).map_err(UiError::message)?;
        reread(services)
    })
    .await
}
