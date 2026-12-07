//! The catalogue of model services (ADR-0075): what a person can connect to by name.
//!
//! The data ships with Ranzip, pinned by size and SHA-256, and is never fetched while a run is going. It is read as untrusted
//! input: a strict schema, limits on every list, and every value that becomes part of an address is checked first.

use std::collections::BTreeMap;

use ranzip_providers::catalog::{Latency, ModelInfo, ModelKind, Price};
use ranzip_providers::{Catalog, ProviderConfig, ProviderKind, ProvidersConfig, validate_base_url};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

const EMBEDDED: &str = include_str!("../data/services.json");
const EMBEDDED_MANIFEST: &str = include_str!("../data/services.manifest.json");

/// The largest catalogue file that is read, in bytes.
pub const MAX_FILE_BYTES: usize = 6 * 1024 * 1024;
const MAX_SERVICES: usize = 1_000;
const MAX_MODELS_PER_SERVICE: usize = 5_000;
const MAX_SETTINGS: usize = 6;

/// The bytes of the catalogue that ships.
pub(crate) fn embedded_bytes() -> &'static [u8] {
    EMBEDDED.as_bytes()
}

/// What the manifest says about a catalogue file.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
pub struct Manifest {
    /// The file's size, in bytes.
    pub size: usize,
    /// The file's SHA-256, in hex.
    pub sha256: String,
    /// When the data was taken.
    pub as_of: String,
    /// How many services it lists.
    pub services: usize,
    /// How many models it lists.
    pub models: usize,
}

/// A value a service needs before it has an address (an account, a gateway, a host).
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Setting {
    /// The name used in the address template, as `{key}`.
    pub key: String,
    /// What to call it for a person.
    pub label: String,
    /// `text`, or `url` when the value is a whole address.
    pub kind: String,
    /// What a `text` value must look like (a regular expression of the few shapes the converter writes).
    #[serde(default)]
    pub pattern: Option<String>,
    /// The variable the service's own tools use for it.
    pub env: String,
}

/// A price, in US dollars per million tokens.
#[derive(Clone, Copy, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ServicePrice {
    /// Input tokens.
    #[serde(rename = "in")]
    pub input: f64,
    /// Output tokens.
    #[serde(rename = "out")]
    pub output: f64,
    /// Input read from the cache.
    #[serde(default)]
    pub read: Option<f64>,
    /// Input written to the cache.
    #[serde(default)]
    pub write: Option<f64>,
}

/// A model of a service.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct ServiceModel {
    /// The id the service uses.
    pub id: String,
    /// A name for people.
    pub name: String,
    /// The context window, in tokens.
    pub ctx: u64,
    /// The most it writes in one answer.
    pub out: u64,
    /// `embeddings` for a model that makes vectors.
    #[serde(default)]
    pub kind: Option<String>,
    /// It can use tools.
    #[serde(default)]
    pub tools: bool,
    /// It can read images.
    #[serde(default)]
    pub vision: bool,
    /// It reasons.
    #[serde(default)]
    pub think: bool,
    /// The effort levels it takes.
    #[serde(default)]
    pub efforts: Vec<String>,
    /// What it costs, when that is known.
    #[serde(default)]
    pub price: Option<ServicePrice>,
}

/// A service a person can connect to.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq)]
#[serde(deny_unknown_fields)]
pub struct Service {
    /// The name used for the provider: lowercase letters, digits, `-`, `_`, `.`.
    pub id: String,
    /// A name for people.
    pub name: String,
    /// Which protocol it speaks (`openai-chat`, `anthropic-compatible`, or the name of a cloud's own).
    pub kind: String,
    /// Its address, with `{key}` where a setting goes. Left out for the services that have their own way.
    #[serde(default)]
    pub base_url: Option<String>,
    /// The variable that usually holds its key.
    #[serde(default)]
    pub key_env: Option<String>,
    /// What it needs before it has an address.
    #[serde(default)]
    pub settings: Vec<Setting>,
    /// Where its documentation is.
    #[serde(default)]
    pub doc: Option<String>,
    /// Ranzip already has it built in.
    #[serde(default)]
    pub built_in: bool,
    /// It runs on this computer.
    #[serde(default)]
    pub local: bool,
    /// Its models.
    pub models: Vec<ServiceModel>,
}

/// A service the conversion left out, and why.
#[derive(Clone, Debug, Deserialize, Serialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct LeftOut {
    /// Its id.
    pub id: String,
    /// Why.
    pub reason: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    format: u32,
    as_of: String,
    source: String,
    prices: String,
    services: Vec<Service>,
    skipped: Vec<LeftOut>,
}

/// The catalogue of services.
#[derive(Clone, Debug)]
pub struct Services {
    as_of: String,
    source: String,
    services: Vec<Service>,
    left_out: Vec<LeftOut>,
}

fn sha256_hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn slug_ok(text: &str) -> bool {
    !text.is_empty()
        && text.len() <= 64
        && text.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.'))
}

/// A value for a setting is checked against the shapes the converter writes: an identifier, or a host name.
fn setting_value_ok(setting: &Setting, value: &str) -> Result<(), String> {
    let bad = |why: &str| Err(format!("{}: {why}", setting.label));
    if value.is_empty() {
        return bad("it is empty");
    }
    if setting.kind == "url" {
        return validate_base_url(value).map(|_| ()).map_err(|e| format!("{}: {e}", setting.label));
    }
    let (rest_ok, limit) = match setting.pattern.as_deref() {
        Some("^[A-Za-z0-9][A-Za-z0-9.-]{0,120}$") => {
            (value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-')), 121)
        }
        Some("^[A-Za-z0-9][A-Za-z0-9-]{0,62}$") => (value.chars().all(|c| c.is_ascii_alphanumeric() || c == '-'), 63),
        Some("^[a-z][a-z0-9-]{2,29}$") => (
            value.len() >= 3
                && value.starts_with(|c: char| c.is_ascii_lowercase())
                && value.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-'),
            30,
        ),
        _ => (value.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-')), 64),
    };
    let starts = value.chars().next().is_some_and(|c| c.is_ascii_alphanumeric());
    if !(starts && rest_ok && value.len() <= limit) {
        return bad("use letters, digits and '-' only (no slashes, spaces or other characters)");
    }
    if value.contains("..") {
        return bad("it must not contain “..”");
    }
    Ok(())
}

impl Services {
    /// The catalogue that ships with this release. Its size and hash are checked against the manifest every time.
    pub fn embedded() -> Result<Self, String> {
        let manifest: Manifest =
            serde_json::from_str(EMBEDDED_MANIFEST).map_err(|e| format!("The service manifest is not valid: {e}"))?;
        Self::from_bytes(EMBEDDED.as_bytes(), &manifest)
    }

    /// The shipped catalogue, read once and shared.
    pub fn shared() -> Result<&'static Services, String> {
        static SHARED: std::sync::OnceLock<Result<Services, String>> = std::sync::OnceLock::new();
        SHARED.get_or_init(Services::embedded).as_ref().map_err(Clone::clone)
    }

    /// Read a catalogue and check it against what its manifest says. Nothing in it is trusted until it passes.
    pub fn from_bytes(bytes: &[u8], manifest: &Manifest) -> Result<Self, String> {
        if bytes.len() > MAX_FILE_BYTES {
            return Err("The service catalogue is larger than the limit.".into());
        }
        if bytes.len() != manifest.size {
            return Err(format!(
                "The service catalogue is {} bytes, not the {} its manifest says.",
                bytes.len(),
                manifest.size
            ));
        }
        if sha256_hex(bytes) != manifest.sha256 {
            return Err("The service catalogue does not match its SHA-256.".into());
        }
        let file: File =
            serde_json::from_slice(bytes).map_err(|e| format!("The service catalogue is not valid: {e}"))?;
        if file.format != 1 {
            return Err(format!("The service catalogue is format {}, which this version cannot read.", file.format));
        }
        let _ = &file.prices;
        let services = Self { as_of: file.as_of, source: file.source, services: file.services, left_out: file.skipped };
        services.check()?;
        Ok(services)
    }

    fn check(&self) -> Result<(), String> {
        if self.services.len() > MAX_SERVICES {
            return Err("The service catalogue lists too many services.".into());
        }
        let mut ids = std::collections::BTreeSet::new();
        for service in &self.services {
            let who = format!("Service “{}”", service.id);
            if !slug_ok(&service.id) || !ids.insert(service.id.as_str()) {
                return Err(format!("{who}: the id is not valid or is listed twice."));
            }
            if service.models.len() > MAX_MODELS_PER_SERVICE || service.settings.len() > MAX_SETTINGS {
                return Err(format!("{who}: a list is longer than the limit."));
            }
            if let Some(template) = &service.base_url {
                let sample = service
                    .settings
                    .iter()
                    .fold(template.clone(), |t, s| t.replace(&format!("{{{}}}", s.key), "example"));
                if sample.contains('{') || sample.contains('}') {
                    return Err(format!("{who}: its address names a setting it does not list."));
                }
                if !template.starts_with('{') {
                    validate_base_url(&sample).map_err(|e| format!("{who}: {e}"))?;
                }
            }
            for model in &service.models {
                let price_ok = model.price.is_none_or(|p| {
                    [Some(p.input), Some(p.output), p.read, p.write]
                        .into_iter()
                        .flatten()
                        .all(|v| v.is_finite() && v >= 0.0)
                });
                if model.id.is_empty() || model.ctx == 0 || model.out == 0 || model.out > model.ctx || !price_ok {
                    return Err(format!("{who}: the model “{}” has numbers that make no sense.", model.id));
                }
            }
        }
        Ok(())
    }

    /// When the data was taken.
    pub fn as_of(&self) -> &str {
        &self.as_of
    }

    /// Where the data comes from, with its licence.
    pub fn source(&self) -> &str {
        &self.source
    }

    /// Every service.
    pub fn all(&self) -> &[Service] {
        &self.services
    }

    /// The services the conversion left out, with the reasons.
    pub fn left_out(&self) -> &[LeftOut] {
        &self.left_out
    }

    /// One service.
    pub fn get(&self, id: &str) -> Option<&Service> {
        self.services.iter().find(|s| s.id == id)
    }

    /// Services whose id or name contains `text`, those that start with it first.
    pub fn search(&self, text: &str) -> Vec<&Service> {
        let needle = text.trim().to_lowercase();
        let mut found: Vec<(u8, &Service)> = self
            .services
            .iter()
            .filter_map(|s| {
                let (id, name) = (s.id.to_lowercase(), s.name.to_lowercase());
                if needle.is_empty() || id == needle {
                    Some((0, s))
                } else if id.starts_with(&needle) || name.starts_with(&needle) {
                    Some((1, s))
                } else if id.contains(&needle) || name.contains(&needle) {
                    Some((2, s))
                } else {
                    None
                }
            })
            .collect();
        found.sort_by(|a, b| (a.0, &a.1.name).cmp(&(b.0, &b.1.name)));
        found.into_iter().map(|(_, s)| s).collect()
    }
}

impl Service {
    /// The kind of provider this service becomes, when Ranzip can speak its protocol in this version.
    pub fn provider_kind(&self) -> Option<ProviderKind> {
        match self.kind.as_str() {
            // The two local servers have their own listings.
            "openai-chat" if self.id == "lmstudio" => Some(ProviderKind::Lmstudio),
            "openai-chat" if self.id == "vllm" => Some(ProviderKind::Vllm),
            "openai-chat" => Some(ProviderKind::OpenaiChat),
            "anthropic-compatible" => Some(ProviderKind::AnthropicCompatible),
            "azure" => Some(ProviderKind::Azure),
            "bedrock" => Some(ProviderKind::Bedrock),
            "vertex" => Some(ProviderKind::Vertex),
            "anthropic" => Some(ProviderKind::Anthropic),
            "openai" => Some(ProviderKind::Openai),
            "gemini" => Some(ProviderKind::Gemini),
            _ => None,
        }
    }

    /// Why Ranzip cannot connect to this service in this version, when it cannot. `None` when it can.
    pub fn unsupported_reason(&self) -> Option<String> {
        if self.provider_kind().is_some() {
            return None;
        }
        Some(match self.kind.as_str() {
            "gitlab" => "GitLab Duo speaks GitLab's own protocol, which this version does not. Use GitLab through its integration.".to_string(),
            "vertex-anthropic" => "Claude on Vertex AI is served through Vertex's own prediction protocol, which this version does not speak yet. Gemini and the partner models of Vertex's compatible endpoint work: connect google-vertex.".to_string(),
            "sap-ai-core" => "SAP AI Core's orchestration protocol is not supported in this version.".to_string(),
            "watsonx" => "IBM watsonx.ai uses its own chat protocol, which is not supported in this version.".to_string(),
            _ => format!("{} needs its own way of signing in, which this version does not have yet.", self.name),
        })
    }

    /// The provider to add for this service. `values` holds what its settings ask for. Every value is checked before it
    /// becomes part of an address, and the address is checked as every address is.
    pub fn provider_config(
        &self,
        name: Option<&str>,
        values: &BTreeMap<String, String>,
    ) -> Result<ProviderConfig, String> {
        let kind = self.provider_kind().ok_or_else(|| self.unsupported_reason().unwrap_or_default())?;
        let mut config = ProviderConfig::builtin(kind);
        config.name = name.unwrap_or(&self.id).to_string();
        for key in values.keys() {
            if !self.settings.iter().any(|s| &s.key == key) {
                return Err(format!("{} has no setting called “{key}”.", self.name));
            }
        }
        if let Some(template) = &self.base_url {
            let mut address = template.clone();
            for setting in &self.settings {
                let value = values
                    .get(&setting.key)
                    .map(|v| v.trim())
                    .filter(|v| !v.is_empty())
                    .ok_or_else(|| format!("{} needs the {}.", self.name, setting.label))?;
                setting_value_ok(setting, value)?;
                address = address.replace(&format!("{{{}}}", setting.key), value.trim_end_matches('/'));
            }
            if kind == ProviderKind::Vertex {
                let project = values.get("project").map(|v| v.trim().to_string()).unwrap_or_default();
                let location = values.get("location").map(|v| v.trim().to_string()).unwrap_or_default();
                if !crate::google::valid_project(&project) {
                    return Err(
                        "The project id is not valid: use 6 to 30 lowercase letters, digits and hyphens.".into()
                    );
                }
                if !crate::google::valid_location(&location) {
                    return Err("The location is not valid: use global or a region such as us-central1.".into());
                }
                address = crate::google::endpoint_address(&project, &location);
            }
            if kind == ProviderKind::Bedrock {
                // Regions of China have their own domain; the region is also what requests are signed for.
                let region = values.get("region").map(|v| v.trim().to_string()).unwrap_or_default();
                address = ranzip_providers::bedrock::runtime_address(&region);
                config.region = Some(region);
            }
            validate_base_url(&address).map_err(|e| format!("{}: {e}", self.name))?;
            config.base_url = Some(address);
        }
        config.api_key_env = self.key_env.clone().filter(|v| !v.is_empty());
        Ok(config)
    }

    /// The service's models as the catalogue holds them, for the provider called `provider`.
    pub fn models_for(&self, provider: &str) -> Vec<ModelInfo> {
        self.models
            .iter()
            .map(|m| ModelInfo {
                provider: provider.to_string(),
                // Vertex's compatible endpoint names a model with its publisher.
                id: if self.kind == "vertex" && !m.id.contains('/') {
                    format!("google/{}", m.id)
                } else {
                    m.id.clone()
                },
                display_name: m.name.clone(),
                context_window: m.ctx,
                max_output: m.out.min(m.ctx),
                tools: m.tools,
                vision: m.vision,
                thinking: m.think,
                latency: Latency::Standard,
                tier: 3,
                price: m.price.map(|p| Price {
                    input: p.input,
                    output: p.output,
                    cache_read: p.read,
                    cache_write: p.write,
                }),
                kind: if m.kind.as_deref() == Some("embeddings") { ModelKind::Embeddings } else { ModelKind::Chat },
                ..ModelInfo::default()
            })
            .collect()
    }
}

/// The catalogue the router uses: what ships with Ranzip, then the models of the services behind the configured providers,
/// then what the person wrote in `providers.toml`, which wins. A service's model never replaces one that is already known.
pub fn catalog_for(config: &ProvidersConfig, services: &Services) -> Result<Catalog, String> {
    let mut catalog = Catalog::embedded();
    for instance in config.instances().iter().filter(|p| p.enabled) {
        // The built-in providers keep their usual names, and the service that matches is the one of the same company.
        let id = match (instance.name.as_str(), instance.kind) {
            ("gemini", ProviderKind::Gemini) => "google",
            (name, _) => name,
        };
        let Some(service) = services.get(id) else { continue };
        for model in service.models_for(&instance.name) {
            if catalog.get(&model.provider, &model.id).is_none() {
                catalog.insert(model)?;
            }
        }
    }
    for model in &config.models {
        catalog.insert(model.clone())?;
    }
    Ok(catalog)
}
