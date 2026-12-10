//! Building the router from `providers.toml`, asking providers what they offer, and reporting their state.

use std::sync::Arc;
use std::time::Duration;

use ranzip_core::{ModelGateway, Secret};
use tokio_util::sync::CancellationToken;

use crate::adapter::Discover;
use crate::anthropic::{AnthropicGateway, AnthropicOptions};
use crate::bedrock::{BedrockGateway, BedrockOptions};
use crate::catalog::{Catalog, ModelInfo};
use crate::config::{ProviderConfig, ProviderKind, ProvidersConfig};
use crate::gemini::{GeminiGateway, GeminiOptions};
use crate::http::{Extras, HttpClient, HttpConfig, validate_base_url};
use crate::ollama::{OllamaGateway, OllamaOptions};
use crate::openai_chat::{Auth, Listing, OpenAiChatGateway, OpenAiChatOptions};
use crate::openai_responses::{OpenAiOptions, OpenAiResponsesGateway};
use crate::router::{ProviderEntry, Router};
use crate::secrets::{ChainStore, EnvStore, KeychainStore, SecretStore};

/// The model the default is built around when Anthropic has a key.
pub const DEFAULT_ANTHROPIC_MODEL: &str = "anthropic/claude-opus-5-5";

/// The environment variables keys may come from: the usual ones and each provider's `api_key_env`.
pub fn env_store_for(config: &ProvidersConfig) -> EnvStore {
    config
        .instances()
        .iter()
        .filter_map(|p| p.api_key_env.as_ref().map(|var| (p.name.clone(), var.clone())))
        .fold(EnvStore::new(), |env, (name, var)| env.with_variable(&name, &var))
}

/// The secret store the apps use: environment variables (including each provider's `api_key_env`), then the keychain.
pub fn standard_secrets(config: &ProvidersConfig) -> Arc<dyn SecretStore> {
    secrets_with(config, true)
}

/// The same, with the keychain left out when `keychain` is false (servers, CI and tests: `RANZIP_SECRETS=env`).
pub fn secrets_with(config: &ProvidersConfig, keychain: bool) -> Arc<dyn SecretStore> {
    let env = env_store_for(config);
    let mut stores: Vec<Arc<dyn SecretStore>> = vec![Arc::new(env)];
    if keychain {
        stores.push(Arc::new(KeychainStore::new()));
    }
    Arc::new(ChainStore::new(stores))
}

/// The catalogue: what ships with Ranzip plus the models in the configuration.
pub fn catalog_for(config: &ProvidersConfig) -> Result<Catalog, String> {
    let mut catalog = Catalog::embedded();
    for model in &config.models {
        catalog.insert(model.clone())?;
    }
    Ok(catalog)
}

/// Build the router: one gateway per enabled provider instance, plus the simulated models when `sim` is given.
pub fn build_router(
    config: &ProvidersConfig,
    secrets: Arc<dyn SecretStore>,
    sim: Option<Arc<dyn ModelGateway>>,
    local_only: bool,
) -> Result<Router, String> {
    config.validate()?;
    let catalog = catalog_for(config)?;
    build_router_with(config, secrets, sim, local_only, catalog, &Hooks::default())
}

/// What the layer above lends the router: the say of a person about a program that is run.
#[derive(Clone)]
pub struct Hooks {
    /// Whether the program at a path was approved. Without it, nothing that runs a program is used.
    pub executable_approved: crate::claude_code::Approved,
}

impl Default for Hooks {
    fn default() -> Self {
        Self { executable_approved: Arc::new(|_| false) }
    }
}

/// The same, with a catalogue made by the caller (the one that adds the models of the services a person connected).
pub fn build_router_with(
    config: &ProvidersConfig,
    secrets: Arc<dyn SecretStore>,
    sim: Option<Arc<dyn ModelGateway>>,
    local_only: bool,
    catalog: Catalog,
    hooks: &Hooks,
) -> Result<Router, String> {
    config.validate()?;
    let catalog = Arc::new(catalog);
    let mut entries: Vec<ProviderEntry> = Vec::new();
    for instance in config.instances().into_iter().filter(|p| p.enabled) {
        let url = validate_base_url(instance.url()).map_err(|e| format!("Provider “{}”: {e}", instance.name))?;
        let http = HttpClient::new(&instance.name, http_config(&instance))?.with_extras(Extras {
            headers: instance.headers.iter().map(|(k, v)| (k.clone(), v.clone())).collect(),
            body: instance.body.clone(),
            secrets: Some(secrets.clone()),
        });
        let name = instance.name.as_str();
        let (gateway, discover): (Arc<dyn ModelGateway>, Option<Arc<dyn Discover>>) = match instance.kind {
            ProviderKind::Anthropic => {
                let g = Arc::new(AnthropicGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    AnthropicOptions { cache_ttl: instance.cache_ttl, ..AnthropicOptions::default() },
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::AnthropicCompatible => {
                // Other servers do not know the beta that re-runs a declined request on a fallback model.
                let g = Arc::new(AnthropicGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    AnthropicOptions {
                        server_fallbacks: false,
                        cache_ttl: instance.cache_ttl,
                        ..AnthropicOptions::default()
                    },
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::Openai => {
                let g = Arc::new(OpenAiResponsesGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    OpenAiOptions::default(),
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::OpenaiChat => {
                let g = Arc::new(OpenAiChatGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    OpenAiChatOptions::default(),
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::Bedrock => {
                let region = instance.region.clone().unwrap_or_default();
                // Without an address of its own, the usual one for the region.
                let url = match &instance.base_url {
                    Some(_) => url,
                    None => validate_base_url(&crate::bedrock::runtime_address(&region))
                        .map_err(|e| format!("Provider “{}”: {e}", instance.name))?,
                };
                let g = Arc::new(BedrockGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    BedrockOptions { region, ..BedrockOptions::default() },
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::ClaudeCode => {
                let command = instance.command.clone().unwrap_or_default();
                let g = Arc::new(crate::claude_code::ClaudeCodeGateway::new(
                    name,
                    &command,
                    hooks.executable_approved.clone(),
                    catalog.clone(),
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::Vertex => {
                let g = Arc::new(OpenAiChatGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    OpenAiChatOptions {
                        require_key: Some(true),
                        listing: Listing::None,
                        ..OpenAiChatOptions::default()
                    },
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::Azure => {
                let g = Arc::new(OpenAiChatGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    OpenAiChatOptions { listing: Listing::Azure, auth: Auth::Azure, ..OpenAiChatOptions::default() },
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::Lmstudio | ProviderKind::Vllm => {
                // A key is optional: a server on another computer may want one, a local one usually does not.
                let listing = if instance.kind == ProviderKind::Lmstudio { Listing::LmStudio } else { Listing::Vllm };
                let g = Arc::new(OpenAiChatGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    OpenAiChatOptions { require_key: Some(false), listing, ..OpenAiChatOptions::default() },
                )?);
                (g.clone(), Some(g))
            }
            ProviderKind::Gemini => {
                let g = Arc::new(GeminiGateway::new(
                    name,
                    http,
                    &url,
                    secrets.clone(),
                    name,
                    catalog.clone(),
                    GeminiOptions::default(),
                ));
                (g.clone(), Some(g))
            }
            ProviderKind::Ollama => {
                let g = Arc::new(OllamaGateway::new(name, http, &url, catalog.clone(), OllamaOptions::default()));
                (g.clone(), Some(g))
            }
            ProviderKind::Sim => continue,
        };
        let local = instance.is_local();
        // A keychain that cannot be read does not hide the provider: the call will say why it failed.
        let missing_key = instance.kind.needs_key() && !local && matches!(secrets.present(&instance.name), Ok(false));
        entries.push(ProviderEntry { config: instance, gateway, local, discover, missing_key });
    }
    if let Some(sim) = sim {
        entries.push(ProviderEntry {
            config: ProviderConfig::builtin(ProviderKind::Sim),
            gateway: sim,
            local: true,
            discover: None,
            missing_key: false,
        });
    }
    let mut router = Router::new(entries, config.clone(), (*catalog).clone()).local_only(local_only);
    if let Some(default) = default_for(config, &secrets) {
        router = router.with_default(&default);
    }
    Ok(router)
}

/// The limits of one provider's connection: the defaults, changed by what the configuration sets.
fn http_config(instance: &ProviderConfig) -> HttpConfig {
    let mut config = HttpConfig::default();
    let millis = Duration::from_millis;
    if let Some(ms) = instance.timeout.first_answer_ms {
        config.first_answer_timeout = Some(millis(ms));
    }
    if let Some(ms) = instance.timeout.between_pieces_ms {
        config.stream_idle_timeout = millis(ms);
    }
    if let Some(ms) = instance.timeout.total_ms {
        config.total_timeout = Some(millis(ms));
    }
    config
}

/// The default model when the configuration does not set one: Anthropic's, if there is a key for it.
fn default_for(config: &ProvidersConfig, secrets: &Arc<dyn SecretStore>) -> Option<String> {
    if config.alias.contains_key("default") {
        return None; // the router resolves the alias itself
    }
    let has_key = |name: &str| matches!(secrets.present(name), Ok(true));
    let anthropic_on = config.instances().iter().any(|p| p.name == "anthropic" && p.enabled);
    (anthropic_on && has_key("anthropic")).then(|| DEFAULT_ANTHROPIC_MODEL.to_string())
}

/// Whether a provider has what it needs to be used.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyStatus {
    /// It needs no key (a local server).
    NotNeeded,
    /// A key is stored (or set in the environment).
    Present,
    /// It needs a key and there is none.
    Missing,
    /// The keychain could not be read, and why.
    Unavailable(String),
}

/// One line of `ranzip provider list`.
#[derive(Clone, Debug)]
pub struct ProviderStatus {
    /// The instance name.
    pub name: String,
    /// Its kind.
    pub kind: ProviderKind,
    /// Its address.
    pub url: String,
    /// On this computer.
    pub local: bool,
    /// Turned on.
    pub enabled: bool,
    /// Its key.
    pub key: KeyStatus,
}

/// The state of every provider instance in the configuration.
pub fn provider_statuses(config: &ProvidersConfig, secrets: &Arc<dyn SecretStore>) -> Vec<ProviderStatus> {
    config
        .instances()
        .into_iter()
        .map(|p| {
            let key = if !p.kind.needs_key() && !matches!(secrets.present(&p.name), Ok(true)) {
                KeyStatus::NotNeeded
            } else {
                match secrets.present(&p.name) {
                    Ok(true) => KeyStatus::Present,
                    Ok(false) if p.kind.needs_key() && !p.is_local() => KeyStatus::Missing,
                    Ok(false) => KeyStatus::NotNeeded,
                    Err(e) => KeyStatus::Unavailable(e.to_string()),
                }
            };
            ProviderStatus {
                name: p.name.clone(),
                kind: p.kind,
                url: p.url().to_string(),
                local: p.is_local(),
                enabled: p.enabled,
                key,
            }
        })
        .collect()
}

/// What discovery found at one provider.
#[derive(Clone, Debug)]
pub struct Discovered {
    /// The provider instance.
    pub provider: String,
    /// The models, or why they could not be listed.
    pub models: Result<Vec<ModelInfo>, String>,
}

/// Ask every provider that has what it needs (a key, or a local address) which models it offers, and teach the router.
pub async fn discover_all(router: &Router, cancel: &CancellationToken) -> Vec<Discovered> {
    let mut out = Vec::new();
    let mut names: Vec<String> = router.providers().into_iter().map(|p| p.config.name).collect();
    names.sort_unstable();
    for name in names {
        let Some(entry) = router.provider(&name) else { continue };
        let Some(discover) = &entry.discover else { continue };
        if !entry.config.enabled {
            continue;
        }
        let result = discover.discover(cancel).await.map_err(|e| e.to_string());
        if let Ok(models) = &result {
            router.learn(models.clone());
        }
        out.push(Discovered { provider: name, models: result });
    }
    out
}

/// A name for a key for display, never the key itself.
pub fn describe_secret(secret: &Secret) -> String {
    format!("{} characters", secret.expose().chars().count())
}

/// The embeddings models a person can choose: what Ollama has installed, and the known models of the providers that have
/// a key (those are only in the catalogue, and send text to the cloud). A provider that cannot be asked is reported, not hidden.
pub async fn embedding_choices(
    router: &Router,
    cancel: &CancellationToken,
) -> (Vec<crate::embed::EmbeddingChoice>, Vec<(String, String)>) {
    let mut choices = Vec::new();
    let mut problems = Vec::new();
    let mut names: Vec<String> = router.providers().into_iter().map(|p| p.config.name).collect();
    names.sort_unstable();
    for name in names {
        let Some(entry) = router.provider(&name) else { continue };
        if !entry.config.enabled {
            continue;
        }
        let kind = entry.config.kind.as_str();
        if let Some(discover) = &entry.discover {
            match discover.discover_embeddings(cancel).await {
                Ok(found) => choices.extend(found),
                Err(error) => problems.push((name.to_string(), error.to_string())),
            }
        }
        if kind == "openai" || kind == "gemini" {
            choices.extend(crate::embed::EMBEDDING_MODELS.iter().filter(|m| m.kind == kind).map(|m| {
                crate::embed::EmbeddingChoice {
                    provider: name.to_string(),
                    id: m.id.to_string(),
                    dimensions: Some(m.dimensions),
                    max_input_tokens: Some(m.max_input_tokens),
                    local: entry.local,
                    installed: true,
                }
            }));
        }
    }
    (choices, problems)
}
