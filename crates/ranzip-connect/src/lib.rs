//! Connections to model providers (ADR-0073): accounts, and the ways a provider's credential is found.
//!
//! An account is what a person chose for a provider: a label, how it signs in, and what that method needs besides a secret.
//! The secret itself is in the keychain under the account's id, never in the database, a file, an event or an error.
//! [`AccountSecrets`] is the [`SecretStore`] the adapters read through: **a saved account beats the environment**.

mod accounts;
mod aws;
mod claude_code;
pub mod command;
mod exchange;
pub mod flow;
mod google;
mod local;
mod secrets;
mod services;
pub mod update;

pub use accounts::{Connect, ConnectError, EntraApp, Forgotten, Method, WebIdentity};

use std::path::Path;
use std::sync::Arc;

use ranzip_core::ModelGateway;
use ranzip_providers::{ProvidersConfig, Router};

/// The router for a configuration: providers from `providers.toml`, credentials through the accounts, the models of the
/// services behind them, and the account of each call named in its answer.
pub fn build_router(
    config: &ProvidersConfig,
    accounts: &Connect,
    sim: Option<Arc<dyn ModelGateway>>,
    local_only: bool,
) -> Result<Router, String> {
    let catalog = match accounts.data_dir() {
        // An updated catalogue is used when it is intact; if it is not, the shipped one is, and the run is not stopped.
        Some(dir) => catalog_for(config, &Services::load(dir)?.0)?,
        None => catalog_for(config, Services::shared()?)?,
    };
    let hooks = ranzip_providers::Hooks { executable_approved: accounts.executable_check() };
    let router = ranzip_providers::build_router_with(config, accounts.secrets(), sim, local_only, catalog, &hooks)?;
    Ok(router.with_accounts(Arc::new(accounts.clone())))
}

/// Use `config` from the next call on and keep it in `path`. A configuration that cannot be used is not written, and one
/// that cannot be written is not used.
pub fn apply_config(
    router: &Router,
    config: &ProvidersConfig,
    accounts: &Connect,
    sim: Option<Arc<dyn ModelGateway>>,
    path: &Path,
) -> Result<(), String> {
    let before = router.config();
    reload_router(router, config, accounts, sim.clone())?;
    if let Err(why) = config.save(path) {
        reload_router(router, &before, accounts, sim)?;
        return Err(why);
    }
    Ok(())
}

/// Make `router` use `config` from its next call on, without starting again. A configuration that cannot be used changes
/// nothing: the router and the accounts stay as they were, and the reason is returned.
pub fn reload_router(
    router: &Router,
    config: &ProvidersConfig,
    accounts: &Connect,
    sim: Option<Arc<dyn ModelGateway>>,
) -> Result<(), String> {
    let before = router.config();
    // Before building: what `default` means depends on which keys can be found.
    accounts.follow(config);
    match build_router(config, accounts, sim, false) {
        Ok(fresh) => {
            router.reload(fresh);
            Ok(())
        }
        Err(why) => {
            accounts.follow(&before);
            Err(why)
        }
    }
}
pub use aws::{parse_ini, valid_profile};
pub use claude_code::{Found, find as find_claude_code_path, version_of};
pub use exchange::{AZURE_SCOPE, ENTRA_AUTHORITY, valid_client_id, valid_tenant};
pub use google::{valid_location, valid_project};
pub use local::{Detected, Listing, USUAL, detect, detect_at};
pub use secrets::AccountSecrets;
pub use services::{LeftOut, Manifest, Service, ServiceModel, ServicePrice, Services, Setting, catalog_for};
