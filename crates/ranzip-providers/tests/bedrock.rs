//! Amazon Bedrock: credentials, the shape of a Converse request, the event stream, and the refusals around them.

use std::sync::Arc;

use ranzip_core::{
    ExecutionId, FinishReason, Message, ModelErrorKind, ModelGateway, ModelRequest, Secret, ToolCallId,
    ToolCallRequest, ToolDefinition, Tuning,
};
use ranzip_providers::bedrock::{BedrockOptions, Credential, build_request, parse_models};
use ranzip_providers::eventstream::encode;
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::sigv4::AwsCredentials;
use ranzip_providers::{Catalog, ProvidersConfig, build_router};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, header_exists, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const MODEL: &str = "anthropic.claude-sonnet-5-5-v1:0";
const ENCODED: &str = "/model/anthropic.claude-sonnet-5-5-v1%3A0/converse-stream";

fn event(kind: &str, payload: Value) -> Vec<u8> {
    encode(
        &[(":message-type", "event"), (":event-type", kind), (":content-type", "application/json")],
        payload.to_string().as_bytes(),
    )
}

fn exception(kind: &str, message: &str) -> Vec<u8> {
    encode(
        &[(":message-type", "exception"), (":exception-type", kind), (":content-type", "application/json")],
        json!({"message": message}).to_string().as_bytes(),
    )
}

fn stream(frames: Vec<Vec<u8>>) -> ResponseTemplate {
    ResponseTemplate::new(200).set_body_raw(frames.concat(), "application/vnd.amazon.eventstream")
}

fn text_frames() -> Vec<Vec<u8>> {
    vec![
        event("messageStart", json!({"role": "assistant"})),
        event("contentBlockDelta", json!({"contentBlockIndex": 0, "delta": {"text": "Hel"}})),
        event("contentBlockDelta", json!({"contentBlockIndex": 0, "delta": {"text": "lo"}})),
        event("contentBlockStop", json!({"contentBlockIndex": 0})),
        event("messageStop", json!({"stopReason": "end_turn"})),
        event(
            "metadata",
            json!({"usage": {"inputTokens": 12, "outputTokens": 3, "totalTokens": 15, "cacheReadInputTokens": 4}, "metrics": {"latencyMs": 9}}),
        ),
    ]
}

fn keys_secret() -> Secret {
    Credential::keys_secret(&AwsCredentials {
        access_key_id: "AKIDEXAMPLE".into(),
        secret_access_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
        session_token: Some("SESSION-TOKEN-123".into()),
    })
}

fn router(server: &MockServer, secret: Secret) -> ranzip_providers::Router {
    let store = MemoryStore::new();
    store.set("bedrock", &secret).unwrap();
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"bedrock\"\nkind = \"bedrock\"\nregion = \"us-east-1\"\nbase_url = \"{}\"\n\
[[model]]\nprovider = \"bedrock\"\nid = \"{MODEL}\"\ncontext_window = 200000\nmax_output = 8192\ntools = true\n\
[model.price]\ninput = 3.0\noutput = 15.0\n",
        server.uri()
    ))
    .unwrap();
    build_router(&config, Arc::new(store), None, false).unwrap()
}

fn request() -> ModelRequest {
    ModelRequest {
        model: format!("bedrock/{MODEL}"),
        execution_id: ExecutionId::new(),
        messages: vec![Message::system("Be brief."), Message::user("hi")],
        ..ModelRequest::default()
    }
}

#[test]
fn the_region_is_required_for_bedrock_and_for_nothing_else() {
    assert!(
        ProvidersConfig::parse("[[provider]]\nname = \"b\"\nkind = \"bedrock\"\n")
            .unwrap_err()
            .contains("needs its region")
    );
    for bad in ["US-EAST-1", "us east 1", "x", "us-east-1/../x", "a".repeat(40).as_str()] {
        let text = format!("[[provider]]\nname = \"b\"\nkind = \"bedrock\"\nregion = \"{bad}\"\n");
        assert!(ProvidersConfig::parse(&text).unwrap_err().contains("not a region name"), "{bad:?}");
    }
    let other = "[[provider]]\nname = \"o\"\nkind = \"openai-chat\"\nbase_url = \"https://x.example/v1\"\nregion = \"us-east-1\"\n";
    assert!(ProvidersConfig::parse(other).unwrap_err().contains("only for Bedrock"));
    ProvidersConfig::parse("[[provider]]\nname = \"b\"\nkind = \"bedrock\"\nregion = \"eu-west-1\"\n")
        .expect("a region is enough");
}

#[test]
fn credentials_that_are_not_valid_are_refused_and_a_plain_key_is_a_bearer_key() {
    for bad in [
        r#"{"access_key_id":"AKID"}"#,
        r#"{"secret_access_key":"x"}"#,
        r#"{"access_key_id":"","secret_access_key":"x"}"#,
        "{not json",
    ] {
        assert!(Credential::from_secret(&Secret::new(bad)).is_err(), "{bad}");
    }
    assert!(matches!(Credential::from_secret(&Secret::new("bedrock-api-key-abc")), Ok(Credential::Bearer(_))));
    assert!(matches!(Credential::from_secret(&keys_secret()), Ok(Credential::Keys(_))));
}

#[test]
fn a_request_alternates_roles_puts_tool_results_in_user_turns_and_cleans_tool_ids() {
    let assistant = Message::assistant(
        "let me check",
        vec![ToolCallRequest {
            id: ToolCallId("call:1".into()),
            provider_id: Some("tooluse_a.b/c".into()),
            tool: "math.evaluate".into(),
            arguments: json!({"expression": "1+1"}),
        }],
    );
    let tool = Message::tool_result(ToolCallId("call:1".into()), "2", false);
    let request = ModelRequest {
        model: MODEL.into(),
        messages: vec![
            Message::system("Be brief."),
            Message::user("one"),
            Message::user("two"),
            assistant,
            tool,
            Message::user("thanks"),
        ],
        tools: vec![ToolDefinition {
            id: "math.evaluate".into(),
            description: "calc".into(),
            input_schema: json!({"type": "object"}),
        }],
        ..ModelRequest::default()
    };
    let (body, names) = build_request(&request, &BedrockOptions::default(), Some(4096));
    let roles: Vec<&str> = body["messages"].as_array().unwrap().iter().map(|m| m["role"].as_str().unwrap()).collect();
    assert_eq!(roles, ["user", "assistant", "user"], "neighbours of one role are one message");
    assert_eq!(body["messages"][0]["content"].as_array().unwrap().len(), 2);
    let use_block = &body["messages"][1]["content"][1]["toolUse"];
    assert_eq!(use_block["toolUseId"], "tooluse_a_b_c", "characters Bedrock does not take become _");
    assert_eq!(use_block["name"], names.wire("math.evaluate", |c| c.is_ascii_alphanumeric() || c == '_' || c == '-'));
    assert_eq!(body["messages"][2]["content"][0]["toolResult"]["toolUseId"], "tooluse_a_b_c");
    assert_eq!(body["messages"][2]["content"][1]["text"], "thanks");
    assert_eq!(body["system"][0]["text"], "Be brief.");
    assert_eq!(body["inferenceConfig"]["maxTokens"], 4096);
    assert!(body["toolConfig"]["tools"][0]["toolSpec"]["inputSchema"]["json"].is_object());
}

#[test]
fn what_a_variant_adds_goes_into_the_model_specific_fields_and_only_anthropic_gets_a_budget() {
    let mut anthropic =
        ModelRequest { model: MODEL.into(), messages: vec![Message::user("x")], ..ModelRequest::default() };
    anthropic.tuning =
        Some(Tuning { thinking_budget: Some(2000), body: serde_json::from_value(json!({"top_k": 5})).unwrap() });
    let (body, _) = build_request(&anthropic, &BedrockOptions::default(), None);
    assert_eq!(body["additionalModelRequestFields"]["thinking"], json!({"type": "enabled", "budget_tokens": 2000}));
    assert_eq!(body["additionalModelRequestFields"]["top_k"], 5);
    assert!(body.get("thinking").is_none() && body.get("top_k").is_none(), "the top level of Converse is fixed");
    let mut other = anthropic.clone();
    other.model = "amazon.nova-pro-v1:0".into();
    let (body, _) = build_request(&other, &BedrockOptions::default(), None);
    assert!(body["additionalModelRequestFields"].get("thinking").is_none());
}

#[tokio::test]
async fn access_keys_sign_the_request_and_the_answer_is_read_from_the_event_stream() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(ENCODED))
        .and(header_exists("x-amz-date"))
        .and(header("x-amz-security-token", "SESSION-TOKEN-123"))
        .respond_with(stream(text_frames()))
        .mount(&server)
        .await;
    let response = router(&server, keys_secret()).generate(request(), CancellationToken::new()).await.unwrap();
    assert_eq!(response.text, "Hello");
    assert_eq!(response.finish, FinishReason::Stop);
    assert_eq!(
        (response.usage.input_tokens, response.usage.output_tokens, response.usage.cache_read_tokens),
        (12, 3, 4)
    );
    assert!(response.usage.cost_micros > 0, "the price of the model in the file is applied");
    let seen = &server.received_requests().await.unwrap()[0];
    let authorization = seen.headers.get("authorization").unwrap().to_str().unwrap().to_string();
    assert!(authorization.starts_with("AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/"), "{authorization}");
    assert!(authorization.contains("/us-east-1/bedrock/aws4_request"), "{authorization}");
    assert!(authorization.contains("SignedHeaders=host;x-amz-date;x-amz-security-token"), "{authorization}");
    assert!(!authorization.contains("wJalrXUtnFEMI"), "the secret key is not in the header");
    let body: Value = serde_json::from_slice(&seen.body).unwrap();
    assert_eq!(body["messages"][0]["content"][0]["text"], "hi");
}

#[tokio::test]
async fn a_bedrock_api_key_is_sent_as_a_bearer_token_without_signing() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(ENCODED))
        .and(header("authorization", "Bearer bedrock-api-key-abc"))
        .respond_with(stream(text_frames()))
        .mount(&server)
        .await;
    router(&server, Secret::new("bedrock-api-key-abc")).generate(request(), CancellationToken::new()).await.unwrap();
    assert!(server.received_requests().await.unwrap()[0].headers.get("x-amz-date").is_none());
}

#[tokio::test]
async fn a_tool_call_is_assembled_from_pieces_of_its_input() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path(ENCODED))
        .respond_with(stream(vec![
            event(
                "contentBlockStart",
                json!({"contentBlockIndex": 1, "start": {"toolUse": {"toolUseId": "tu_1", "name": "math_evaluate"}}}),
            ),
            event("contentBlockDelta", json!({"contentBlockIndex": 1, "delta": {"toolUse": {"input": "{\"expres"}}})),
            event(
                "contentBlockDelta",
                json!({"contentBlockIndex": 1, "delta": {"toolUse": {"input": "sion\":\"2+2\"}"}}}),
            ),
            event("messageStop", json!({"stopReason": "tool_use"})),
            event("metadata", json!({"usage": {"inputTokens": 1, "outputTokens": 1}})),
        ]))
        .mount(&server)
        .await;
    let mut asked = request();
    asked.tools = vec![ToolDefinition {
        id: "math.evaluate".into(),
        description: "calc".into(),
        input_schema: json!({"type": "object"}),
    }];
    let response = router(&server, keys_secret()).generate(asked, CancellationToken::new()).await.unwrap();
    assert_eq!(response.finish, FinishReason::ToolCalls);
    assert_eq!(response.tool_calls[0].tool, "math.evaluate");
    assert_eq!(response.tool_calls[0].arguments, json!({"expression": "2+2"}));
    assert_eq!(response.tool_calls[0].provider_id.as_deref(), Some("tu_1"));
}

#[tokio::test]
async fn exceptions_in_the_stream_truncation_and_damage_become_errors_with_the_right_kind() {
    let cases: Vec<(Vec<Vec<u8>>, ModelErrorKind, &str)> = vec![
        (vec![exception("throttlingException", "Too many requests")], ModelErrorKind::RateLimited, "Too many requests"),
        (
            vec![exception("validationException", "input is too long for the context window")],
            ModelErrorKind::ContextTooLong,
            "too long",
        ),
        (vec![exception("modelStreamErrorException", "boom")], ModelErrorKind::Unavailable, "boom"),
        (
            vec![event("messageStart", json!({"role": "assistant"}))],
            ModelErrorKind::Unavailable,
            "ended before it was complete",
        ),
        (
            vec![event("messageStop", json!({"stopReason": "guardrail_intervened"}))],
            ModelErrorKind::Refused,
            "guardrail",
        ),
    ];
    for (frames, kind, text) in cases {
        let server = MockServer::start().await;
        Mock::given(method("POST")).respond_with(stream(frames)).mount(&server).await;
        let error = router(&server, keys_secret()).generate(request(), CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.kind(), kind, "{error}");
        assert!(error.to_string().contains(text), "{error}");
    }
    // A flipped bit, and a stream cut in the middle of a message.
    let mut damaged = event("messageStart", json!({"role": "assistant"}));
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    let cut = text_frames().concat();
    for body in [damaged, cut[..cut.len() - 7].to_vec()] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(200).set_body_raw(body, "application/vnd.amazon.eventstream"))
            .mount(&server)
            .await;
        let error = router(&server, keys_secret()).generate(request(), CancellationToken::new()).await.unwrap_err();
        assert_eq!(error.kind(), ModelErrorKind::Unavailable, "{error}");
    }
}

#[tokio::test]
async fn a_refused_call_is_an_auth_error_and_no_credential_is_in_its_text() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(403)
                .set_body_json(json!({"message": "The security token included in the request is invalid."})),
        )
        .mount(&server)
        .await;
    let error = router(&server, keys_secret()).generate(request(), CancellationToken::new()).await.unwrap_err();
    assert_eq!(error.kind(), ModelErrorKind::Auth);
    let text = error.to_string();
    assert!(!text.contains("wJalrXUtnFEMI") && !text.contains("SESSION-TOKEN-123"), "{text}");
}

#[test]
fn the_models_a_region_lists_are_text_models_with_streaming_plus_the_active_profiles() {
    let models = json!({"modelSummaries": [
        {"modelId": "anthropic.claude-sonnet-5-5-v1:0", "modelName": "Claude Sonnet 5.5", "inputModalities": ["TEXT", "IMAGE"], "outputModalities": ["TEXT"], "responseStreamingSupported": true, "inferenceTypesSupported": ["ON_DEMAND"]},
        {"modelId": "amazon.titan-embed-text-v2:0", "outputModalities": ["EMBEDDING"], "responseStreamingSupported": false, "inferenceTypesSupported": ["ON_DEMAND"]},
        {"modelId": "needs.profile-v1:0", "outputModalities": ["TEXT"], "responseStreamingSupported": true, "inferenceTypesSupported": ["INFERENCE_PROFILE"]},
        {"modelId": "no.stream-v1:0", "outputModalities": ["TEXT"], "responseStreamingSupported": false, "inferenceTypesSupported": ["ON_DEMAND"]}
    ]});
    let profiles = json!({"inferenceProfileSummaries": [
        {"inferenceProfileId": "us.anthropic.claude-sonnet-5-5-v1:0", "inferenceProfileName": "US Claude Sonnet 5.5", "status": "ACTIVE"},
        {"inferenceProfileId": "eu.old-v1:0", "status": "INACTIVE"}
    ]});
    let mut catalog = Catalog::empty();
    catalog
        .insert(ranzip_providers::ModelInfo {
            provider: "bedrock".into(),
            id: "anthropic.claude-sonnet-5-5-v1:0".into(),
            context_window: 1_000_000,
            max_output: 64_000,
            tools: true,
            vision: true,
            ..ranzip_providers::ModelInfo::default()
        })
        .unwrap();
    let found = parse_models("bedrock", &models, &profiles, &catalog);
    let ids: Vec<&str> = found.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["anthropic.claude-sonnet-5-5-v1:0", "us.anthropic.claude-sonnet-5-5-v1:0"]);
    assert_eq!(found[0].context_window, 1_000_000);
    assert_eq!(found[1].context_window, 1_000_000, "a profile has the numbers of the model behind it");
    assert!(found.iter().all(|m| !m.assumed));
}
