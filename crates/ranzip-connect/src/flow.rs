//! Connecting to a service from start to end, for every face that does it (the command line and the app): the provider is
//! built from the catalogue and what the person entered, the account is made by the method chosen, and only then is the
//! provider written to `providers.toml`. If anything is refused, nothing is written.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::str::FromStr;

use ranzip_core::Secret;
use ranzip_providers::sigv4::AwsCredentials;
use ranzip_providers::{ProviderConfig, ProviderKind, ProvidersConfig};
use ranzip_store::Account;

use crate::accounts::{Connect, ConnectError, EntraApp, WebIdentity};
use crate::services::Services;

/// How a person signs in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SignIn {
    /// A key kept in the keychain.
    Key,
    /// A key read from an environment variable.
    Env,
    /// A key printed by an approved command.
    Command,
    /// A service principal of Microsoft Entra ID.
    Entra,
    /// The Azure CLI.
    AzureCli,
    /// AWS access keys.
    AwsKeys,
    /// A profile of the AWS command line.
    AwsProfile,
    /// Single sign-on of such a profile.
    AwsSso,
    /// A web identity.
    AwsWebIdentity,
    /// A Google credentials file.
    Google,
    /// The Claude Code program on this computer.
    Program,
}

impl FromStr for SignIn {
    type Err = String;

    fn from_str(text: &str) -> Result<Self, String> {
        Ok(match text {
            "key" => SignIn::Key,
            "env" => SignIn::Env,
            "command" => SignIn::Command,
            "entra" => SignIn::Entra,
            "azure-cli" => SignIn::AzureCli,
            "aws-keys" => SignIn::AwsKeys,
            "aws-profile" => SignIn::AwsProfile,
            "aws-sso" => SignIn::AwsSso,
            "aws-web-identity" => SignIn::AwsWebIdentity,
            "google" => SignIn::Google,
            "program" => SignIn::Program,
            other => return Err(format!("“{other}” is not a way to sign in.")),
        })
    }
}

/// What a person entered to connect. A secret is in a [`Secret`] and goes to the keychain; nothing here is logged.
#[derive(Default)]
pub struct ConnectRequest {
    /// The service, by its id in the catalogue (or `claude-code`, `ollama`, `lmstudio`, `vllm`).
    pub service: String,
    /// The name of the provider, when it is not the service's id.
    pub name: Option<String>,
    /// The label of the account.
    pub label: String,
    /// Make the account the one in use.
    pub activate: bool,
    /// The person approved the command or program that is shown.
    pub approve: bool,
    /// The settings the service asks for.
    pub settings: BTreeMap<String, String>,
    /// The key (for `Key`) or the client secret (for `Entra`).
    pub secret: Option<Secret>,
    /// The environment variable (for `Env`).
    pub variable: Option<String>,
    /// The command (for `Command`).
    pub argv: Vec<String>,
    /// The profile (for the AWS profile methods).
    pub profile: Option<String>,
    /// The Entra tenant.
    pub tenant: Option<String>,
    /// The Entra application's id.
    pub client_id: Option<String>,
    /// The role (for a web identity).
    pub role_arn: Option<String>,
    /// The token file (for a web identity).
    pub token_file: Option<PathBuf>,
    /// AWS access keys (for `AwsKeys`).
    pub aws_keys: Option<AwsCredentials>,
    /// The text of a Google credentials file.
    pub file_text: Option<String>,
}

/// What came of it.
pub enum Outcome {
    /// Connected. The provider is to be written to the file; the account is there when the method makes one.
    Connected {
        /// The provider.
        provider: ProviderConfig,
        /// The account.
        account: Option<Account>,
    },
}

fn missing(what: &str, method: &str) -> ConnectError {
    ConnectError::Invalid(format!("Signing in with {method} needs {what}."))
}

/// Put a provider into the configuration, replacing one with the same name and bringing it back if it had been removed.
pub fn put_provider(config: &mut ProvidersConfig, provider: ProviderConfig) {
    config.restore_provider(&provider.name);
    match config.providers.iter_mut().find(|p| p.name == provider.name) {
        Some(existing) => *existing = provider,
        None => config.providers.push(provider),
    }
}

impl Connect {
    /// Connect to a service. Nothing is written to `config`: the caller saves it when this returns `Ok`.
    pub fn connect_service(
        &self,
        services: &Services,
        method: SignIn,
        request: &ConnectRequest,
    ) -> Result<Outcome, ConnectError> {
        let id = request.service.as_str();
        if id == "claude-code" || method == SignIn::Program {
            let found = self.find_claude_code().ok_or_else(|| {
                ConnectError::Invalid("Claude Code was not found on this computer. Install it, and try again.".into())
            })?;
            if !request.approve {
                return Err(ConnectError::NeedsApproval {
                    command: format!(
                        "{}{}",
                        found.path.display(),
                        found.version.map(|v| format!("  ({v})")).unwrap_or_default()
                    ),
                    hash: String::new(),
                });
            }
            let mut provider = self.approve_claude_code(&found.path)?;
            if let Some(name) = &request.name {
                provider.name = name.clone();
            }
            return Ok(Outcome::Connected { provider, account: None });
        }
        let local_kind = match id {
            "ollama" => Some(ProviderKind::Ollama),
            "lmstudio" => Some(ProviderKind::Lmstudio),
            "vllm" => Some(ProviderKind::Vllm),
            _ => None,
        };
        let provider = match (local_kind, services.get(id)) {
            (Some(kind), _) => ProviderConfig {
                name: request.name.clone().unwrap_or_else(|| id.to_string()),
                ..ProviderConfig::builtin(kind)
            },
            (None, Some(service)) => {
                service.provider_config(request.name.as_deref(), &request.settings).map_err(ConnectError::Invalid)?
            }
            (None, None) => {
                return Err(ConnectError::Invalid(format!("There is no service called “{id}” in the catalogue.")));
            }
        };
        let name = provider.name.clone();
        let account = self.add_account(&name, method, request)?;
        Ok(Outcome::Connected { provider, account })
    }

    /// Make an account for a provider that already exists, by the method chosen.
    pub fn add_account(
        &self,
        provider: &str,
        method: SignIn,
        request: &ConnectRequest,
    ) -> Result<Option<Account>, ConnectError> {
        let (label, activate, approve) = (request.label.as_str(), request.activate, request.approve);
        let name = provider;
        Ok(match method {
            SignIn::Key => {
                let key = request.secret.as_ref().ok_or_else(|| missing("a key", "a key"))?;
                Some(self.connect_key(name, label, key, activate)?)
            }
            SignIn::Env => {
                let variable =
                    request.variable.as_deref().ok_or_else(|| missing("a variable name", "an environment variable"))?;
                Some(self.connect_env(name, label, variable, activate)?)
            }
            SignIn::Command => {
                if request.argv.is_empty() {
                    return Err(missing("the command", "a command"));
                }
                Some(self.connect_command(name, label, &request.argv, approve, activate)?)
            }
            SignIn::AzureCli => Some(self.connect_azure_cli(name, label, approve, activate)?),
            SignIn::Entra => {
                let secret = request.secret.as_ref().ok_or_else(|| missing("the client secret", "Entra ID"))?;
                let tenant = request.tenant.as_deref().ok_or_else(|| missing("the tenant", "Entra ID"))?;
                let client_id =
                    request.client_id.as_deref().ok_or_else(|| missing("the application id", "Entra ID"))?;
                Some(self.connect_entra(
                    name,
                    label,
                    &EntraApp { tenant, client_id, authority: None },
                    secret,
                    activate,
                )?)
            }
            SignIn::AwsKeys => {
                let keys = request.aws_keys.as_ref().ok_or_else(|| missing("the access keys", "AWS access keys"))?;
                Some(self.connect_aws_keys(name, label, keys, activate)?)
            }
            SignIn::AwsProfile | SignIn::AwsSso => {
                let profile = request.profile.as_deref().ok_or_else(|| missing("a profile", "an AWS profile"))?;
                Some(self.connect_aws_profile(name, label, profile, method == SignIn::AwsSso, None, activate)?)
            }
            SignIn::AwsWebIdentity => {
                let role = request.role_arn.as_deref().ok_or_else(|| missing("the role", "a web identity"))?;
                let file = request.token_file.as_deref().ok_or_else(|| missing("the token file", "a web identity"))?;
                let region = request
                    .settings
                    .get("region")
                    .map(String::as_str)
                    .ok_or_else(|| missing("the region", "a web identity"))?;
                Some(self.connect_aws_web_identity(
                    name,
                    label,
                    &WebIdentity { role_arn: role, token_file: file, region, sts_url: None },
                    activate,
                )?)
            }
            SignIn::Google => {
                let text = request.file_text.as_deref().ok_or_else(|| missing("the credentials file", "Google"))?;
                Some(self.connect_google(name, label, text, activate)?)
            }
            SignIn::Program => return Err(ConnectError::Invalid("Claude Code is approved, not signed in to.".into())),
        })
    }
}
