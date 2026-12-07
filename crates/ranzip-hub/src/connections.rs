//! Adding, testing and removing connections: what a person types, checked, and the secret put in the keychain.

use std::sync::Arc;

use ranzip_core::{
    Clock, Connection, ConnectionKind, ConnectionTest, IntegrationStore, NewConnection, Secret, SystemClock,
};
use ranzip_integrations::signin::{self, App, Endpoints, SignInUi};
use ranzip_integrations::{secret_name, test_connection};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;

use crate::{Hub, HubError};

/// What a person gave for a new connection.
#[derive(Clone, Debug)]
pub struct ConnectRequest {
    /// What it connects to.
    pub kind: ConnectionKind,
    /// Its name, used in grants (`db:<name>`) and by the model to pick one.
    pub name: String,
    /// The settings that are not secret, as the kind documents them.
    pub settings: Value,
    /// The token, password or signing key.
    pub secret: Option<Secret>,
}

/// The app a person signs in with: their own, or Ranzip's when it was built with one.
#[derive(Clone, Debug, Default)]
pub struct SignInApp {
    /// The client id; `None` uses Ranzip's.
    pub client_id: Option<String>,
    /// The client secret, for services that need one.
    pub client_secret: Option<Secret>,
}

fn text<'a>(settings: &'a Value, key: &str) -> Option<&'a str> {
    settings[key].as_str().map(str::trim).filter(|s| !s.is_empty())
}

fn need<'a>(settings: &'a Value, key: &str, missing: &'static str) -> Result<&'a str, HubError> {
    text(settings, key).ok_or_else(|| HubError::coded(missing, []))
}

/// Check what a person gave and return the settings to store.
pub fn validate(request: &ConnectRequest) -> Result<Value, HubError> {
    let s = &request.settings;
    let base = |s: &Value, key: &str| -> Result<(), HubError> {
        if let Some(url) = text(s, key) {
            ranzip_integrations::api::validate_base(url)
                .map_err(|e| HubError::new(e.to_string().trim().to_string()))?;
        }
        Ok(())
    };
    let secret_needed = |missing: &'static str| -> Result<(), HubError> {
        if request.secret.is_none() { Err(HubError::coded(missing, [])) } else { Ok(()) }
    };
    let mut out = s.clone();
    // A connection signed in to gets its credential from the sign-in, so none is asked for here.
    let oauth = text(s, "auth") == Some("oauth");
    if oauth && !signin::can_sign_in(request.kind) {
        return Err(HubError::coded("connection.not_signed_in_to", [("kind", request.kind.as_str().to_string())]));
    }
    match request.kind {
        ConnectionKind::Github | ConnectionKind::Gitlab => base(s, "base_url")?,
        ConnectionKind::Jira => {
            need(s, "base_url", "connection.needs_site")?;
            base(s, "base_url")?;
            if !oauth {
                if text(s, "auth") != Some("bearer") {
                    need(s, "email", "connection.needs_email")?;
                }
                secret_needed("connection.needs_api_token")?;
            }
        }
        ConnectionKind::Slack => {
            base(s, "base_url")?;
            secret_needed("connection.needs_bot_token")?;
        }
        ConnectionKind::Discord => {
            base(s, "base_url")?;
            secret_needed("connection.needs_bot_token")?;
        }
        ConnectionKind::Http => {
            let host = need(s, "host", "connection.needs_api_host")?.to_ascii_lowercase();
            ranzip_core::validate_host_pattern(&host).map_err(HubError::new)?;
            if host.contains('*') {
                return Err(HubError::coded("connection.one_host", []));
            }
            out["host"] = json!(host);
            match text(s, "auth").unwrap_or("bearer") {
                "bearer" => {}
                "header" => {
                    let header = text(s, "header").unwrap_or("X-Api-Key");
                    let ok = !header.is_empty()
                        && header.len() <= 64
                        && header.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
                    if !ok || header.eq_ignore_ascii_case("host") || header.eq_ignore_ascii_case("content-length") {
                        return Err(HubError::coded("connection.bad_header", []));
                    }
                }
                "basic" => {
                    need(s, "username", "connection.needs_user_name")?;
                }
                other => {
                    return Err(HubError::coded("connection.bad_auth", [("other", other.to_string())]));
                }
            }
            secret_needed("connection.needs_credential")?;
        }
        ConnectionKind::Webhook => {
            let url = need(s, "url", "connection.needs_webhook_address")?;
            let parsed = url::Url::parse(url).map_err(|_| HubError::coded("connection.bad_webhook_address", []))?;
            if parsed.scheme() != "https" && !parsed.host_str().is_some_and(ranzip_providers::is_loopback) {
                return Err(HubError::coded("connection.webhook_https", []));
            }
            if !parsed.username().is_empty() || parsed.password().is_some() {
                return Err(HubError::coded("connection.webhook_userinfo", []));
            }
            secret_needed("connection.needs_signing_key")?;
        }
        ConnectionKind::Postgres => {
            need(s, "host", "connection.needs_host")?;
            need(s, "database", "connection.needs_database")?;
            need(s, "user", "connection.needs_user")?;
            if let Some(mode) = text(s, "sslmode")
                && !matches!(mode, "verify-full" | "disable")
            {
                return Err(HubError::coded("connection.bad_sslmode", []));
            }
            if let Some(port) = s.get("port").filter(|p| !p.is_null())
                && !port.as_u64().is_some_and(|p| (1..=65535).contains(&p))
            {
                return Err(HubError::coded("connection.bad_port", []));
            }
        }
        ConnectionKind::Sqlite => {
            let path = need(s, "path", "connection.needs_sqlite_path")?;
            let real = std::fs::canonicalize(path)
                .map_err(|_| HubError::coded("connection.no_sqlite_file", [("path", path.to_string())]))?;
            if !real.is_file() {
                return Err(HubError::coded("connection.not_a_file", [("path", path.to_string())]));
            }
            out["path"] = json!(real.to_string_lossy());
        }
    }
    Ok(out)
}

impl Hub {
    /// Sign in to a service and add the connection with what came of it. Nothing is added unless the sign-in succeeds.
    pub async fn sign_in(
        &self,
        mut request: ConnectRequest,
        app: SignInApp,
        ui: &dyn SignInUi,
        cancel: &CancellationToken,
    ) -> Result<Connection, HubError> {
        if request.secret.is_some() {
            return Err(HubError::coded("connection.token_and_sign_in", []));
        }
        request.settings["auth"] = json!("oauth");
        let settings = validate(&request)?;
        if self.store.connection_named(&self.tenant, &request.name).await?.is_some() {
            return Err(HubError::coded("connection.exists", [("name", request.name.clone())]));
        }
        let client_id = app
            .client_id
            .filter(|id| !id.trim().is_empty())
            .or_else(|| signin::builtin_client_id(request.kind).map(str::to_string))
            .ok_or_else(|| {
                HubError::coded("connection.no_builtin_app", [("kind", request.kind.as_str().to_string())])
            })?;
        let endpoints =
            Endpoints::of(request.kind, text(&settings, "base_url")).map_err(|e| HubError::new(e.to_string()))?;
        let app = App { client_id, client_secret: app.client_secret };
        let signed = signin::sign_in(request.kind, &endpoints, &app, text(&settings, "base_url"), ui, cancel)
            .await
            .map_err(|e| HubError::new(e.to_string()))?;
        let connection = self
            .store
            .add_connection(
                &self.tenant,
                NewConnection { kind: request.kind, name: request.name.clone(), settings, has_secret: true },
                SystemClock.now(),
            )
            .await?;
        if let Err(e) = signin::keep(&signin::vault(self.secrets.clone(), connection.id), &signed).await {
            let _ = self.store.remove_connection(&self.tenant, connection.id).await;
            return Err(HubError::new(e.to_string()));
        }
        Ok(connection)
    }

    /// Add a connection and keep its secret. If the secret cannot be kept, nothing is added.
    pub async fn add_connection(&self, request: ConnectRequest) -> Result<Connection, HubError> {
        if text(&request.settings, "auth") == Some("oauth") {
            return Err(HubError::coded("connection.sign_in_by_signing_in", []));
        }
        let settings = validate(&request)?;
        let connection = self
            .store
            .add_connection(
                &self.tenant,
                NewConnection {
                    kind: request.kind,
                    name: request.name.clone(),
                    settings,
                    has_secret: request.secret.is_some(),
                },
                SystemClock.now(),
            )
            .await?;
        if let Some(secret) = request.secret
            && let Err(e) = self.keep(secret_name(connection.id), secret).await
        {
            let _ = self.store.remove_connection(&self.tenant, connection.id).await;
            return Err(e);
        }
        Ok(connection)
    }

    /// One connection by name.
    pub async fn connection(&self, name: &str) -> Result<Connection, HubError> {
        self.store
            .connection_named(&self.tenant, name)
            .await?
            .ok_or_else(|| HubError::coded("connection.none", [("name", name.to_string())]))
    }

    /// Every connection, by name.
    pub async fn connections(&self) -> Result<Vec<Connection>, HubError> {
        Ok(self.store.connections(&self.tenant).await?)
    }

    /// Remove a connection and its secret.
    pub async fn remove_connection(&self, name: &str) -> Result<(), HubError> {
        let connection = self.connection(name).await?;
        if ranzip_integrations::connections::signed_in(&connection) {
            signin::revoke(&signin::vault(self.secrets.clone(), connection.id)).await;
            self.services.signins.forget(connection.id);
        }
        self.store.remove_connection(&self.tenant, connection.id).await?;
        let secrets = self.secrets.clone();
        let key = secret_name(connection.id);
        let _ = tokio::task::spawn_blocking(move || secrets.remove(&key)).await;
        Ok(())
    }

    /// Test a connection and remember the result.
    pub async fn test_connection(&self, name: &str) -> Result<ConnectionTest, HubError> {
        let connection = self.connection(name).await?;
        let checked = test_connection(Arc::clone(&self.services), &connection).await;
        let test = ConnectionTest { at: SystemClock.now(), ok: checked.ok, note: checked.note };
        self.store.record_connection_test(&self.tenant, connection.id, test.clone()).await?;
        Ok(test)
    }
}
