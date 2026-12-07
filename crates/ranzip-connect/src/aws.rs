//! Amazon Web Services credentials for Bedrock (ADR-0077): a named profile, single sign-on and a web identity.
//!
//! The files of the AWS command line (`~/.aws/config`, `~/.aws/credentials` and the sign-in cache) are read **only after a
//! person chose that method**, only the one profile named, and the account says which file. Nothing is scanned for. What
//! comes out is a set of temporary access keys, kept in memory until they run out, never written anywhere.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ranzip_oauth::{Reach, endpoint};
use ranzip_providers::bedrock::Credential;
use ranzip_providers::secrets::SecretError;
use ranzip_providers::sigv4::AwsCredentials;
use serde_json::Value;

use crate::exchange::{Token, blocking};

/// The most a file of the AWS tools is read.
const MAX_FILE: u64 = 256 * 1024;

/// A profile name: letters, digits and a few separators.
pub fn valid_profile(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '@' | '+' | '='))
}

/// Where the files of the AWS tools are: `~/.aws`, or the folder an account names.
pub fn aws_dir(detail: &Value) -> Result<PathBuf, SecretError> {
    match detail["aws_dir"].as_str() {
        Some(dir) => Ok(PathBuf::from(dir)),
        None => dirs::home_dir()
            .map(|h| h.join(".aws"))
            .ok_or_else(|| SecretError::Unavailable("There is no home folder to find the AWS files in.".into())),
    }
}

/// The sections of an AWS ini file: `[name]` mapped to its keys. A `profile ` prefix in a section name is dropped, and `#` and
/// `;` start comments.
pub fn parse_ini(text: &str) -> BTreeMap<String, BTreeMap<String, String>> {
    let mut sections: BTreeMap<String, BTreeMap<String, String>> = BTreeMap::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') || line.starts_with(';') {
            continue;
        }
        if let Some(name) = line.strip_prefix('[').and_then(|l| l.strip_suffix(']')) {
            let name = name.trim();
            let name = name.strip_prefix("profile ").map(str::trim).unwrap_or(name);
            sections.entry(name.to_string()).or_default();
            current = Some(name.to_string());
        } else if let (Some(section), Some((key, value))) = (&current, line.split_once('=')) {
            sections.get_mut(section).map(|s| s.insert(key.trim().to_lowercase(), value.trim().to_string()));
        }
    }
    sections
}

fn read_limited(path: &Path) -> Result<String, SecretError> {
    let metadata = std::fs::metadata(path)
        .map_err(|e| SecretError::Failed(format!("Cannot read {}: {}.", path.display(), e.kind())))?;
    if metadata.len() > MAX_FILE {
        return Err(SecretError::Failed(format!("{} is larger than Ranzip reads.", path.display())));
    }
    std::fs::read_to_string(path)
        .map_err(|e| SecretError::Failed(format!("Cannot read {}: {}.", path.display(), e.kind())))
}

fn keys_token(keys: AwsCredentials, lives: Duration) -> Token {
    Token { value: Credential::keys_secret(&keys), lives }
}

/// The keys of a profile that has them written in `credentials` (or in `config`).
pub fn profile_keys(detail: &Value) -> Result<Token, SecretError> {
    let profile = detail["profile"].as_str().unwrap_or_default();
    if !valid_profile(profile) {
        return Err(SecretError::Invalid("The profile name is not valid.".into()));
    }
    let dir = aws_dir(detail)?;
    let mut merged: BTreeMap<String, String> = BTreeMap::new();
    for file in ["config", "credentials"] {
        let path = dir.join(file);
        if path.exists()
            && let Some(section) = parse_ini(&read_limited(&path)?).remove(profile)
        {
            merged.extend(section);
        }
    }
    if merged.is_empty() {
        return Err(SecretError::Failed(format!("The profile “{profile}” is not in {}.", dir.display())));
    }
    if merged.contains_key("credential_process") {
        return Err(SecretError::Unavailable(format!(
            "The profile “{profile}” gets its keys from a program (credential_process). Ranzip does not run it from a profile: connect with a command instead, so you approve exactly what runs."
        )));
    }
    if merged.contains_key("role_arn") && !merged.contains_key("web_identity_token_file") {
        return Err(SecretError::Unavailable(format!(
            "The profile “{profile}” assumes a role from another profile, which this version does not do yet."
        )));
    }
    let (Some(id), Some(secret)) = (merged.get("aws_access_key_id"), merged.get("aws_secret_access_key")) else {
        return Err(SecretError::Failed(format!("The profile “{profile}” has no access keys.")));
    };
    let keys = AwsCredentials {
        access_key_id: id.clone(),
        secret_access_key: secret.clone(),
        session_token: merged.get("aws_session_token").cloned(),
    };
    // Static keys do not run out on their own; they are read again after a while in case the file changed.
    Ok(keys_token(keys, Duration::from_secs(300)))
}

/// Single sign-on: the cached sign-in token of the profile's start address is exchanged for the role's keys.
pub fn sso_keys(detail: &Value) -> Result<Token, SecretError> {
    let profile = detail["profile"].as_str().unwrap_or_default();
    if !valid_profile(profile) {
        return Err(SecretError::Invalid("The profile name is not valid.".into()));
    }
    let dir = aws_dir(detail)?;
    let config = parse_ini(&read_limited(&dir.join("config"))?);
    let section = config.get(profile).ok_or_else(|| {
        SecretError::Failed(format!("The profile “{profile}” is not in {}.", dir.join("config").display()))
    })?;
    let session = section
        .get("sso_session")
        .and_then(|name| config.get(&format!("sso-session {name}")).or_else(|| config.get(name)));
    let pick = |key: &str| section.get(key).or_else(|| session.and_then(|s| s.get(key))).cloned();
    let (Some(start), Some(region), Some(account), Some(role)) =
        (pick("sso_start_url"), pick("sso_region"), pick("sso_account_id"), pick("sso_role_name"))
    else {
        return Err(SecretError::Failed(format!("The profile “{profile}” is not set up for single sign-on.")));
    };
    let token = cached_sso_token(&dir.join("sso").join("cache"), &start)?;
    let portal = match detail["portal_url"].as_str() {
        Some(url) => url.trim_end_matches('/').to_string(),
        None => {
            if !crate::aws::valid_region(&region) {
                return Err(SecretError::Invalid("The sign-on region is not valid.".into()));
            }
            format!("https://portal.sso.{region}.amazonaws.com")
        }
    };
    let url = format!("{portal}/federation/credentials?role_name={}&account_id={}", encode(&role), encode(&account));
    let value = blocking(async move { get_json(&url, &[("x-amz-sso_bearer_token", token)]).await })??;
    let creds = &value["roleCredentials"];
    let field = |name: &str| creds[name].as_str().map(str::to_string);
    let (Some(id), Some(secret), Some(session_token)) =
        (field("accessKeyId"), field("secretAccessKey"), field("sessionToken"))
    else {
        return Err(SecretError::Failed("Single sign-on did not return keys.".into()));
    };
    let expires_ms = creds["expiration"].as_i64().unwrap_or(0);
    let lives = lives_until_ms(expires_ms);
    Ok(keys_token(
        AwsCredentials { access_key_id: id, secret_access_key: secret, session_token: Some(session_token) },
        lives,
    ))
}

fn cached_sso_token(cache: &Path, start_url: &str) -> Result<String, SecretError> {
    let entries = std::fs::read_dir(cache).map_err(|_| {
        SecretError::Failed(format!(
            "There is no sign-in on this computer ({} is missing). Run `aws sso login`.",
            cache.display()
        ))
    })?;
    let now = now_seconds();
    let mut best: Option<(i64, String)> = None;
    for entry in entries.flatten().take(200) {
        let path = entry.path();
        if path.extension().and_then(|e| e.to_str()) != Some("json") {
            continue;
        }
        let Ok(text) = read_limited(&path) else { continue };
        let Ok(value) = serde_json::from_str::<Value>(&text) else { continue };
        if value["startUrl"].as_str() != Some(start_url) {
            continue;
        }
        let (Some(token), Some(expires)) = (value["accessToken"].as_str(), value["expiresAt"].as_str()) else {
            continue;
        };
        let Some(expires) = parse_iso(expires) else { continue };
        if expires > now && best.as_ref().is_none_or(|(at, _)| expires > *at) {
            best = Some((expires, token.to_string()));
        }
    }
    best.map(|(_, token)| token).ok_or_else(|| {
        SecretError::Failed("The single sign-on has expired or was never done. Run `aws sso login`.".into())
    })
}

/// A web identity: the token in a file is exchanged for temporary keys of a role, at the security token service.
pub fn web_identity_keys(detail: &Value) -> Result<Token, SecretError> {
    let (role, file, region) = (
        detail["role_arn"].as_str().unwrap_or_default(),
        detail["token_file"].as_str().unwrap_or_default(),
        detail["region"].as_str().unwrap_or_default(),
    );
    if !role.starts_with("arn:") || role.len() > 2048 || role.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err(SecretError::Invalid("The role is not an ARN.".into()));
    }
    if !valid_region(region) {
        return Err(SecretError::Invalid("The region is not valid.".into()));
    }
    let token = read_limited(Path::new(file))?.trim().to_string();
    if token.is_empty() {
        return Err(SecretError::Failed("The web identity token file is empty.".into()));
    }
    let sts = match detail["sts_url"].as_str() {
        Some(url) => url.to_string(),
        None => {
            let domain = if region.starts_with("cn-") { "amazonaws.com.cn" } else { "amazonaws.com" };
            format!("https://sts.{region}.{domain}/")
        }
    };
    let form = format!(
        "Action=AssumeRoleWithWebIdentity&Version=2011-06-15&RoleArn={}&RoleSessionName=ranzip&WebIdentityToken={}&DurationSeconds=3600",
        encode(role),
        encode(&token)
    );
    let value = blocking(async move { post_form_json(&sts, form).await })??;
    let creds = &value["AssumeRoleWithWebIdentityResponse"]["AssumeRoleWithWebIdentityResult"]["Credentials"];
    let field = |name: &str| creds[name].as_str().map(str::to_string);
    let (Some(id), Some(secret), Some(session)) =
        (field("AccessKeyId"), field("SecretAccessKey"), field("SessionToken"))
    else {
        return Err(SecretError::Failed("The security token service did not return keys.".into()));
    };
    let lives =
        creds["Expiration"].as_f64().map(|s| lives_until_ms((s * 1000.0) as i64)).unwrap_or(Duration::from_secs(600));
    Ok(keys_token(AwsCredentials { access_key_id: id, secret_access_key: secret, session_token: Some(session) }, lives))
}

/// A region name, as Bedrock's own check.
pub fn valid_region(region: &str) -> bool {
    ranzip_providers::bedrock::valid_region(region)
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            other => format!("%{other:02X}"),
        })
        .collect()
}

fn now_seconds() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

/// How long keys last, a minute short of their end, within sensible bounds.
fn lives_until_ms(expires_ms: i64) -> Duration {
    let seconds = (expires_ms / 1000 - now_seconds()).clamp(60, 3600) as u64;
    Duration::from_secs(seconds.saturating_sub(60).max(30))
}

/// `2026-01-02T03:04:05Z` (or with fractions or `+00:00`) as seconds since the epoch.
fn parse_iso(text: &str) -> Option<i64> {
    use time::OffsetDateTime;
    use time::format_description::well_known::Rfc3339;
    let fixed = text.strip_suffix("UTC").map(|t| format!("{}Z", t.trim())).unwrap_or_else(|| text.to_string());
    OffsetDateTime::parse(&fixed, &Rfc3339).ok().map(|t| t.unix_timestamp())
}

async fn get_json(url: &str, headers: &[(&str, String)]) -> Result<Value, SecretError> {
    let url = endpoint(url, "address").map_err(|e| SecretError::Failed(e.to_string()))?;
    let reach = Reach::of(&url).await;
    let client = reach.client(&url).await.map_err(|e| SecretError::Failed(e.to_string()))?;
    let mut request = client.get(url).header("Accept", "application/json").timeout(Duration::from_secs(30));
    for (name, value) in headers {
        let mut value = reqwest::header::HeaderValue::from_str(value)
            .map_err(|_| SecretError::Failed("A header could not be sent.".into()))?;
        value.set_sensitive(true);
        request = request.header(*name, value);
    }
    answer(request.send().await).await
}

async fn post_form_json(url: &str, form: String) -> Result<Value, SecretError> {
    let url = endpoint(url, "address").map_err(|e| SecretError::Failed(e.to_string()))?;
    let reach = Reach::of(&url).await;
    let client = reach.client(&url).await.map_err(|e| SecretError::Failed(e.to_string()))?;
    let request = client
        .post(url)
        .header("Accept", "application/json")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .timeout(Duration::from_secs(30))
        .body(form);
    answer(request.send().await).await
}

async fn answer(sent: Result<reqwest::Response, reqwest::Error>) -> Result<Value, SecretError> {
    let response = sent.map_err(|e| {
        SecretError::Failed(format!("Could not reach AWS: {}.", ranzip_core::redact_text(&e.without_url().to_string())))
    })?;
    let ok = response.status().is_success();
    let status = response.status().as_u16();
    let text = ranzip_oauth::read_json(response).await.map_err(|e| SecretError::Failed(e.to_string()))?;
    if !ok {
        let message = text["message"]
            .as_str()
            .or(text["Error"]["Message"].as_str())
            .map(ranzip_core::redact_text)
            .unwrap_or_default();
        return Err(SecretError::Failed(format!(
            "AWS refused the request (HTTP {status}){}",
            if message.is_empty() { String::new() } else { format!(": {message}") }
        )));
    }
    Ok(text)
}
