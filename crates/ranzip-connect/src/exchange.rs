//! Credentials that are exchanged for a short-lived token (ADR-0077): a service principal of Microsoft Entra ID, a Google
//! service account, an IBM Cloud key, a SAP service key. The secret behind an account stays in the keychain; what travels to a
//! provider is the token, kept in memory until a minute before it expires.

use std::future::Future;
use std::time::Duration;

use ranzip_core::Secret;
use ranzip_oauth::{Reach, endpoint, token_request};
use ranzip_providers::secrets::SecretError;
use ranzip_store::Account;

use crate::accounts::Connect;

/// A token and how long it lasts.
pub(crate) struct Token {
    pub value: Secret,
    pub lives: Duration,
}

/// The method names that are exchanges.
pub(crate) fn handles(method: &str) -> bool {
    matches!(method, "entra" | "aws-profile" | "aws-sso" | "aws-web-identity" | "google")
}

/// Run a future to its end from code that is not async. It gets a thread and a runtime of its own, so it is safe to call from
/// any thread, including one that belongs to another runtime.
pub(crate) fn blocking<T: Send + 'static>(work: impl Future<Output = T> + Send + 'static) -> Result<T, SecretError> {
    std::thread::spawn(move || {
        tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map(|runtime| runtime.block_on(work))
            .map_err(|e| SecretError::Failed(format!("Could not start to ask for a token: {e}")))
    })
    .join()
    .map_err(|_| SecretError::Failed("Asking for a token stopped unexpectedly.".into()))?
}

/// The most a token is kept, whatever the server says.
const MAX_LIFE: Duration = Duration::from_secs(3600);

fn lives(expires_in: Option<i64>) -> Duration {
    let seconds = expires_in.unwrap_or(300).clamp(60, MAX_LIFE.as_secs() as i64) as u64;
    // A minute early, so a call never starts with a token about to run out.
    Duration::from_secs(seconds.saturating_sub(60).max(30))
}

/// Ask a token endpoint for a token with the client-credentials grant.
pub(crate) async fn client_credentials(
    token_url: &str,
    id: &str,
    secret: &str,
    scope: &str,
) -> Result<Token, SecretError> {
    let url = endpoint(token_url, "token address").map_err(|e| SecretError::Failed(e.to_string()))?;
    let reach = Reach::of(&url).await;
    let response = token_request(
        &reach,
        &url,
        &[
            ("grant_type", "client_credentials".to_string()),
            ("client_id", id.to_string()),
            ("client_secret", secret.to_string()),
            ("scope", scope.to_string()),
        ],
    )
    .await
    .map_err(|e| SecretError::Failed(e.to_string()))?;
    Ok(Token { value: Secret::new(response.access_token), lives: lives(response.expires_in) })
}

/// A tenant of Microsoft Entra ID: a GUID or a domain name.
pub fn valid_tenant(tenant: &str) -> bool {
    !tenant.is_empty()
        && tenant.len() <= 128
        && tenant.starts_with(|c: char| c.is_ascii_alphanumeric())
        && tenant.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '.'))
        && !tenant.contains("..")
}

/// The id of an application registered in Entra ID.
pub fn valid_client_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 64 && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// What Azure's AI services accept a token for.
pub const AZURE_SCOPE: &str = "https://cognitiveservices.azure.com/.default";
/// Where Microsoft Entra ID issues tokens.
pub const ENTRA_AUTHORITY: &str = "https://login.microsoftonline.com";

/// Exchange the credentials of an account for a token. Blocking; the caller keeps the token.
pub(crate) fn exchange(connect: &Connect, account: &Account) -> Result<Token, SecretError> {
    let secret_of = || {
        connect.keychain.get(&account.id)?.ok_or_else(|| {
            SecretError::Failed(format!("The secret of the account “{}” is not in the keychain.", account.label))
        })
    };
    match account.method.as_str() {
        "entra" => {
            let secret = secret_of()?;
            let (tenant, client) = (
                account.detail["tenant"].as_str().unwrap_or_default(),
                account.detail["client_id"].as_str().unwrap_or_default(),
            );
            if !valid_tenant(tenant) || !valid_client_id(client) {
                return Err(SecretError::Invalid(format!(
                    "The account “{}” has a tenant or an application id that is not valid.",
                    account.label
                )));
            }
            let authority =
                account.detail["authority"].as_str().unwrap_or(ENTRA_AUTHORITY).trim_end_matches('/').to_string();
            let url = format!("{authority}/{tenant}/oauth2/v2.0/token");
            let (client, secret) = (client.to_string(), secret.expose().to_string());
            blocking(async move { client_credentials(&url, &client, &secret, AZURE_SCOPE).await })?
        }
        "google" => crate::google::exchange(&secret_of()?),
        "aws-profile" => crate::aws::profile_keys(&account.detail),
        "aws-sso" => crate::aws::sso_keys(&account.detail),
        "aws-web-identity" => crate::aws::web_identity_keys(&account.detail),
        other => Err(SecretError::Unavailable(format!("The method “{other}” is not an exchange."))),
    }
}
