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

pub use accounts::{Connect, ConnectError, EntraApp, Method, WebIdentity};

use std::sync::Arc;

use zorix_core::ModelGateway;
use zorix_providers::{ProvidersConfig, Router};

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
    let hooks = zorix_providers::Hooks { executable_approved: accounts.executable_check() };
    let router = zorix_providers::build_router_with(config, accounts.secrets(), sim, local_only, catalog, &hooks)?;
    Ok(router.with_accounts(Arc::new(accounts.clone())))
}
pub use aws::{parse_ini, valid_profile};
pub use claude_code::{Found, find as find_claude_code_path, version_of};
pub use exchange::{AZURE_SCOPE, ENTRA_AUTHORITY, valid_client_id, valid_tenant};
pub use google::{valid_location, valid_project};
pub use local::{Detected, Listing, USUAL, detect, detect_at};
pub use secrets::AccountSecrets;
pub use services::{LeftOut, Manifest, Service, ServiceModel, ServicePrice, Services, Setting, catalog_for};
