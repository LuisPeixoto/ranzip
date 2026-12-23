//! `providers.toml`: which providers exist, how models are named and which routes there are.
//!
//! The file is optional: with none, Ranzip offers each built-in provider that has a key (or, for Ollama, answers). It never
//! holds a key: a key in the file is refused with a message that says where keys go (ADR-0011).

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::catalog::ModelInfo;
use crate::http::validate_base_url;

/// The file name inside the data folder.
pub const FILE_NAME: &str = "providers.toml";

/// Where the file lives for a data folder.
pub fn config_path(data_dir: &Path) -> PathBuf {
    data_dir.join(FILE_NAME)
}

/// Which API family a provider speaks.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProviderKind {
    /// Anthropic's Messages API.
    Anthropic,
    /// OpenAI's Responses API.
    Openai,
    /// A Chat Completions server (OpenRouter, Groq, vLLM, LM Studio, or OpenAI itself for older models).
    OpenaiChat,
    /// A server that speaks Anthropic's Messages API at its own address (a gateway, a proxy, a regional host).
    AnthropicCompatible,
    /// Google's `generateContent` API.
    Gemini,
    /// Amazon Bedrock's Converse API, signed with AWS Signature Version 4 or sent with a Bedrock API key.
    Bedrock,
    /// The Claude Code installed on this computer, run as a child process that answers in text (ADR-0078). It uses the
    /// person's own sign-in; Ranzip never sees it. Its tools are switched off.
    ClaudeCode,
    /// Google Vertex AI through its OpenAI-compatible endpoint: Gemini and the partner models that endpoint serves, named
    /// `publisher/model` (such as `google/gemini-2.5-flash`). The credential is an access token.
    Vertex,
    /// Azure OpenAI and Azure AI services: Chat Completions at the resource's own address, where a model is a deployment
    /// the person made. A key goes in `api-key`; a token from Microsoft Entra ID goes in `Authorization`.
    Azure,
    /// LM Studio's local server: Chat Completions, with the real context length of each model read from its own listing.
    Lmstudio,
    /// A vLLM server: Chat Completions, with each model's `max_model_len` as its window.
    Vllm,
    /// Ollama's native API, with discovery.
    Ollama,
    /// The built-in simulated models. Reserved: it cannot be configured.
    Sim,
}

impl ProviderKind {
    /// Where the provider is when no address is configured.
    pub fn default_base_url(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "https://api.anthropic.com",
            ProviderKind::Openai => "https://api.openai.com/v1",
            ProviderKind::OpenaiChat => "https://api.openai.com/v1",
            // The address is always the person's own: `validate` asks for it.
            ProviderKind::AnthropicCompatible => "https://api.anthropic.com",
            ProviderKind::Gemini => "https://generativelanguage.googleapis.com",
            ProviderKind::Bedrock => "https://bedrock-runtime.us-east-1.amazonaws.com",
            ProviderKind::ClaudeCode => "http://127.0.0.1",
            ProviderKind::Vertex => {
                "https://us-central1-aiplatform.googleapis.com/v1/projects/example/locations/us-central1/endpoints/openapi"
            }
            // Always the person's own resource: `validate` asks for the address.
            ProviderKind::Azure => "https://example.openai.azure.com/openai/v1",
            ProviderKind::Lmstudio => "http://127.0.0.1:1234/v1",
            ProviderKind::Vllm => "http://127.0.0.1:8000/v1",
            ProviderKind::Ollama => "http://127.0.0.1:11434",
            ProviderKind::Sim => "http://127.0.0.1",
        }
    }

    /// True when the provider normally needs an API key.
    pub fn needs_key(&self) -> bool {
        !matches!(
            self,
            ProviderKind::Ollama
                | ProviderKind::Lmstudio
                | ProviderKind::Vllm
                | ProviderKind::ClaudeCode
                | ProviderKind::Sim
        )
    }

    /// The name used in the file and in messages.
    pub fn as_str(&self) -> &'static str {
        match self {
            ProviderKind::Anthropic => "anthropic",
            ProviderKind::Openai => "openai",
            ProviderKind::OpenaiChat => "openai-chat",
            ProviderKind::AnthropicCompatible => "anthropic-compatible",
            ProviderKind::Gemini => "gemini",
            ProviderKind::Azure => "azure",
            ProviderKind::Bedrock => "bedrock",
            ProviderKind::Vertex => "vertex",
            ProviderKind::ClaudeCode => "claude-code",
            ProviderKind::Lmstudio => "lmstudio",
            ProviderKind::Vllm => "vllm",
            ProviderKind::Ollama => "ollama",
            ProviderKind::Sim => "sim",
        }
    }
}

fn yes() -> bool {
    true
}

/// Well-known servers that speak the Chat Completions API: `(name, address, needs a key)`.
pub const CHAT_PRESETS: &[(&str, &str, bool)] = &[
    ("openrouter", "https://openrouter.ai/api/v1", true),
    ("groq", "https://api.groq.com/openai/v1", true),
    ("together", "https://api.together.xyz/v1", true),
    ("lmstudio", "http://127.0.0.1:1234/v1", false),
    ("vllm", "http://127.0.0.1:8000/v1", false),
];

/// One provider instance.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProviderConfig {
    /// The instance name: the prefix of model references and the name of its key.
    pub name: String,
    /// Which API family it speaks.
    pub kind: ProviderKind,
    /// Its address. Defaults to the kind's usual address. HTTPS, or HTTP to a loopback address.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub base_url: Option<String>,
    /// An environment variable that may hold its key, besides the usual ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub api_key_env: Option<String>,
    /// Turn it off without deleting it.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Extra headers on every request. A value is text, `{env:NAME}` (read when the call is made) or `{secret:NAME}` (a
    /// key in the keychain). A header that looks like a credential must be one of the two references.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub headers: BTreeMap<String, String>,
    /// Extra fields laid over the top level of every request body.
    #[serde(default, skip_serializing_if = "serde_json::Map::is_empty")]
    pub body: serde_json::Map<String, serde_json::Value>,
    /// Timeouts, in milliseconds.
    #[serde(default, skip_serializing_if = "Timeouts::is_default")]
    pub timeout: Timeouts,
    /// How long the provider keeps a cached prompt.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cache_ttl: Option<crate::catalog::CacheTtl>,
    /// The program a provider runs (Claude Code): an absolute path, which a person approved.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub command: Option<String>,
    /// The region of a cloud that has them (Amazon Bedrock): the address is made from it, and requests are signed for it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub region: Option<String>,
    /// Named sets of settings for every model of this provider, laid under the model's own variants of the same name.
    #[serde(default, rename = "variant", skip_serializing_if = "Vec::is_empty")]
    pub variants: Vec<crate::catalog::Variant>,
}

/// Timeouts of one provider, in milliseconds. Left out, the defaults of [`crate::http::HttpConfig`] apply.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Timeouts {
    /// Until the first answer (the response headers) arrives.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub first_answer_ms: Option<u64>,
    /// Between two pieces of a streamed answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub between_pieces_ms: Option<u64>,
    /// For the whole call, streamed or not.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub total_ms: Option<u64>,
}

impl Timeouts {
    fn is_default(&self) -> bool {
        *self == Timeouts::default()
    }
}

/// What the person allows and denies, on top of `local_only`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Policy {
    /// Providers that are never used, by instance name.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub deny_providers: Vec<String>,
    /// When not empty, only these providers are used.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub allow_providers: Vec<String>,
}

impl Policy {
    /// Why a provider may not be used, when it may not.
    pub fn refuses(&self, provider: &str) -> Option<String> {
        if self.deny_providers.iter().any(|p| p == provider) {
            return Some("the policy denies this provider".into());
        }
        if !self.allow_providers.is_empty() && !self.allow_providers.iter().any(|p| p == provider) {
            return Some("the policy does not allow this provider".into());
        }
        None
    }

    fn is_empty(&self) -> bool {
        self.deny_providers.is_empty() && self.allow_providers.is_empty()
    }
}

impl ProviderConfig {
    /// An instance of a kind with defaults, named after the kind.
    pub fn builtin(kind: ProviderKind) -> Self {
        Self {
            name: kind.as_str().to_string(),
            kind,
            base_url: None,
            api_key_env: None,
            enabled: true,
            headers: BTreeMap::new(),
            body: serde_json::Map::new(),
            timeout: Timeouts::default(),
            cache_ttl: None,
            command: None,
            region: None,
            variants: Vec::new(),
        }
    }

    /// The address in use.
    pub fn url(&self) -> &str {
        self.base_url.as_deref().unwrap_or_else(|| self.kind.default_base_url())
    }

    /// True when the provider's address is on this computer.
    pub fn is_local(&self) -> bool {
        validate_base_url(self.url()).ok().and_then(|u| u.host_str().map(crate::http::is_loopback)).unwrap_or(false)
    }
}

/// What a route needs a model to be able to do.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Capability {
    /// Ask for tools.
    Tools,
    /// Read images.
    Vision,
}

/// How a route orders the candidates that qualify.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// As listed.
    #[default]
    Listed,
    /// Cheapest output price first (models with no known price last).
    Cheapest,
    /// Fastest latency class first.
    Fastest,
    /// Highest quality tier first.
    Best,
}

/// A named policy for choosing among models.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RouteConfig {
    /// The route's name, used as `route:<name>`.
    pub name: String,
    /// The models to consider, as `provider/model`.
    #[serde(default)]
    pub candidates: Vec<String>,
    /// Candidates that cannot do these things are skipped.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub require: Vec<Capability>,
    /// How to order the candidates that qualify.
    #[serde(default)]
    pub order: Order,
    /// Only use providers on this computer.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_only: bool,
    /// Candidates for the first call of an execution, when different from `candidates`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub start: Option<Vec<String>>,
    /// Candidates for calls after tool results.
    #[serde(default, rename = "continue", skip_serializing_if = "Option::is_none")]
    pub continue_: Option<Vec<String>>,
    /// Candidates for a call repeated after a rejected answer.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry: Option<Vec<String>>,
}

/// The whole file.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProvidersConfig {
    /// Only use providers on this computer, for every route.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub local_only: bool,
    /// Built-in providers the person removed. Connecting one again takes it off this list.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub removed: Vec<String>,
    /// Provider instances (besides the built-in ones, which can be overridden by name).
    #[serde(default, rename = "provider", skip_serializing_if = "Vec::is_empty")]
    pub providers: Vec<ProviderConfig>,
    /// Models to add to the catalogue or whose numbers to override.
    #[serde(default, rename = "model", skip_serializing_if = "Vec::is_empty")]
    pub models: Vec<ModelInfo>,
    /// Short names for models: `fast = "anthropic/claude-haiku-5-5"`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub alias: BTreeMap<String, String>,
    /// Routes.
    #[serde(default, rename = "route", skip_serializing_if = "Vec::is_empty")]
    pub routes: Vec<RouteConfig>,
    /// Providers that are denied or the only ones allowed.
    #[serde(default, skip_serializing_if = "Policy::is_empty")]
    pub policy: Policy,
}

/// The providers Ranzip has without anything in the file.
const BUILT_IN: [ProviderKind; 4] =
    [ProviderKind::Anthropic, ProviderKind::Openai, ProviderKind::Gemini, ProviderKind::Ollama];

/// Whether `name` is a provider Ranzip has without anything in the file.
pub fn is_built_in(name: &str) -> bool {
    BUILT_IN.iter().any(|kind| kind.as_str() == name)
}

/// What leaving a provider out changed besides the provider itself.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize)]
pub struct Removal {
    /// Routes that lost candidates.
    pub routes_changed: Vec<String>,
    /// Routes that had nothing else and are gone.
    pub routes_removed: Vec<String>,
    /// Aliases that pointed at its models, or at a route that is gone.
    pub aliases_removed: Vec<String>,
}

/// A model as a person writes it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Selector {
    /// `provider/model`. The model may itself contain slashes (`openrouter/openai/some-model`).
    Model {
        /// The provider instance.
        provider: String,
        /// The model id.
        model: String,
        /// The variant after the `#`, when there is one.
        variant: Option<String>,
    },
    /// `route:<name>`.
    Route(String),
    /// A short name from `[alias]`.
    Alias(String),
}

impl Selector {
    /// Parse what a person typed.
    pub fn parse(text: &str) -> Result<Selector, String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Name a model, such as anthropic/claude-opus-5-5.".into());
        }
        if let Some(name) = text.strip_prefix("route:") {
            return slug(name, "route").map(|()| Selector::Route(name.to_string()));
        }
        match text.split_once('/') {
            Some((provider, model)) if !model.is_empty() => {
                slug(provider, "provider")?;
                // A variant is the part after the last `#`; model ids with a `#` of their own are not expected.
                let (model, variant) = match model.rsplit_once('#') {
                    Some((model, variant)) => {
                        if model.is_empty() {
                            return Err(format!("“{text}” has no model before the #."));
                        }
                        let named = crate::catalog::Variant { name: variant.to_string(), ..Default::default() };
                        named.check(text)?;
                        (model, Some(variant.to_string()))
                    }
                    None => (model, None),
                };
                Ok(Selector::Model { provider: provider.to_string(), model: model.to_string(), variant })
            }
            Some(_) => Err(format!("“{text}” has no model after the slash.")),
            None => slug(text, "alias").map(|()| Selector::Alias(text.to_string())),
        }
    }
}

fn slug(text: &str, what: &str) -> Result<(), String> {
    let ok = !text.is_empty()
        && text.len() <= 64
        && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'));
    if ok {
        Ok(())
    } else {
        Err(format!("“{text}” is not a valid {what} name: use lowercase letters, digits, '-', '_' or '.'."))
    }
}

const KEY_LIKE: &[&str] = &["api_key", "apikey", "api-key", "key", "token", "password", "secret", "authorization"];

fn find_key_like(value: &toml::Value, path: &str, found: &mut Vec<String>) {
    match value {
        toml::Value::Table(table) => {
            for (key, inner) in table {
                let here = if path.is_empty() { key.clone() } else { format!("{path}.{key}") };
                if KEY_LIKE.contains(&key.to_ascii_lowercase().as_str()) {
                    found.push(here.clone());
                }
                find_key_like(inner, &here, found);
            }
        }
        toml::Value::Array(items) => items.iter().for_each(|item| find_key_like(item, path, found)),
        _ => {}
    }
}

/// What a header value may refer to: `{env:NAME}` or `{secret:NAME}`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ValueRef<'a> {
    /// Text to send as it is.
    Text(&'a str),
    /// An environment variable, read when a call is made.
    Env(&'a str),
    /// A key in the keychain.
    Secret(&'a str),
}

impl<'a> ValueRef<'a> {
    /// Read a configured value.
    pub fn parse(text: &'a str) -> ValueRef<'a> {
        if let Some(name) = text.strip_prefix("{env:").and_then(|t| t.strip_suffix('}')) {
            return ValueRef::Env(name);
        }
        if let Some(name) = text.strip_prefix("{secret:").and_then(|t| t.strip_suffix('}')) {
            return ValueRef::Secret(name);
        }
        ValueRef::Text(text)
    }
}

const CREDENTIAL_WORDS: &[&str] = &["key", "token", "secret", "auth", "password", "credential", "cookie"];

fn validate_extras(provider: &ProviderConfig) -> Result<(), String> {
    for (name, value) in &provider.headers {
        let who = format!("Provider “{}”, header “{name}”", provider.name);
        let valid_name = !name.is_empty()
            && name.len() <= 100
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
            && !name.starts_with('-');
        if !valid_name {
            return Err(format!("{who}: not a header name."));
        }
        if matches!(
            name.to_ascii_lowercase().as_str(),
            "host" | "content-length" | "transfer-encoding" | "content-type"
        ) {
            return Err(format!("{who}: Ranzip sets this header itself."));
        }
        if value.len() > 1_000 || value.chars().any(char::is_control) {
            return Err(format!("{who}: the value is too long or holds control characters."));
        }
        match ValueRef::parse(value) {
            ValueRef::Text(_) => {
                let lower = name.to_ascii_lowercase();
                if CREDENTIAL_WORDS.iter().any(|w| lower.contains(w)) {
                    return Err(format!(
                        "{who}: a header like this holds a credential. Write {{env:NAME}} or {{secret:NAME}} instead of the value."
                    ));
                }
            }
            ValueRef::Env(var) => {
                if var.is_empty() || !var.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_') {
                    return Err(format!("{who}: {{env:NAME}} needs an environment variable name such as MY_TOKEN."));
                }
            }
            ValueRef::Secret(secret) => crate::secrets::validate_name(secret).map_err(|_| {
                format!("{who}: {{secret:NAME}} needs a name of lowercase letters, digits, '-', '_' or '.'.")
            })?,
        }
    }
    let timeouts = [provider.timeout.first_answer_ms, provider.timeout.between_pieces_ms, provider.timeout.total_ms];
    if timeouts.iter().flatten().any(|ms| !(100..=3_600_000).contains(ms)) {
        return Err(format!("Provider “{}”: a timeout must be between 100 ms and one hour.", provider.name));
    }
    if let Some(reserved) = provider.body.keys().find(|k| matches!(k.as_str(), "model" | "messages" | "stream")) {
        return Err(format!(
            "Provider “{}”: the body field “{reserved}” is set by Ranzip and cannot be overridden.",
            provider.name
        ));
    }
    Ok(())
}

impl ProvidersConfig {
    /// Read the text of a configuration file.
    pub fn parse(text: &str) -> Result<Self, String> {
        let raw: toml::Value = toml::from_str(text).map_err(|e| format!("providers.toml is not valid: {e}"))?;
        let mut found = Vec::new();
        find_key_like(&raw, "", &mut found);
        if !found.is_empty() {
            return Err(format!(
                "providers.toml must not hold keys (found {}). Keep keys in the keychain with `ranzip provider set-key <name>`, or in an environment variable named by `api_key_env`.",
                found.join(", ")
            ));
        }
        let config: ProvidersConfig = toml::from_str(text).map_err(|e| format!("providers.toml is not valid: {e}"))?;
        config.validate()?;
        Ok(config)
    }

    /// Read the file at `path`. A missing file is an empty configuration.
    pub fn load(path: &Path) -> Result<Self, String> {
        match std::fs::read_to_string(path) {
            Ok(text) => Self::parse(&text),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(format!("Cannot read {}: {e}", path.display())),
        }
    }

    /// Write the file atomically (a temporary file, then a rename), readable only by the owner on Unix.
    pub fn save(&self, path: &Path) -> Result<(), String> {
        self.validate()?;
        let text = toml::to_string_pretty(self).map_err(|e| format!("Cannot write the configuration: {e}"))?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create {}: {e}", parent.display()))?;
        }
        let temporary = path.with_extension("toml.tmp");
        std::fs::write(&temporary, text).map_err(|e| format!("Cannot write {}: {e}", temporary.display()))?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&temporary, std::fs::Permissions::from_mode(0o600));
        }
        std::fs::rename(&temporary, path).map_err(|e| {
            let _ = std::fs::remove_file(&temporary);
            format!("Cannot write {}: {e}", path.display())
        })
    }

    /// Every provider instance: the built-in ones, replaced by name by the configured ones, then the extra ones.
    pub fn instances(&self) -> Vec<ProviderConfig> {
        let mut all: Vec<ProviderConfig> = BUILT_IN
            .into_iter()
            .filter(|kind| !self.removed.iter().any(|name| name == kind.as_str()))
            .map(ProviderConfig::builtin)
            .collect();
        for configured in &self.providers {
            match all.iter_mut().find(|p| p.name == configured.name) {
                Some(existing) => *existing = configured.clone(),
                None => all.push(configured.clone()),
            }
        }
        all
    }

    /// Choose what `default` means, as `provider/model` or `route:name`, or forget the choice. Without one, a piece of work has no
    /// model to start with unless there is an Anthropic key.
    pub fn set_default(&mut self, reference: Option<&str>) -> Result<(), String> {
        let Some(reference) = reference else {
            self.alias.remove("default");
            return Ok(());
        };
        match Selector::parse(reference)? {
            Selector::Model { provider, .. } => {
                if !self.instances().iter().any(|p| p.name == provider && p.enabled) {
                    return Err(format!("No provider called “{provider}” is turned on."));
                }
            }
            Selector::Route(name) => {
                if !self.routes.iter().any(|r| r.name == name) {
                    return Err(format!("There is no route called “{name}”."));
                }
            }
            Selector::Alias(_) => return Err("The default is a model or a route, not a short name.".into()),
        }
        self.alias.insert("default".into(), reference.to_string());
        Ok(())
    }

    /// Leave a provider out: its entry (a built-in one is listed as removed), the model numbers written for it, and every
    /// route candidate and alias that pointed at it. What the policy allows and denies is left as it is, so that removing a
    /// provider never allows more than before.
    pub fn remove_provider(&mut self, name: &str) -> Result<Removal, String> {
        if !self.instances().iter().any(|p| p.name == name) {
            return Err(format!("There is no provider called “{name}”."));
        }
        self.providers.retain(|p| p.name != name);
        if is_built_in(name) {
            self.removed.push(name.to_string());
            self.removed.sort_unstable();
        }
        self.models.retain(|m| m.provider != name);
        let of_it = |reference: &String| matches!(Selector::parse(reference), Ok(Selector::Model { provider, .. }) if provider == name);
        let mut removal = Removal::default();
        self.routes.retain_mut(|route| {
            let mut changed = false;
            let before = route.candidates.len();
            route.candidates.retain(|c| !of_it(c));
            changed |= route.candidates.len() != before;
            for list in [&mut route.start, &mut route.continue_, &mut route.retry] {
                if let Some(candidates) = list {
                    let before = candidates.len();
                    candidates.retain(|c| !of_it(c));
                    changed |= candidates.len() != before;
                    // A phase with nothing left uses the route's own list.
                    if candidates.is_empty() {
                        *list = None;
                    }
                }
            }
            if route.candidates.is_empty() {
                removal.routes_removed.push(route.name.clone());
                return false;
            }
            if changed {
                removal.routes_changed.push(route.name.clone());
            }
            true
        });
        self.alias.retain(|alias, target| {
            let gone = match Selector::parse(target) {
                Ok(Selector::Route(route)) => removal.routes_removed.contains(&route),
                _ => of_it(target),
            };
            if gone {
                removal.aliases_removed.push(alias.clone());
            }
            !gone
        });
        Ok(removal)
    }

    /// Bring back a built-in provider that was removed. Says whether there was one to bring back.
    pub fn restore_provider(&mut self, name: &str) -> bool {
        let before = self.removed.len();
        self.removed.retain(|removed| removed != name);
        self.removed.len() != before
    }

    /// Whether a model written as a person writes it (`provider/model`, a route, an alias) can go to `provider`.
    pub fn leads_to(&self, reference: &str, provider: &str) -> bool {
        let of_it = |reference: &str| matches!(Selector::parse(reference), Ok(Selector::Model { provider: p, .. }) if p == provider);
        let route = |name: &str| {
            self.route(name).is_some_and(|r| {
                [Some(&r.candidates), r.start.as_ref(), r.continue_.as_ref(), r.retry.as_ref()]
                    .into_iter()
                    .flatten()
                    .flatten()
                    .any(|c| of_it(c))
            })
        };
        match Selector::parse(reference) {
            Ok(Selector::Route(name)) => route(&name),
            Ok(Selector::Alias(alias)) => match self.alias.get(&alias).map(|target| Selector::parse(target)) {
                Some(Ok(Selector::Route(name))) => route(&name),
                Some(Ok(Selector::Model { provider: p, .. })) => p == provider,
                _ => false,
            },
            _ => of_it(reference),
        }
    }

    /// The route called `name`.
    pub fn route(&self, name: &str) -> Option<&RouteConfig> {
        self.routes.iter().find(|r| r.name == name)
    }

    /// Check everything that can be checked without talking to a provider. Returns the first problem, in words.
    pub fn validate(&self) -> Result<(), String> {
        let mut names = BTreeSet::new();
        for provider in &self.providers {
            slug(&provider.name, "provider")?;
            if ["acct-", "conn.", "mcp."].iter().any(|p| provider.name.starts_with(p)) {
                return Err(format!(
                    "“{}” starts with a prefix Ranzip keeps for its own keychain entries (acct-, conn., mcp.). Pick another name.",
                    provider.name
                ));
            }
            if provider.name == "sim" || provider.kind == ProviderKind::Sim {
                return Err("“sim” is reserved for the built-in simulated models.".into());
            }
            if !names.insert(provider.name.clone()) {
                return Err(format!("The provider “{}” is listed twice.", provider.name));
            }
            if let Some(url) = &provider.base_url {
                validate_base_url(url).map_err(|e| format!("Provider “{}”: {e}", provider.name))?;
            }
            if matches!(provider.kind, ProviderKind::AnthropicCompatible | ProviderKind::Azure | ProviderKind::Vertex)
                && provider.base_url.is_none()
            {
                return Err(format!(
                    "Provider “{}”: a provider of kind {} needs its address (base_url).",
                    provider.name,
                    provider.kind.as_str()
                ));
            }
            validate_extras(provider)?;
            match (provider.kind, &provider.command) {
                (ProviderKind::ClaudeCode, None) => {
                    return Err(format!(
                        "Provider “{}”: a claude-code provider needs its command (the path of claude).",
                        provider.name
                    ));
                }
                (ProviderKind::ClaudeCode, Some(path)) if !crate::claude_code::valid_command(path) => {
                    return Err(format!(
                        "Provider “{}”: the command must be an absolute path, such as /usr/local/bin/claude.",
                        provider.name
                    ));
                }
                (kind, Some(_)) if kind != ProviderKind::ClaudeCode => {
                    return Err(format!("Provider “{}”: a command is only for claude-code providers.", provider.name));
                }
                _ => {}
            }
            match (provider.kind, &provider.region) {
                (ProviderKind::Bedrock, None) => {
                    return Err(format!(
                        "Provider “{}”: a Bedrock provider needs its region, such as us-east-1.",
                        provider.name
                    ));
                }
                (ProviderKind::Bedrock, Some(region)) if !crate::bedrock::valid_region(region) => {
                    return Err(format!(
                        "Provider “{}”: “{region}” is not a region name, such as us-east-1.",
                        provider.name
                    ));
                }
                (kind, Some(_)) if kind != ProviderKind::Bedrock => {
                    return Err(format!("Provider “{}”: a region is only for Bedrock providers.", provider.name));
                }
                _ => {}
            }
            let mut variants = BTreeSet::new();
            for variant in &provider.variants {
                variant.check(&format!("Provider “{}”", provider.name))?;
                if !variants.insert(variant.name.clone()) {
                    return Err(format!(
                        "Provider “{}”: the variant “{}” is listed twice.",
                        provider.name, variant.name
                    ));
                }
            }
            if let Some(var) = &provider.api_key_env
                && (var.is_empty() || !var.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_'))
            {
                return Err(format!(
                    "Provider “{}”: api_key_env must be an environment variable name such as MY_API_KEY.",
                    provider.name
                ));
            }
        }
        for name in &self.removed {
            if !is_built_in(name) {
                return Err(format!(
                    "removed names “{name}”, which is not a built-in provider. Delete its [[provider]] entry instead."
                ));
            }
            if self.providers.iter().any(|p| &p.name == name) {
                return Err(format!("The provider “{name}” is both configured and listed as removed."));
            }
        }
        for name in self.policy.deny_providers.iter().chain(&self.policy.allow_providers) {
            slug(name, "provider")?;
        }
        let known: BTreeSet<String> = self.instances().into_iter().map(|p| p.name).chain(["sim".to_string()]).collect();
        let check_ref = |text: &str, context: &str| -> Result<(), String> {
            match Selector::parse(text).map_err(|e| format!("{context}: {e}"))? {
                Selector::Model { provider, .. } if !known.contains(&provider) => {
                    Err(format!("{context}: there is no provider called “{provider}”."))
                }
                Selector::Model { .. } => Ok(()),
                Selector::Route(_) | Selector::Alias(_) => {
                    Err(format!("{context}: use a model such as anthropic/claude-opus-5-5, not “{text}”."))
                }
            }
        };
        let mut routes = BTreeSet::new();
        for route in &self.routes {
            slug(&route.name, "route")?;
            if !routes.insert(route.name.clone()) {
                return Err(format!("The route “{}” is listed twice.", route.name));
            }
            let context = format!("Route “{}”", route.name);
            let lists = [Some(&route.candidates), route.start.as_ref(), route.continue_.as_ref(), route.retry.as_ref()];
            if route.candidates.is_empty() {
                return Err(format!("{context} has no candidates."));
            }
            for list in lists.into_iter().flatten() {
                if list.is_empty() {
                    return Err(format!("{context} has an empty list of candidates."));
                }
                for candidate in list {
                    check_ref(candidate, &context)?;
                }
            }
        }
        for (alias, target) in &self.alias {
            slug(alias, "alias")?;
            let context = format!("Alias “{alias}”");
            match Selector::parse(target).map_err(|e| format!("{context}: {e}"))? {
                Selector::Route(name) if !routes.contains(&name) => {
                    return Err(format!("{context}: there is no route called “{name}”."));
                }
                Selector::Route(_) => {}
                Selector::Alias(_) => {
                    return Err(format!("{context} points at another alias; point it at a model or a route."));
                }
                Selector::Model { .. } => check_ref(target, &context)?,
            }
        }
        let mut catalog = crate::catalog::Catalog::empty();
        for model in &self.models {
            catalog.insert(model.clone())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_default_is_a_model_or_a_route_that_can_be_used_and_can_be_forgotten() {
        let mut config = ProvidersConfig::parse(SAMPLE).unwrap();
        config.set_default(Some("anthropic/claude-haiku-5-5")).unwrap();
        assert_eq!(config.alias["default"], "anthropic/claude-haiku-5-5");
        for wrong in ["nobody/model", "route:nothing", "fast", "default", ""] {
            assert!(config.set_default(Some(wrong)).is_err(), "{wrong}");
        }
        assert_eq!(config.alias["default"], "anthropic/claude-haiku-5-5", "a refusal changes nothing");
        config.set_default(None).unwrap();
        assert!(!config.alias.contains_key("default"));
    }

    const SAMPLE: &str = r#"
local_only = false

[[provider]]
name = "openrouter"
kind = "openai-chat"
base_url = "https://openrouter.ai/api/v1"
api_key_env = "OPENROUTER_API_KEY"

[[provider]]
name = "ollama"
kind = "ollama"
base_url = "http://127.0.0.1:11435"

[[model]]
provider = "ollama"
id = "qwen3:8b"
context_window = 32768
max_output = 4096
tools = true

[alias]
fast = "anthropic/claude-haiku-5-5"
default = "route:reliable"

[[route]]
name = "reliable"
candidates = ["anthropic/claude-opus-5-5", "openrouter/openai/some-model", "ollama/qwen3:8b"]
require = ["tools"]
order = "best"

[[route]]
name = "tiered"
candidates = ["anthropic/claude-sonnet-5-5"]
start = ["anthropic/claude-opus-5-5"]
continue = ["anthropic/claude-haiku-5-5"]
"#;

    #[test]
    fn a_full_file_is_read() {
        let config = ProvidersConfig::parse(SAMPLE).unwrap();
        assert_eq!(config.providers.len(), 2);
        assert_eq!(config.models[0].id, "qwen3:8b");
        assert_eq!(config.alias["fast"], "anthropic/claude-haiku-5-5");
        let route = config.route("reliable").unwrap();
        assert_eq!((route.require.clone(), route.order), (vec![Capability::Tools], Order::Best));
        assert_eq!(config.route("tiered").unwrap().continue_.as_deref().unwrap()[0], "anthropic/claude-haiku-5-5");
    }

    #[test]
    fn no_file_means_the_built_in_providers_and_nothing_else() {
        let config = ProvidersConfig::load(Path::new("/definitely/not/here/providers.toml")).unwrap();
        assert_eq!(config, ProvidersConfig::default());
        let names: Vec<String> = config.instances().into_iter().map(|p| p.name).collect();
        assert_eq!(names, vec!["anthropic", "openai", "gemini", "ollama"]);
    }

    #[test]
    fn a_configured_provider_replaces_the_built_in_one_of_the_same_name_and_others_are_added() {
        let config = ProvidersConfig::parse(SAMPLE).unwrap();
        let instances = config.instances();
        let ollama = instances.iter().find(|p| p.name == "ollama").unwrap();
        assert_eq!(ollama.url(), "http://127.0.0.1:11435");
        assert!(ollama.is_local());
        assert!(instances.iter().any(|p| p.name == "openrouter" && !p.is_local()));
        assert_eq!(instances.len(), 5);
    }

    #[test]
    fn a_key_in_the_file_is_refused_with_a_message_that_says_where_keys_go() {
        for line in ["api_key = \"sk-abc\"", "token = \"x\"", "Password = \"x\"", "key = \"x\""] {
            let text = format!("[[provider]]\nname = \"x\"\nkind = \"openai\"\n{line}\n");
            let error = ProvidersConfig::parse(&text).unwrap_err();
            assert!(
                error.contains("must not hold keys") && error.contains("ranzip provider set-key"),
                "{line}: {error}"
            );
        }
        // The name of an environment variable is fine, and is not a key.
        assert!(
            ProvidersConfig::parse("[[provider]]\nname = \"x\"\nkind = \"openai\"\napi_key_env = \"MY_KEY\"\n").is_ok()
        );
    }

    #[test]
    fn mistakes_are_explained() {
        let cases = [
            (
                "[[provider]]\nname = \"a\"\nkind = \"openai\"\n[[provider]]\nname = \"a\"\nkind = \"gemini\"\n",
                "listed twice",
            ),
            ("[[provider]]\nname = \"sim\"\nkind = \"openai\"\n", "reserved"),
            ("[[provider]]\nname = \"mine\"\nkind = \"sim\"\n", "reserved"),
            ("[[provider]]\nname = \"Bad Name\"\nkind = \"openai\"\n", "not a valid provider name"),
            ("[[provider]]\nname = \"x\"\nkind = \"openai\"\nbase_url = \"http://example.com\"\n", "plain HTTP"),
            (
                "[[provider]]\nname = \"x\"\nkind = \"openai\"\napi_key_env = \"lower case\"\n",
                "environment variable name",
            ),
            ("[[provider]]\nname = \"x\"\nkind = \"nonsense\"\n", "not valid"),
            ("[[route]]\nname = \"r\"\ncandidates = []\n", "no candidates"),
            ("[[route]]\nname = \"r\"\ncandidates = [\"nobody/model\"]\n", "no provider called"),
            ("[[route]]\nname = \"r\"\ncandidates = [\"alias-not-a-model\"]\n", "not “alias-not-a-model”"),
            ("[alias]\na = \"b\"\n", "another alias"),
            ("[alias]\na = \"route:missing\"\n", "no route called"),
            ("[alias]\nBAD = \"anthropic/x\"\n", "not a valid alias name"),
            ("[[model]]\nprovider = \"x\"\nid = \"m\"\ncontext_window = 10\nmax_output = 20\n", "output limit"),
            ("unknown_field = 1\n", "not valid"),
        ];
        for (text, wanted) in cases {
            let error = ProvidersConfig::parse(text).unwrap_err();
            assert!(error.contains(wanted), "{text:?} → {error}");
        }
    }

    #[test]
    fn selectors_are_parsed_the_way_a_person_writes_them() {
        assert_eq!(
            Selector::parse("anthropic/claude-opus-5-5").unwrap(),
            Selector::Model { provider: "anthropic".into(), model: "claude-opus-5-5".into(), variant: None }
        );
        assert_eq!(
            Selector::parse("openrouter/openai/some-model").unwrap(),
            Selector::Model { provider: "openrouter".into(), model: "openai/some-model".into(), variant: None }
        );
        assert_eq!(
            Selector::parse("ollama/qwen3:8b").unwrap(),
            Selector::Model { provider: "ollama".into(), model: "qwen3:8b".into(), variant: None }
        );
        assert_eq!(Selector::parse("route:reliable").unwrap(), Selector::Route("reliable".into()));
        assert_eq!(Selector::parse("fast").unwrap(), Selector::Alias("fast".into()));
        for bad in ["", "  ", "anthropic/", "Route:X", "UPPER/model", "route:"] {
            assert!(Selector::parse(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn saving_and_loading_round_trips_atomically_and_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path().join("nested").as_path());
        let config = ProvidersConfig::parse(SAMPLE).unwrap();
        config.save(&path).unwrap();
        assert_eq!(ProvidersConfig::load(&path).unwrap(), config);
        let names: Vec<_> =
            std::fs::read_dir(path.parent().unwrap()).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(names, vec![std::ffi::OsString::from("providers.toml")]);
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(std::fs::metadata(&path).unwrap().permissions().mode() & 0o777, 0o600);
        }
    }

    #[test]
    fn an_invalid_configuration_is_never_written() {
        let dir = tempfile::tempdir().unwrap();
        let path = config_path(dir.path());
        let mut config = ProvidersConfig::default();
        config.alias.insert("a".into(), "b".into());
        assert!(config.save(&path).is_err());
        assert!(!path.exists());
    }

    #[test]
    fn what_is_written_never_contains_a_key_field() {
        let text = toml::to_string_pretty(&ProvidersConfig::parse(SAMPLE).unwrap()).unwrap();
        assert!(!text.contains("api_key =") && !text.contains("token"), "{text}");
        assert!(text.contains("api_key_env"));
    }

    const REFERRING: &str = r#"
[[provider]]
name = "acme"
kind = "openai-chat"
base_url = "https://api.acme.example/v1"

[[model]]
provider = "acme"
id = "small"
context_window = 8000
max_output = 1000

[alias]
default = "route:main"
cheap = "acme/small"
only = "route:acme-only"
other = "openai/gpt"

[[route]]
name = "main"
candidates = ["acme/small", "anthropic/claude"]
start = ["acme/small"]

[[route]]
name = "acme-only"
candidates = ["acme/small", "acme/big"]

[policy]
allow_providers = ["acme"]
"#;

    #[test]
    fn removing_a_provider_takes_what_only_pointed_at_it_and_never_allows_more() {
        let mut config = ProvidersConfig::parse(REFERRING).unwrap();
        assert!(config.leads_to("default", "acme") && config.leads_to("cheap", "acme"));
        assert!(config.leads_to("route:main", "anthropic") && config.leads_to("acme/anything", "acme"));
        assert!(!config.leads_to("other", "acme") && !config.leads_to("demo", "acme"));

        let removal = config.remove_provider("acme").unwrap();
        assert_eq!(removal.routes_changed, ["main"]);
        assert_eq!(removal.routes_removed, ["acme-only"]);
        assert_eq!(removal.aliases_removed, ["cheap", "only"]);
        assert!(config.providers.is_empty() && config.models.is_empty() && config.removed.is_empty());
        assert_eq!(config.route("main").unwrap().candidates, ["anthropic/claude"]);
        assert_eq!(config.route("main").unwrap().start, None, "a phase with nothing left uses the route's list");
        // The allow-list still names only the provider that is gone: emptying it would have allowed every other one.
        assert_eq!(config.policy.allow_providers, ["acme"]);
        assert!(config.policy.refuses("anthropic").is_some());
        config.validate().unwrap();
        assert!(config.remove_provider("acme").unwrap_err().contains("no provider"));
    }

    #[test]
    fn a_built_in_provider_stays_removed_until_it_is_brought_back() {
        let mut config = ProvidersConfig::default();
        config.remove_provider("gemini").unwrap();
        config.remove_provider("ollama").unwrap();
        let text = toml::to_string_pretty(&config).unwrap();
        let again = ProvidersConfig::parse(&text).unwrap();
        assert_eq!(again, config);
        let names: Vec<String> = again.instances().into_iter().map(|p| p.name).collect();
        assert_eq!(names, ["anthropic", "openai"]);
        assert!(config.restore_provider("gemini") && !config.restore_provider("gemini"));
        assert!(config.instances().iter().any(|p| p.name == "gemini"));
        assert!(ProvidersConfig::parse("removed = [\"acme\"]").unwrap_err().contains("not a built-in"));
        let both = "removed = [\"ollama\"]\n[[provider]]\nname = \"ollama\"\nkind = \"ollama\"\n";
        assert!(ProvidersConfig::parse(both).unwrap_err().contains("both"));
    }
}
