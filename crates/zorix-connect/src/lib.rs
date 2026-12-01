//! Connections to model providers (ADR-0073): accounts, and the ways a provider's credential is found.
//!
//! An account is what a person chose for a provider: a label, how it signs in, and what that method needs besides a secret.
//! The secret itself is in the keychain under the account's id, never in the database, a file, an event or an error.
//! [`AccountSecrets`] is the [`SecretStore`] the adapters read through: **a saved account beats the environment**.

mod accounts;
pub mod command;
mod secrets;

pub use accounts::{Connect, ConnectError, Method};
pub use secrets::AccountSecrets;
