//! Making, switching and removing accounts.

use std::sync::Arc;

use ranzip_core::Secret;
use ranzip_providers::secrets::{SecretError, SecretStore, validate_name, validate_value};
use ranzip_providers::{AccountLabels, EnvStore};
use ranzip_store::{Account, SqliteAccountStore};
use serde_json::{Value, json};

use crate::secrets::AccountSecrets;

/// Why an account could not be made or changed. The text is for a person.
#[derive(Debug, thiserror::Error)]
pub enum ConnectError {
    /// The request is not acceptable.
    #[error("{0}")]
    Invalid(String),
    /// The keychain refused.
    #[error("{0}")]
    Secret(#[from] SecretError),
    /// The database refused.
    #[error("{0}")]
    Store(#[from] ranzip_core::Error),
    /// A command that has not been approved. Show it to the person and ask.
    #[error("Approve the command `{command}` to use it: it will run on this computer whenever Ranzip needs the key.")]
    NeedsApproval {
        /// The command line, as a person reads it.
        command: String,
        /// What the approval is bound to.
        hash: String,
    },
}

/// How an account signs in.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Method {
    /// A key kept in the keychain.
    Key,
    /// A key read from an environment variable, never stored.
    Env {
        /// The variable's name.
        variable: String,
    },
    /// Credentials of a service principal in Microsoft Entra ID, exchanged for a token: the secret is in the keychain.
    Entra {
        /// The tenant.
        tenant: String,
        /// The application's id.
        client_id: String,
        /// Where tokens are issued, when it is not the public cloud (a sovereign cloud). HTTPS.
        authority: Option<String>,
    },
    /// A key printed by a command the person wrote, approved as it is.
    Command {
        /// The program and its arguments.
        argv: Vec<String>,
    },
}

impl Method {
    /// The name stored with the account.
    pub fn name(&self) -> &'static str {
        match self {
            Method::Key => "key",
            Method::Env { .. } => "env",
            Method::Entra { .. } => "entra",
            Method::Command { .. } => "command",
        }
    }

    fn detail(&self) -> Value {
        match self {
            Method::Key => json!({}),
            Method::Env { variable } => json!({"variable": variable}),
            Method::Entra { tenant, client_id, authority } => {
                json!({"tenant": tenant, "client_id": client_id, "authority": authority})
            }
            Method::Command { argv } => json!({"argv": argv, "hash": crate::command::hash(argv)}),
        }
    }
}

/// A web identity: the role to assume with a token that a file holds.
#[derive(Clone, Copy, Debug)]
pub struct WebIdentity<'a> {
    /// The role, as an ARN.
    pub role_arn: &'a str,
    /// The file that holds the token.
    pub token_file: &'a std::path::Path,
    /// The region.
    pub region: &'a str,
    /// The security token service, when it is not the public one (a VPC endpoint).
    pub sts_url: Option<&'a str>,
}

/// An application registered in Microsoft Entra ID.
#[derive(Clone, Copy, Debug)]
pub struct EntraApp<'a> {
    /// The tenant: its id or its domain name.
    pub tenant: &'a str,
    /// The application's id.
    pub client_id: &'a str,
    /// Where tokens are issued, when it is not the public cloud.
    pub authority: Option<&'a str>,
}

/// The accounts of every provider, and the keychain that holds their secrets.
#[derive(Clone)]
pub struct Connect {
    pub(crate) accounts: SqliteAccountStore,
    pub(crate) keychain: Arc<dyn SecretStore>,
    pub(crate) env: EnvStore,
    pub(crate) clock: Arc<dyn Fn() -> i64 + Send + Sync>,
    pub(crate) limits: crate::command::Limits,
    pub(crate) data_dir: Option<std::path::PathBuf>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

/// What forgetting a provider took.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Forgotten {
    /// The labels of the accounts that were removed.
    pub accounts: Vec<String>,
    /// Whether a key was kept under the provider's name.
    pub key: bool,
}

/// An environment variable name: uppercase letters, digits and `_`.
pub fn valid_variable(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 100
        && name.chars().all(|c| c.is_ascii_uppercase() || c.is_ascii_digit() || c == '_')
}

impl Connect {
    /// Accounts in `accounts`, with secrets in `keychain` and the usual variables in `env`.
    pub fn new(accounts: SqliteAccountStore, keychain: Arc<dyn SecretStore>, env: EnvStore) -> Self {
        Self {
            accounts,
            keychain,
            env,
            clock: Arc::new(now_ms),
            limits: crate::command::Limits::default(),
            data_dir: None,
        }
    }

    /// The accounts kept in the database at `database`, with secrets in `keychain` and the variables `config` names.
    pub fn standard(
        database: &std::path::Path,
        config: &ranzip_providers::ProvidersConfig,
        keychain: Arc<dyn SecretStore>,
    ) -> Result<Self, ConnectError> {
        let mut connect =
            Self::new(SqliteAccountStore::open(database)?, keychain, ranzip_providers::env_store_for(config));
        connect.data_dir = database.parent().map(std::path::Path::to_path_buf);
        Ok(connect)
    }

    /// Look for keys in the variables `config` names, and no longer in ones it stopped naming. The secret stores already
    /// handed out follow.
    pub fn follow(&self, config: &ranzip_providers::ProvidersConfig) {
        self.env.follow(&ranzip_providers::env_store_for(config));
    }

    /// Use another clock (tests).
    pub fn with_clock(mut self, clock: Arc<dyn Fn() -> i64 + Send + Sync>) -> Self {
        self.clock = clock;
        self
    }

    /// The secret store the adapters read through: the active account first, then the key kept under the provider's name,
    /// then the environment.
    pub fn secrets(&self) -> Arc<dyn SecretStore> {
        Arc::new(AccountSecrets::new(self.clone()))
    }

    /// The accounts of one provider, or of all.
    pub fn list(&self, provider: Option<&str>) -> Result<Vec<Account>, ConnectError> {
        Ok(self.accounts.list(provider)?)
    }

    /// The account calls to `provider` use.
    pub fn active(&self, provider: &str) -> Result<Option<Account>, ConnectError> {
        Ok(self.accounts.active(provider)?)
    }

    /// Connect with a key, kept in the keychain.
    pub fn connect_key(
        &self,
        provider: &str,
        label: &str,
        key: &Secret,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        validate_value(key.expose())?;
        let account =
            self.accounts.add(provider, label, Method::Key.name(), &Method::Key.detail(), activate, (self.clock)())?;
        if let Err(error) = self.keychain.set(&account.id, key) {
            // Do not leave an account that has no key.
            let _ = self.accounts.remove(&account.id);
            return Err(error.into());
        }
        Ok(account)
    }

    /// Connect to a key that lives in an environment variable. Nothing is stored but the variable's name.
    pub fn connect_env(
        &self,
        provider: &str,
        label: &str,
        variable: &str,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        if !valid_variable(variable) {
            return Err(ConnectError::Invalid(format!(
                "“{variable}” is not an environment variable name: use uppercase letters, digits and '_', such as MY_API_KEY."
            )));
        }
        let method = Method::Env { variable: variable.to_string() };
        Ok(self.accounts.add(provider, label, method.name(), &method.detail(), activate, (self.clock)())?)
    }

    /// Keep the catalogue of services in `dir` too (an updated copy is read from there).
    pub fn with_data_dir(mut self, dir: std::path::PathBuf) -> Self {
        self.data_dir = Some(dir);
        self
    }

    /// The data folder, when there is one.
    pub fn data_dir(&self) -> Option<&std::path::Path> {
        self.data_dir.as_deref()
    }

    /// Connect with the credentials of a service principal in Microsoft Entra ID. Its secret is kept in the keychain.
    pub fn connect_entra(
        &self,
        provider: &str,
        label: &str,
        app: &EntraApp<'_>,
        client_secret: &Secret,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        let (tenant, client_id, authority) = (app.tenant, app.client_id, app.authority);
        self.check_provider(provider)?;
        if let Some(authority) = authority {
            ranzip_oauth::endpoint(authority, "authority").map_err(|e| ConnectError::Invalid(e.to_string()))?;
        }
        if !crate::exchange::valid_tenant(tenant) {
            return Err(ConnectError::Invalid(format!("“{tenant}” is not a tenant: use its id or its domain name.")));
        }
        if !crate::exchange::valid_client_id(client_id) {
            return Err(ConnectError::Invalid(format!("“{client_id}” is not an application id.")));
        }
        validate_value(client_secret.expose())?;
        let method = Method::Entra {
            tenant: tenant.to_string(),
            client_id: client_id.to_string(),
            authority: authority.map(str::to_string),
        };
        let account = self.accounts.add(provider, label, method.name(), &method.detail(), activate, (self.clock)())?;
        if let Err(error) = self.keychain.set(&account.id, client_secret) {
            let _ = self.accounts.remove(&account.id);
            return Err(error.into());
        }
        Ok(account)
    }

    /// Connect to Azure with the Azure CLI that is installed here: `az` prints a token, which is a command like any other and
    /// is approved the same way.
    pub fn connect_azure_cli(
        &self,
        provider: &str,
        label: &str,
        approve: bool,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        let argv: Vec<String> = [
            "az",
            "account",
            "get-access-token",
            "--resource",
            "https://cognitiveservices.azure.com",
            "--query",
            "accessToken",
            "--output",
            "tsv",
        ]
        .iter()
        .map(|s| s.to_string())
        .collect();
        self.connect_command(provider, label, &argv, approve, activate)
    }

    /// Connect with AWS access keys, kept in the keychain as one secret. `session_token` is for temporary keys.
    pub fn connect_aws_keys(
        &self,
        provider: &str,
        label: &str,
        keys: &ranzip_providers::sigv4::AwsCredentials,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        for part in [Some(&keys.access_key_id), Some(&keys.secret_access_key), keys.session_token.as_ref()]
            .into_iter()
            .flatten()
        {
            validate_value(part)?;
        }
        self.connect_key(provider, label, &ranzip_providers::bedrock::Credential::keys_secret(keys), activate)
    }

    /// Connect with a profile of the AWS tools: its keys, or its single sign-on. Only that profile is read, when it is used.
    pub fn connect_aws_profile(
        &self,
        provider: &str,
        label: &str,
        profile: &str,
        sso: bool,
        aws_dir: Option<&std::path::Path>,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        if !crate::aws::valid_profile(profile) {
            return Err(ConnectError::Invalid(format!("“{profile}” is not a profile name.")));
        }
        let detail = json!({"profile": profile, "aws_dir": aws_dir.map(|d| d.display().to_string())});
        let method = if sso { "aws-sso" } else { "aws-profile" };
        Ok(self.accounts.add(provider, label, method, &detail, activate, (self.clock)())?)
    }

    /// The same single sign-on, with the portal at an address of the person's own (a private endpoint or a sovereign cloud).
    pub fn connect_aws_sso_at(
        &self,
        provider: &str,
        label: &str,
        profile: &str,
        aws_dir: Option<&std::path::Path>,
        portal_url: &str,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        ranzip_oauth::endpoint(portal_url, "portal address").map_err(|e| ConnectError::Invalid(e.to_string()))?;
        if !crate::aws::valid_profile(profile) {
            return Err(ConnectError::Invalid(format!("“{profile}” is not a profile name.")));
        }
        let detail =
            json!({"profile": profile, "aws_dir": aws_dir.map(|d| d.display().to_string()), "portal_url": portal_url});
        Ok(self.accounts.add(provider, label, "aws-sso", &detail, activate, (self.clock)())?)
    }

    /// Connect with a web identity: a token in a file, exchanged for a role's temporary keys at the security token service.
    pub fn connect_aws_web_identity(
        &self,
        provider: &str,
        label: &str,
        identity: &WebIdentity<'_>,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        let role_arn = identity.role_arn;
        if !role_arn.starts_with("arn:")
            || role_arn.len() > 2048
            || role_arn.chars().any(|c| c.is_whitespace() || c.is_control())
        {
            return Err(ConnectError::Invalid(
                "The role must be an ARN, such as arn:aws:iam::123456789012:role/name.".into(),
            ));
        }
        if !ranzip_providers::bedrock::valid_region(identity.region) {
            return Err(ConnectError::Invalid(format!(
                "“{}” is not a region name, such as us-east-1.",
                identity.region
            )));
        }
        if let Some(url) = identity.sts_url {
            ranzip_oauth::endpoint(url, "token service address").map_err(|e| ConnectError::Invalid(e.to_string()))?;
        }
        let detail = json!({
            "role_arn": role_arn,
            "token_file": identity.token_file.display().to_string(),
            "region": identity.region,
            "sts_url": identity.sts_url,
        });
        Ok(self.accounts.add(provider, label, "aws-web-identity", &detail, activate, (self.clock)())?)
    }

    /// Connect to Vertex AI with the text of a credentials file: a service account's key file, or the application default
    /// credentials the Google command line writes. The file is checked now, kept in the keychain, and not read from disk again.
    pub fn connect_google(
        &self,
        provider: &str,
        label: &str,
        file_text: &str,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        crate::google::check(file_text).map_err(ConnectError::Invalid)?;
        let secret = crate::google::to_secret(file_text);
        validate_value(secret.expose())?;
        let account = self.accounts.add(provider, label, "google", &json!({}), activate, (self.clock)())?;
        if let Err(error) = self.keychain.set(&account.id, &secret) {
            let _ = self.accounts.remove(&account.id);
            return Err(error.into());
        }
        Ok(account)
    }

    /// Use other limits for commands (tests).
    pub fn with_command_limits(mut self, limits: crate::command::Limits) -> Self {
        self.limits = limits;
        self
    }

    /// Connect with a key that a command prints. The command is **not run and not approved** until `approve` is true,
    /// and then only for these exact arguments: without it the answer is [`ConnectError::NeedsApproval`], which carries
    /// what the person is asked to approve.
    pub fn connect_command(
        &self,
        provider: &str,
        label: &str,
        argv: &[String],
        approve: bool,
        activate: bool,
    ) -> Result<Account, ConnectError> {
        self.check_provider(provider)?;
        crate::command::validate(argv).map_err(ConnectError::Invalid)?;
        let hash = crate::command::hash(argv);
        if !approve && !self.accounts.command_approved(&hash, provider)? {
            return Err(ConnectError::NeedsApproval { command: crate::command::display(argv), hash });
        }
        let method = Method::Command { argv: argv.to_vec() };
        let account = self.accounts.add(provider, label, method.name(), &method.detail(), activate, (self.clock)())?;
        self.accounts.approve_command(&hash, provider, (self.clock)())?;
        Ok(account)
    }

    /// Whether the command an account runs is approved, as the screen shows it.
    pub fn command_is_approved(&self, provider: &str, argv: &[String]) -> bool {
        self.accounts.command_approved(&crate::command::hash(argv), provider).unwrap_or(false)
    }

    /// Take back the approval of the command an account runs. The account stays and stops working until it is approved again.
    pub fn revoke_command(&self, id: &str) -> Result<(), ConnectError> {
        if let Some(account) = self.accounts.get(id)?
            && let Some(hash) = account.detail["hash"].as_str()
        {
            self.accounts.revoke_command(hash)?;
        }
        Ok(())
    }

    /// Make an account the one calls use.
    pub fn use_account(&self, id: &str) -> Result<Account, ConnectError> {
        Ok(self.accounts.activate(id)?)
    }

    /// Change an account's label.
    pub fn rename(&self, id: &str, label: &str) -> Result<(), ConnectError> {
        Ok(self.accounts.rename(id, label)?)
    }

    /// Remove an account and its secret.
    pub fn disconnect(&self, id: &str) -> Result<Account, ConnectError> {
        let account = self.accounts.remove(id)?;
        // A secret that cannot be removed is reported: leaving a key behind unannounced would be worse than failing.
        self.keychain.remove(&account.id)?;
        Ok(account)
    }

    /// Whether a key is kept under the provider's own name (as `set-key` keeps it).
    pub fn has_own_key(&self, provider: &str) -> Result<bool, ConnectError> {
        validate_name(provider)?;
        Ok(self.keychain.get(provider)?.is_some())
    }

    /// Forget what is kept for a provider that is going: its accounts and their secrets, the key under its name, the
    /// approvals of its commands and the models it listed. Keys in environment variables are the person's and stay. A
    /// secret that cannot be removed stops this, with what went before it already gone.
    pub fn forget_provider(&self, provider: &str) -> Result<Forgotten, ConnectError> {
        self.check_provider(provider)?;
        let mut forgotten = Forgotten::default();
        for account in self.accounts.list(Some(provider))? {
            self.disconnect(&account.id)?;
            forgotten.accounts.push(account.label);
        }
        forgotten.key = self.keychain.remove(provider)?;
        self.accounts.forget_provider(provider)?;
        Ok(forgotten)
    }

    fn check_provider(&self, provider: &str) -> Result<(), ConnectError> {
        validate_name(provider)?;
        if provider == "sim" {
            return Err(ConnectError::Invalid("The simulated models have no account.".into()));
        }
        Ok(())
    }
}

impl AccountLabels for Connect {
    fn used(&self, provider: &str) -> Option<String> {
        let account = self.accounts.active(provider).ok().flatten()?;
        let _ = self.accounts.touch(&account.id, (self.clock)());
        Some(account.label)
    }
}
