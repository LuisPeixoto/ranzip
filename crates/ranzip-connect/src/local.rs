//! Local model servers (ADR-0076): finding them at their usual ports, listing what they have, and remembering the last good
//! list for while a server is off.

use std::sync::Arc;
use std::time::Duration;

use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{
    Discovered, ModelInfo, ProviderConfig, ProviderKind, ProvidersConfig, Router, build_router, discover_all,
};
use tokio_util::sync::CancellationToken;

use crate::accounts::Connect;

/// The servers looked for, at the address each one uses unless it is told otherwise.
pub const USUAL: &[ProviderKind] = &[ProviderKind::Ollama, ProviderKind::Lmstudio, ProviderKind::Vllm];

/// A server that answered.
#[derive(Clone, Debug)]
pub struct Detected {
    /// Which server it is.
    pub kind: ProviderKind,
    /// Where it answered.
    pub url: String,
    /// The chat models it listed (the ones that only embed are left out).
    pub models: Vec<ModelInfo>,
}

impl Detected {
    /// The provider to add for it.
    pub fn provider_config(&self) -> ProviderConfig {
        ProviderConfig { base_url: Some(self.url.clone()), ..ProviderConfig::builtin(self.kind) }
    }
}

/// Ask each usual address whether a server is there. Only this computer is asked, only at the usual ports, and nothing is
/// written. A server that is off, or is something else, is simply not in the answer.
pub async fn detect(cancel: &CancellationToken) -> Vec<Detected> {
    let usual: Vec<(ProviderKind, String)> =
        USUAL.iter().map(|k| (*k, ProviderConfig::builtin(*k).url().to_string())).collect();
    detect_at(&usual, cancel).await
}

/// The same, at the addresses given (the tests use their own).
pub async fn detect_at(candidates: &[(ProviderKind, String)], cancel: &CancellationToken) -> Vec<Detected> {
    let mut found = Vec::new();
    for (kind, address) in candidates {
        let provider = ProviderConfig { base_url: Some(address.clone()), ..ProviderConfig::builtin(*kind) };
        let config = ProvidersConfig {
            providers: vec![ProviderConfig { name: "probe".into(), ..provider.clone() }],
            ..ProvidersConfig::default()
        };
        let Ok(router) = build_router(&config, Arc::new(MemoryStore::new()), None, true) else { continue };
        let probe = tokio::time::timeout(Duration::from_secs(4), listing_of(&router, "probe", cancel)).await;
        if let Ok(Some(models)) = probe {
            found.push(Detected { kind: *kind, url: address.clone(), models });
        }
    }
    found
}

async fn listing_of(router: &Router, name: &str, cancel: &CancellationToken) -> Option<Vec<ModelInfo>> {
    let entry = router.provider(name)?;
    let models = entry.discover.as_ref()?.discover(cancel).await.ok()?;
    Some(models.into_iter().filter(|m| m.kind == ranzip_providers::ModelKind::Chat).collect())
}

/// What discovery found at one provider, and whether it is from earlier.
#[derive(Clone, Debug)]
pub struct Listing {
    /// The provider instance.
    pub provider: String,
    /// The models, or why they could not be listed.
    pub models: Result<Vec<ModelInfo>, String>,
    /// When the list was taken, when it is the last good one kept for a server that did not answer now.
    pub stale_since_ms: Option<i64>,
}

impl Connect {
    /// Ask every provider which models it has. The list of a server on this computer is kept when it answers; when it does
    /// not (it is off), the last good list is used and said to be old.
    pub async fn discover(&self, router: &Router, cancel: &CancellationToken) -> Vec<Listing> {
        let found = discover_all(router, cancel).await;
        found.into_iter().map(|d| self.remember(router, d)).collect()
    }

    /// Teach the router which models the servers on this computer have: the catalogue cannot know what a person loaded in
    /// one, so without this it could not be chosen. A server that is off keeps its last good list, and none is waited for long.
    pub async fn learn_local(&self, router: &Router, cancel: &CancellationToken) {
        for entry in router.providers() {
            let Some(discover) = entry.discover.as_ref().filter(|_| entry.local && entry.config.enabled) else {
                continue;
            };
            let models = match tokio::time::timeout(Duration::from_secs(4), discover.discover(cancel)).await {
                Ok(listed) => listed.map_err(|e| e.to_string()),
                Err(_) => Err("The server did not answer in time.".into()),
            };
            if let Ok(models) = &models {
                router.learn(models.clone());
            }
            self.remember(router, Discovered { provider: entry.config.name.clone(), models });
        }
    }

    fn remember(&self, router: &Router, found: Discovered) -> Listing {
        let local = router.provider(&found.provider).is_some_and(|p| p.local);
        let name = found.provider.clone();
        match found.models {
            Ok(models) => {
                if local && let Ok(value) = serde_json::to_value(&models) {
                    let _ = self.accounts.save_models(&name, &value, (self.clock)());
                }
                Listing { provider: name, models: Ok(models), stale_since_ms: None }
            }
            Err(why) if local => match self.accounts.cached_models(&name) {
                Ok(Some((at, value))) => match serde_json::from_value::<Vec<ModelInfo>>(value) {
                    Ok(models) => {
                        router.learn(models.clone());
                        Listing { provider: name, models: Ok(models), stale_since_ms: Some(at) }
                    }
                    Err(_) => Listing { provider: name, models: Err(why), stale_since_ms: None },
                },
                _ => Listing { provider: name, models: Err(why), stale_since_ms: None },
            },
            Err(why) => Listing { provider: name, models: Err(why), stale_since_ms: None },
        }
    }
}
