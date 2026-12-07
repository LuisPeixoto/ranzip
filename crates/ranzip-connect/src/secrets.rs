//! The secret store the adapters read through.

use std::collections::HashMap;
use std::time::Instant;

use parking_lot::Mutex;
use ranzip_core::Secret;
use ranzip_providers::secrets::{SecretError, SecretStore};
use ranzip_store::Account;

use crate::accounts::{Connect, valid_variable};
use crate::command;

/// Finds the credential of a provider: the active account first (**a saved account beats the environment**), then the key
/// kept under the provider's own name (an account from before accounts existed, shown as "default"), then the environment.
pub struct AccountSecrets {
    connect: Connect,
    /// A key a command printed, or a token that was exchanged, kept until it should be asked for again: account id, when it
    /// runs out, the secret.
    kept: Mutex<HashMap<String, (Instant, Secret)>>,
}

impl AccountSecrets {
    pub(crate) fn new(connect: Connect) -> Self {
        Self { connect, kept: Mutex::new(HashMap::new()) }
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
            "command" => self.read_command(account),
            method if crate::exchange::handles(method) => self.read_exchange(account),
            other => Err(SecretError::Unavailable(format!(
                "The account “{}” signs in with “{other}”, which this version cannot use yet.",
                account.label
            ))),
        }
    }
}

impl AccountSecrets {
    /// The argument list an account runs, when the person approved exactly that one.
    fn approved_argv(&self, account: &Account) -> Result<Vec<String>, SecretError> {
        let argv: Vec<String> = account.detail["argv"]
            .as_array()
            .map(|items| items.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let hash = command::hash(&argv);
        let approved = self
            .connect
            .accounts
            .command_approved(&hash, &account.provider)
            .map_err(|e| SecretError::Failed(e.to_string()))?;
        if !approved {
            return Err(SecretError::Failed(format!(
                "The command of the account “{}” is not approved. Approve it again to use it.",
                account.label
            )));
        }
        Ok(argv)
    }

    fn read_command(&self, account: &Account) -> Result<Option<Secret>, SecretError> {
        let argv = self.approved_argv(account)?;
        let keep = self.connect.limits.keep;
        if let Some(secret) = self.kept_for(&account.id) {
            return Ok(Some(secret));
        }
        let secret = command::run(&argv, &self.connect.limits)?;
        self.keep(&account.id, &secret, keep);
        Ok(Some(secret))
    }

    fn read_exchange(&self, account: &Account) -> Result<Option<Secret>, SecretError> {
        if let Some(secret) = self.kept_for(&account.id) {
            return Ok(Some(secret));
        }
        let token = crate::exchange::exchange(&self.connect, account)?;
        self.keep(&account.id, &token.value, token.lives);
        Ok(Some(token.value))
    }

    fn kept_for(&self, id: &str) -> Option<Secret> {
        let kept = self.kept.lock();
        let (until, secret) = kept.get(id)?;
        (Instant::now() < *until).then(|| Secret::new(secret.expose().to_string()))
    }

    fn keep(&self, id: &str, secret: &Secret, how_long: std::time::Duration) {
        self.kept.lock().insert(id.to_string(), (Instant::now() + how_long, Secret::new(secret.expose().to_string())));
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

    /// `ranzip provider set-key`: the key kept under the provider's own name.
    fn set(&self, name: &str, value: &Secret) -> Result<(), SecretError> {
        self.connect.keychain.set(name, value)
    }

    fn remove(&self, name: &str) -> Result<bool, SecretError> {
        self.connect.keychain.remove(name)
    }

    /// A command account is present when its command is approved: asking does not run it.
    fn present(&self, name: &str) -> Result<bool, SecretError> {
        let active = self.connect.accounts.active(name).map_err(|e| SecretError::Failed(e.to_string()))?;
        match active {
            Some(account) if account.method == "command" => self.approved_argv(&account).map(|_| true),
            Some(account) if crate::exchange::handles(&account.method) => Ok(true),
            _ => Ok(self.get(name)?.is_some()),
        }
    }

    fn describe(&self) -> String {
        format!("{}, or an environment variable", self.connect.keychain.describe())
    }
}
