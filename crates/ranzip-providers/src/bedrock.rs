//! The adapter for Amazon Bedrock's Converse API, with streaming (ADR-0077).
//!
//! Requests are signed with AWS Signature Version 4 ([`crate::sigv4`]) when the credential is a set of access keys, or carry a
//! Bedrock API key as a bearer token. The answer is an event stream in AWS's own framing ([`crate::eventstream`]). A model is
//! the id Bedrock uses, such as `anthropic.claude-sonnet-5-5-v1:0`, or the id of an inference profile (`us.anthropic…`).
//!
//! The credential reaches the adapter as one secret: a bearer key as it is, or access keys as compact JSON
//! (`{"access_key_id":…,"secret_access_key":…,"session_token":…}`). Nothing here reads a file or the environment.

use std::sync::Arc;

use async_trait::async_trait;
use ranzip_core::{
    FinishReason, ModelError, ModelErrorKind, ModelGateway, ModelProfile, ModelRequest, ModelResponse, NoSink, Role,
    Secret, TextSink, ToolCallId, ToolCallRequest, Usage,
};
use reqwest::Url;
use serde_json::{Map, Value, json};
use tokio_util::sync::CancellationToken;

use crate::adapter::{Discover, ToolNameMap, resolve_key, simple_name_char};
use crate::catalog::{Catalog, ModelInfo};
use crate::eventstream::{Frame, Reader};
use crate::http::{Header, HttpClient};
use crate::secrets::SecretStore;
use crate::sigv4::{AwsCredentials, amz_date, sign};

/// What can be tuned.
#[derive(Clone, Debug)]
pub struct BedrockOptions {
    /// Most output tokens when the task does not say.
    pub default_max_tokens: u32,
    /// The region requests are signed for.
    pub region: String,
}

impl Default for BedrockOptions {
    fn default() -> Self {
        Self { default_max_tokens: 8_192, region: "us-east-1".into() }
    }
}

/// How a request is authorised.
pub enum Credential {
    /// Access keys: every request is signed.
    Keys(AwsCredentials),
    /// A Bedrock API key: sent as a bearer token.
    Bearer(Secret),
}

impl Credential {
    /// Read the secret an account yields.
    pub fn from_secret(secret: &Secret) -> Result<Self, String> {
        let text = secret.expose();
        if !text.starts_with('{') {
            return Ok(Credential::Bearer(Secret::new(text.to_string())));
        }
        let value: Value = serde_json::from_str(text).map_err(|_| "the AWS credentials are not valid".to_string())?;
        let field = |name: &str| value[name].as_str().filter(|v| !v.is_empty()).map(str::to_string);
        Ok(Credential::Keys(AwsCredentials {
            access_key_id: field("access_key_id").ok_or("the AWS credentials have no access key id")?,
            secret_access_key: field("secret_access_key").ok_or("the AWS credentials have no secret access key")?,
            session_token: field("session_token"),
        }))
    }

    /// The secret that carries access keys.
    pub fn keys_secret(keys: &AwsCredentials) -> Secret {
        let mut value = json!({"access_key_id": keys.access_key_id, "secret_access_key": keys.secret_access_key});
        if let Some(token) = &keys.session_token {
            value["session_token"] = json!(token);
        }
        Secret::new(value.to_string())
    }
}

/// A Bedrock provider instance.
pub struct BedrockGateway {
    name: String,
    http: HttpClient,
    base: Url,
    region: String,
    secrets: Arc<dyn SecretStore>,
    key_name: String,
    catalog: Arc<Catalog>,
    options: BedrockOptions,
}

fn percent_encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// A region name: lowercase letters, digits and hyphens.
pub fn valid_region(region: &str) -> bool {
    (3..=30).contains(&region.len())
        && region.starts_with(|c: char| c.is_ascii_lowercase())
        && region.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-')
}

/// The usual address of the runtime in a region. China's regions have their own domain.
pub fn runtime_address(region: &str) -> String {
    let domain = if region.starts_with("cn-") { "amazonaws.com.cn" } else { "amazonaws.com" };
    format!("https://bedrock-runtime.{region}.{domain}")
}

impl BedrockGateway {
    /// A gateway for the instance called `name`, in `region`, at `base_url`.
    pub fn new(
        name: &str,
        http: HttpClient,
        base_url: &Url,
        secrets: Arc<dyn SecretStore>,
        key_name: &str,
        catalog: Arc<Catalog>,
        options: BedrockOptions,
    ) -> Result<Self, String> {
        if !valid_region(&options.region) {
            return Err(format!("“{}” is not a region name, such as us-east-1.", options.region));
        }
        Ok(Self {
            name: name.into(),
            http,
            base: base_url.clone(),
            region: options.region.clone(),
            secrets,
            key_name: key_name.into(),
            catalog,
            options,
        })
    }

    fn url(&self, path: &str) -> Result<Url, ModelError> {
        Url::parse(&format!("{}{path}", self.base.as_str().trim_end_matches('/')))
            .map_err(|e| ModelError::provider(ModelErrorKind::Invalid, format!("{}: {e}", self.name)))
    }

    /// The headers that authorise one request.
    async fn headers(
        &self,
        method: &str,
        url: &Url,
        body: &[u8],
        service: &str,
    ) -> Result<Vec<(&'static str, Secret)>, ModelError> {
        let secret = resolve_key(&self.secrets, &self.name, &self.key_name).await?;
        match Credential::from_secret(&secret)
            .map_err(|e| ModelError::provider(ModelErrorKind::Auth, format!("{}: {e}.", self.name)))?
        {
            Credential::Bearer(key) => Ok(vec![("authorization", Secret::new(format!("Bearer {}", key.expose())))]),
            Credential::Keys(keys) => {
                let host = match url.port() {
                    Some(port) => format!("{}:{port}", url.host_str().unwrap_or_default()),
                    None => url.host_str().unwrap_or_default().to_string(),
                };
                let query: Vec<(String, String)> =
                    url.query_pairs().map(|(k, v)| (k.into_owned(), v.into_owned())).collect();
                let now = std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .map(|d| d.as_secs() as i64)
                    .unwrap_or(0);
                let signed =
                    sign(&keys, method, &host, url.path(), &query, body, &self.region, service, &amz_date(now));
                let mut headers = vec![
                    ("authorization", Secret::new(signed.authorization)),
                    ("x-amz-date", Secret::new(signed.amz_date)),
                ];
                if let Some(token) = signed.security_token {
                    headers.push(("x-amz-security-token", Secret::new(token)));
                }
                Ok(headers)
            }
        }
    }
}

fn wire_id(id: &str) -> String {
    let cleaned: String =
        id.chars().map(|c| if c.is_ascii_alphanumeric() || c == '_' || c == '-' { c } else { '_' }).collect();
    cleaned.chars().take(64).collect()
}

/// An image as Converse takes it: its format and the bytes in base64.
fn image_block(wire: &crate::images::Wire) -> Value {
    let format = wire.mime.strip_prefix("image/").unwrap_or("png");
    json!({"image": {"format": format, "source": {"bytes": wire.base64}}})
}

/// Build the request body. Pure, so it can be tested without a server.
pub fn build_request(
    request: &ModelRequest,
    options: &BedrockOptions,
    max_output: Option<u64>,
) -> (Value, ToolNameMap) {
    let names = ToolNameMap::new(&request.tools, simple_name_char);
    let mut system: Vec<Value> = Vec::new();
    let mut messages: Vec<(String, Vec<Value>)> = Vec::new();
    let mut ids: std::collections::HashMap<ToolCallId, String> = std::collections::HashMap::new();
    let mut push = |role: &str, blocks: Vec<Value>| {
        if blocks.is_empty() {
            return;
        }
        // Bedrock wants the roles to alternate: neighbours of one role become one message.
        match messages.last_mut() {
            Some((last, content)) if last == role => content.extend(blocks),
            _ => messages.push((role.to_string(), blocks)),
        }
    };
    for message in &request.messages {
        match message.role {
            Role::System => {
                if !message.content.trim().is_empty() {
                    system.push(json!({"text": message.content}));
                }
            }
            Role::User => {
                let (ready, notes) = crate::images::wire(request, message);
                let text = crate::images::text_with(message, &notes);
                let mut blocks: Vec<Value> = ready.iter().map(|(_, wire)| image_block(wire)).collect();
                if !text.trim().is_empty() {
                    blocks.push(json!({"text": text}));
                }
                push("user", blocks);
            }
            Role::Assistant => {
                let mut blocks = Vec::new();
                if !message.content.trim().is_empty() {
                    blocks.push(json!({"text": message.content}));
                }
                for call in &message.tool_calls {
                    let id = wire_id(&call.provider_id.clone().unwrap_or_else(|| call.id.0.clone()));
                    ids.insert(call.id.clone(), id.clone());
                    let input = if call.arguments.is_object() { call.arguments.clone() } else { json!({}) };
                    blocks.push(json!({"toolUse": {"toolUseId": id, "name": names.wire(&call.tool, simple_name_char), "input": input}}));
                }
                push("assistant", blocks);
            }
            Role::Tool => {
                let id = message
                    .tool_call_id
                    .as_ref()
                    .map(|i| ids.get(i).cloned().unwrap_or_else(|| wire_id(&i.0)))
                    .unwrap_or_default();
                let (ready, notes) = crate::images::wire(request, message);
                let shown = crate::images::text_with(message, &notes);
                let text = if shown.trim().is_empty() { "(no output)".to_string() } else { shown };
                let mut content = vec![json!({"text": text})];
                content.extend(ready.iter().map(|(_, wire)| image_block(wire)));
                push("user", vec![json!({"toolResult": {"toolUseId": id, "content": content}})]);
            }
        }
    }
    if let Some(schema) = &request.response_schema {
        system.push(json!({"text": crate::adapter::schema_instruction(schema)}));
    }
    let ceiling = max_output.unwrap_or(u64::from(options.default_max_tokens));
    let max_tokens =
        u64::from(request.params.max_output_tokens.unwrap_or(options.default_max_tokens)).min(ceiling).max(1);
    let mut body = Map::new();
    body.insert(
        "messages".into(),
        Value::Array(messages.into_iter().map(|(role, content)| json!({"role": role, "content": content})).collect()),
    );
    if !system.is_empty() {
        body.insert("system".into(), Value::Array(system));
    }
    body.insert("inferenceConfig".into(), json!({"maxTokens": max_tokens}));
    if !request.tools.is_empty() {
        let tools: Vec<Value> = request
            .tools
            .iter()
            .map(|t| json!({"toolSpec": {"name": names.wire(&t.id, simple_name_char), "description": t.description, "inputSchema": {"json": t.input_schema}}}))
            .collect();
        body.insert("toolConfig".into(), json!({"tools": tools}));
    }
    // What a variant adds goes where Converse takes model-specific fields; the top level of this API is fixed.
    if let Some(tuning) = &request.tuning {
        let mut extra = Map::new();
        if let Some(budget) = tuning.thinking_budget
            && request.model.contains("anthropic")
        {
            extra.insert("thinking".into(), json!({"type": "enabled", "budget_tokens": budget}));
        }
        for (field, value) in &tuning.body {
            extra.insert(field.clone(), value.clone());
        }
        if !extra.is_empty() {
            body.insert("additionalModelRequestFields".into(), Value::Object(extra));
        }
    }
    (Value::Object(body), names)
}

#[derive(Default)]
struct PartialCall {
    id: String,
    name: String,
    input: String,
}

/// Builds a response out of the stream's events.
pub struct Aggregator {
    sink: Arc<dyn TextSink>,
    text: String,
    reasoning: String,
    calls: std::collections::BTreeMap<u64, PartialCall>,
    stop: Option<String>,
    usage: Option<Value>,
}

impl Aggregator {
    /// A new aggregator that passes text on as it arrives.
    pub fn new(sink: Arc<dyn TextSink>) -> Self {
        Self { sink, text: String::new(), reasoning: String::new(), calls: Default::default(), stop: None, usage: None }
    }

    /// Take one frame.
    pub fn on_frame(&mut self, provider: &str, frame: &Frame) -> Result<(), ModelError> {
        let payload: Value = serde_json::from_slice(&frame.payload).map_err(|_| {
            ModelError::provider(
                ModelErrorKind::Unavailable,
                format!("{provider}: a message of the stream was not JSON."),
            )
        })?;
        if frame.header(":message-type") == Some("exception") {
            let kind = frame.header(":exception-type").unwrap_or("exception");
            let name = match kind {
                "throttlingException" => "rate_limit_error",
                "validationException" => "invalid_request_error",
                "accessDeniedException" | "unrecognizedClientException" => "authentication_error",
                _ => "api_error",
            };
            return Err(crate::http::classify_stream_error(
                provider,
                &json!({"type": name, "message": payload["message"].as_str().unwrap_or(kind)}),
            ));
        }
        let index = payload["contentBlockIndex"].as_u64().unwrap_or(0);
        match frame.header(":event-type").unwrap_or_default() {
            "contentBlockStart" => {
                let tool = &payload["start"]["toolUse"];
                if let (Some(id), Some(name)) = (tool["toolUseId"].as_str(), tool["name"].as_str()) {
                    self.calls.insert(index, PartialCall { id: id.into(), name: name.into(), input: String::new() });
                }
            }
            "contentBlockDelta" => {
                let delta = &payload["delta"];
                if let Some(text) = delta["text"].as_str() {
                    self.text.push_str(text);
                    if !text.is_empty() {
                        self.sink.text(text);
                    }
                }
                if let Some(piece) = delta["toolUse"]["input"].as_str() {
                    self.calls.entry(index).or_default().input.push_str(piece);
                }
                if let Some(thought) = delta["reasoningContent"]["text"].as_str() {
                    self.reasoning.push_str(thought);
                    if !thought.is_empty() {
                        self.sink.reasoning(thought);
                    }
                }
            }
            "messageStop" => self.stop = payload["stopReason"].as_str().map(str::to_string),
            "metadata" => self.usage = Some(payload["usage"].clone()),
            _ => {}
        }
        Ok(())
    }

    /// The finished response.
    pub fn finish(
        self,
        provider: &str,
        requested_model: &str,
        names: &ToolNameMap,
    ) -> Result<ModelResponse, ModelError> {
        let Some(stop) = self.stop else {
            return Err(ModelError::provider(
                ModelErrorKind::Unavailable,
                format!("{provider}: the response ended before it was complete."),
            ));
        };
        if matches!(stop.as_str(), "guardrail_intervened" | "content_filtered") {
            return Err(ModelError::provider(
                ModelErrorKind::Refused,
                format!("{provider}: a guardrail declined to answer."),
            ));
        }
        let calls: Vec<ToolCallRequest> = self
            .calls
            .into_values()
            .filter(|c| !c.name.is_empty())
            .map(|c| ToolCallRequest {
                id: ToolCallId(String::new()),
                provider_id: Some(c.id),
                tool: names.original(&c.name),
                arguments: if c.input.trim().is_empty() {
                    json!({})
                } else {
                    serde_json::from_str(&c.input).unwrap_or_else(|_| Value::String(c.input.clone()))
                },
            })
            .collect();
        let finish = match stop.as_str() {
            "max_tokens" | "model_context_window_exceeded" => FinishReason::Length,
            _ if !calls.is_empty() => FinishReason::ToolCalls,
            _ => FinishReason::Stop,
        };
        let usage = match &self.usage {
            Some(u) => Usage {
                input_tokens: u["inputTokens"].as_u64().unwrap_or(0),
                output_tokens: u["outputTokens"].as_u64().unwrap_or(0),
                cache_read_tokens: u["cacheReadInputTokens"].as_u64().unwrap_or(0),
                cache_write_tokens: u["cacheWriteInputTokens"].as_u64().unwrap_or(0),
                model_calls: 1,
                ..Usage::default()
            },
            None => Usage { model_calls: 1, ..Usage::default() },
        };
        let mut response = ModelResponse::new(requested_model, self.text, calls, usage, finish);
        response.reasoning = Some(self.reasoning).filter(|r| !r.is_empty());
        Ok(response)
    }
}

#[async_trait]
impl ModelGateway for BedrockGateway {
    async fn generate(&self, request: ModelRequest, cancel: CancellationToken) -> Result<ModelResponse, ModelError> {
        self.generate_live(request, cancel, Arc::new(NoSink)).await
    }

    async fn generate_live(
        &self,
        request: ModelRequest,
        cancel: CancellationToken,
        sink: Arc<dyn TextSink>,
    ) -> Result<ModelResponse, ModelError> {
        let max_output = self.catalog.get(&self.name, &request.model).map(|m| m.max_output);
        let (body, names) = build_request(&request, &self.options, max_output);
        let bytes = serde_json::to_vec(&body)
            .map_err(|e| ModelError::provider(ModelErrorKind::Invalid, format!("{}: {e}", self.name)))?;
        let url = self.url(&format!("/model/{}/converse-stream", percent_encode(&request.model)))?;
        let secrets = self.headers("POST", &url, &bytes, "bedrock").await?;
        let headers: Vec<(&str, Header)> = secrets.iter().map(|(name, value)| (*name, Header::Secret(value))).collect();
        let response = self.http.post_bytes(&url, &headers, "application/json", bytes, &cancel).await?;
        let config = self.http.config();
        let mut reader = Reader::new(response, &self.name, config.stream_idle_timeout, config.max_stream_bytes);
        let mut aggregator = Aggregator::new(sink);
        while let Some(frame) = reader.next(&cancel).await? {
            aggregator.on_frame(&self.name, &frame)?;
        }
        let mut result = aggregator.finish(&self.name, &request.model, &names)?;
        result.provider = Some(self.name.clone());
        result.usage.cost_micros = self.catalog.cost_micros(&self.name, &request.model, &result.usage).unwrap_or(0);
        Ok(result)
    }

    fn describe(&self, model: &str) -> Option<ModelProfile> {
        self.catalog.get(&self.name, model).map(|m| m.profile())
    }
}

/// The part of a profile id that names the model: `us.anthropic.claude…` is `anthropic.claude…`.
fn underlying(id: &str) -> &str {
    for prefix in ["us.", "eu.", "apac.", "global.", "us-gov.", "jp.", "au.", "ca."] {
        if let Some(rest) = id.strip_prefix(prefix) {
            return rest;
        }
    }
    id
}

/// Read the foundation models and inference profiles a region lists.
pub fn parse_models(provider: &str, models: &Value, profiles: &Value, catalog: &Catalog) -> Vec<ModelInfo> {
    let mut out = Vec::new();
    let mut push = |id: &str, name: &str, vision: bool| {
        let known = catalog.get(provider, id).or_else(|| catalog.get(provider, underlying(id)));
        out.push(match known {
            Some(info) => {
                ModelInfo { id: id.to_string(), display_name: name.to_string(), assumed: false, ..info.clone() }
            }
            None => ModelInfo {
                provider: provider.to_string(),
                id: id.to_string(),
                display_name: name.to_string(),
                context_window: 128_000,
                max_output: 8_192,
                tools: true,
                vision,
                tier: 3,
                assumed: true,
                ..ModelInfo::default()
            },
        });
    };
    for model in models["modelSummaries"].as_array().into_iter().flatten() {
        let has = |field: &str, wanted: &str| model[field].as_array().is_some_and(|a| a.iter().any(|v| v == wanted));
        let on_demand = has("inferenceTypesSupported", "ON_DEMAND");
        if has("outputModalities", "TEXT")
            && model["responseStreamingSupported"].as_bool().unwrap_or(false)
            && on_demand
            && let Some(id) = model["modelId"].as_str()
        {
            push(id, model["modelName"].as_str().unwrap_or(id), has("inputModalities", "IMAGE"));
        }
    }
    for profile in profiles["inferenceProfileSummaries"].as_array().into_iter().flatten() {
        if profile["status"].as_str().is_some_and(|s| s != "ACTIVE") {
            continue;
        }
        if let Some(id) = profile["inferenceProfileId"].as_str() {
            push(id, profile["inferenceProfileName"].as_str().unwrap_or(id), false);
        }
    }
    out
}

#[async_trait]
impl Discover for BedrockGateway {
    async fn discover(&self, cancel: &CancellationToken) -> Result<Vec<ModelInfo>, ModelError> {
        // The control plane lives beside the runtime: `bedrock-runtime.<region>…` is answered by `bedrock.<region>…`.
        let host = self.base.host_str().unwrap_or_default();
        let Some(rest) = host.strip_prefix("bedrock-runtime.") else {
            return Err(ModelError::provider(
                ModelErrorKind::Invalid,
                format!(
                    "{}: the models of an endpoint on a private address cannot be listed; add the models you use to providers.toml.",
                    self.name
                ),
            ));
        };
        let mut control = self.base.clone();
        control
            .set_host(Some(&format!("bedrock.{rest}")))
            .map_err(|e| ModelError::provider(ModelErrorKind::Invalid, format!("{}: {e}", self.name)))?;
        let fetch = |path: &str, query: Option<&str>| {
            let mut url = control.clone();
            url.set_path(path);
            url.set_query(query);
            url
        };
        let models_url = fetch("/foundation-models", Some("byOutputModality=TEXT"));
        let profiles_url = fetch("/inference-profiles", Some("maxResults=1000"));
        let mut lists = Vec::new();
        for url in [models_url, profiles_url] {
            let secrets = self.headers("GET", &url, b"", "bedrock").await?;
            let headers: Vec<(&str, Header)> = secrets.iter().map(|(n, v)| (*n, Header::Secret(v))).collect();
            // Profiles are optional: a person may not be allowed to list them.
            match self.http.get_json(&url, &headers, cancel).await {
                Ok(value) => lists.push(value),
                Err(error) if lists.is_empty() => return Err(error),
                Err(_) => lists.push(Value::Null),
            }
        }
        Ok(parse_models(&self.name, &lists[0], &lists[1], &self.catalog))
    }
}
