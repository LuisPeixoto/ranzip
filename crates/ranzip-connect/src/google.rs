//! Google credentials for Vertex AI (ADR-0077): a service account and the application default credentials of a person.
//!
//! The file of a service account (or the `authorized_user` file the Google command line writes) is read **once, when the
//! account is made**, checked, and kept in the keychain as one secret. What travels to Vertex is a short-lived access token:
//! a service account signs a request for it (RS256, with `ring`) and a person's credentials renew theirs with the refresh
//! token. Nothing is scanned for, and nothing is read again from disk.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ranzip_core::Secret;
use ranzip_oauth::{Reach, endpoint, token_request};
use ranzip_providers::secrets::SecretError;
use ring::rand::SystemRandom;
use ring::signature::{RSA_PKCS1_SHA256, RsaKeyPair};
use serde_json::{Value, json};

use crate::exchange::{Token, blocking};

/// The scope a token needs to call Vertex AI.
pub const SCOPE: &str = "https://www.googleapis.com/auth/cloud-platform";
/// Where Google issues tokens.
pub const TOKEN_URI: &str = "https://oauth2.googleapis.com/token";

/// What a credentials file holds, once it is checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Kind {
    /// A service account.
    ServiceAccount,
    /// The credentials of a person, renewed with a refresh token.
    AuthorizedUser,
}

fn field<'a>(value: &'a Value, name: &str) -> Result<&'a str, String> {
    value[name].as_str().filter(|v| !v.is_empty()).ok_or_else(|| format!("The credentials have no {name}."))
}

/// Check the text of a credentials file and say what it is.
pub fn check(text: &str) -> Result<Kind, String> {
    if text.len() > 8 * 1024 {
        return Err("The credentials file is larger than a Google credentials file is.".into());
    }
    let value: Value = serde_json::from_str(text).map_err(|_| "The credentials file is not JSON.".to_string())?;
    let kind = match value["type"].as_str() {
        Some("service_account") => {
            field(&value, "client_email")?;
            let key = field(&value, "private_key")?;
            signing_key(key)?;
            Kind::ServiceAccount
        }
        Some("authorized_user") => {
            for name in ["client_id", "client_secret", "refresh_token"] {
                field(&value, name)?;
            }
            Kind::AuthorizedUser
        }
        _ => return Err("The credentials are neither a service account nor application default credentials.".into()),
    };
    if let Some(uri) = value["token_uri"].as_str() {
        endpoint(uri, "token address").map_err(|e| e.to_string())?;
    }
    Ok(kind)
}

/// What is kept in the keychain for such a file: the text, as base64, so it is one word.
pub fn to_secret(text: &str) -> Secret {
    Secret::new(STANDARD.encode(text.as_bytes()))
}

fn from_secret(secret: &Secret) -> Result<Value, SecretError> {
    let bytes = STANDARD
        .decode(secret.expose())
        .map_err(|_| SecretError::Invalid("The stored Google credentials are damaged.".into()))?;
    serde_json::from_slice(&bytes)
        .map_err(|_| SecretError::Invalid("The stored Google credentials are damaged.".into()))
}

fn signing_key(pem: &str) -> Result<RsaKeyPair, String> {
    let (label, rest) = pem
        .trim()
        .strip_prefix("-----BEGIN ")
        .and_then(|r| r.split_once("-----"))
        .ok_or_else(|| "The private key is not in PEM form.".to_string())?;
    let body: String = rest.lines().filter(|l| !l.starts_with("-----")).collect::<Vec<_>>().join("");
    let der = STANDARD.decode(body.trim()).map_err(|_| "The private key is not valid base64.".to_string())?;
    let pair = if label == "RSA PRIVATE KEY" { RsaKeyPair::from_der(&der) } else { RsaKeyPair::from_pkcs8(&der) };
    pair.map_err(|_| "The private key is not an RSA key Ranzip can use.".to_string())
}

/// A signed request for a token (a JWT, RFC 7523).
fn assertion(account: &Value, token_uri: &str, now: i64) -> Result<String, SecretError> {
    let invalid = |m: String| SecretError::Invalid(m);
    let key = signing_key(field(account, "private_key").map_err(invalid)?).map_err(SecretError::Invalid)?;
    let header = URL_SAFE_NO_PAD.encode(br#"{"alg":"RS256","typ":"JWT"}"#);
    let claims = json!({
        "iss": field(account, "client_email").map_err(SecretError::Invalid)?,
        "scope": SCOPE,
        "aud": token_uri,
        "iat": now,
        "exp": now + 3600,
    });
    let signing_input = format!("{header}.{}", URL_SAFE_NO_PAD.encode(claims.to_string()));
    let mut signature = vec![0u8; key.public().modulus_len()];
    key.sign(&RSA_PKCS1_SHA256, &SystemRandom::new(), signing_input.as_bytes(), &mut signature)
        .map_err(|_| SecretError::Failed("The private key could not sign the request for a token.".into()))?;
    Ok(format!("{signing_input}.{}", URL_SAFE_NO_PAD.encode(signature)))
}

/// Exchange the stored credentials for an access token. Blocking.
pub(crate) fn exchange(secret: &Secret) -> Result<Token, SecretError> {
    let file = from_secret(secret)?;
    let token_uri = file["token_uri"].as_str().unwrap_or(TOKEN_URI).to_string();
    let now =
        std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0);
    let form: Vec<(&'static str, String)> = match file["type"].as_str() {
        Some("service_account") => vec![
            ("grant_type", "urn:ietf:params:oauth:grant-type:jwt-bearer".to_string()),
            ("assertion", assertion(&file, &token_uri, now)?),
        ],
        Some("authorized_user") => vec![
            ("grant_type", "refresh_token".to_string()),
            ("client_id", field(&file, "client_id").map_err(SecretError::Invalid)?.to_string()),
            ("client_secret", field(&file, "client_secret").map_err(SecretError::Invalid)?.to_string()),
            ("refresh_token", field(&file, "refresh_token").map_err(SecretError::Invalid)?.to_string()),
        ],
        _ => {
            return Err(SecretError::Invalid(
                "The stored Google credentials are of a kind Ranzip does not know.".into(),
            ));
        }
    };
    blocking(async move {
        let url = endpoint(&token_uri, "token address").map_err(|e| SecretError::Failed(e.to_string()))?;
        let reach = Reach::of(&url).await;
        let pairs: Vec<(&str, String)> = form.iter().map(|(k, v)| (*k, v.clone())).collect();
        let response = token_request(&reach, &url, &pairs).await.map_err(|e| SecretError::Failed(e.to_string()))?;
        let seconds = response.expires_in.unwrap_or(300).clamp(60, 3600) as u64;
        Ok::<_, SecretError>(Token {
            value: Secret::new(response.access_token),
            lives: Duration::from_secs(seconds.saturating_sub(60).max(30)),
        })
    })?
}

/// A project id: lowercase letters, digits and hyphens, 6 to 30 characters, starting with a letter.
pub fn valid_project(project: &str) -> bool {
    (6..=30).contains(&project.len())
        && project.starts_with(|c: char| c.is_ascii_lowercase())
        && !project.ends_with('-')
        && project.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// A location: `global`, or a region such as `us-central1`.
pub fn valid_location(location: &str) -> bool {
    (3..=30).contains(&location.len())
        && location.starts_with(|c: char| c.is_ascii_lowercase())
        && location.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The address of the OpenAI-compatible endpoint of a project in a location.
pub fn endpoint_address(project: &str, location: &str) -> String {
    let host = if location == "global" {
        "aiplatform.googleapis.com".to_string()
    } else {
        format!("{location}-aiplatform.googleapis.com")
    };
    format!("https://{host}/v1/projects/{project}/locations/{location}/endpoints/openapi")
}
