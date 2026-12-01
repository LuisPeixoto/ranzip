//! Connections to model providers (ADR-0073): accounts, and the ways a provider's credential is found.
//!
//! An account is what a person chose for a provider: a label, how it signs in, and what that method needs besides a secret.
//! The secret itself is in the keychain under the account's id, never in the database, a file, an event or an error.
//! [`AccountSecrets`] is the [`SecretStore`] the adapters read through: **a saved account beats the environment**.

mod accounts;
pub mod command;
mod secrets;
mod services;

pub use accounts::{Connect, ConnectError, Method};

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
    let catalog = catalog_for(config, Services::shared()?)?;
    let router = zorix_providers::build_router_with(config, accounts.secrets(), sim, local_only, catalog)?;
    Ok(router.with_accounts(Arc::new(accounts.clone())))
}
pub use secrets::AccountSecrets;
pub use services::{LeftOut, Manifest, Service, ServiceModel, ServicePrice, Services, Setting, catalog_for};
