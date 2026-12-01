//! The secret store the adapters read through.

use zorix_core::Secret;
use zorix_providers::secrets::{SecretError, SecretStore};
use zorix_store::Account;

use crate::accounts::{Connect, valid_variable};

/// Finds the credential of a provider: the active account first (**a saved account beats the environment**), then the key
/// kept under the provider's own name (an account from before accounts existed, shown as "default"), then the environment.
pub struct AccountSecrets {
    connect: Connect,
}

impl AccountSecrets {
    pub(crate) fn new(connect: Connect) -> Self {
        Self { connect }
    }

    fn read_account(&self, account: &Account) -> Result<Option<Secret>, SecretError> {
        match account.method.as_str() {
            "key" => self.connect.keychain.get(&account.id),
            "env" => {
                let variable = account.detail["variable"].as_str().unwrap_or_default();
                if !valid_variable(variable) {
                    return Err(SecretError::Invalid(format!(
                        "The account “{}” names a variable that is not valid.",
                        account.label
                    )));
                }
                Ok(std::env::var(variable)
                    .ok()
                    .map(|v| v.trim().to_string())
                    .filter(|v| !v.is_empty())
                    .map(Secret::new))
            }
            other => Err(SecretError::Unavailable(format!(
                "The account “{}” signs in with “{other}”, which this version cannot use yet.",
                account.label
            ))),
        }
    }
}

impl SecretStore for AccountSecrets {
    fn get(&self, name: &str) -> Result<Option<Secret>, SecretError> {
        let active = self.connect.accounts.active(name).map_err(|e| SecretError::Failed(e.to_string()))?;
        if let Some(account) = active {
            // An account that is chosen is used, or fails by itself: falling through to another key would hide that.
            return self.read_account(&account);
        }
        if let Some(secret) = self.connect.keychain.get(name)? {
            return Ok(Some(secret));
        }
        self.connect.env.get(name)
    }

    /// `zorix provider set-key`: the key kept under the provider's own name.
    fn set(&self, name: &str, value: &Secret) -> Result<(), SecretError> {
        self.connect.keychain.set(name, value)
    }

    fn remove(&self, name: &str) -> Result<bool, SecretError> {
        self.connect.keychain.remove(name)
    }

    fn describe(&self) -> String {
        format!("{}, or an environment variable", self.connect.keychain.describe())
    }
}
