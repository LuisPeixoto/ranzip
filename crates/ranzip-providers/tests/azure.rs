//! Azure OpenAI: a key goes in `api-key`, an Entra token in `Authorization`, and a model is a deployment.

use std::sync::Arc;

use ranzip_core::{ExecutionId, Message, ModelGateway, ModelRequest, Secret};
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{ProvidersConfig, build_router};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

const JWT: &str = "eyJhbGciOiJSUzI1NiJ9.eyJhdWQiOiJ4In0.c2lnbmF0dXJl";

fn answer() -> ResponseTemplate {
    let body = "data: {\"id\":\"1\",\"model\":\"d\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\n\
data: {\"id\":\"1\",\"model\":\"d\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\n\
data: [DONE]\n\n";
    ResponseTemplate::new(200).set_body_raw(body, "text/event-stream")
}

fn router(server: &MockServer, credential: &str) -> ranzip_providers::Router {
    let store = MemoryStore::new();
    store.set("az", &Secret::new(credential)).unwrap();
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"az\"\nkind = \"azure\"\nbase_url = \"{}/openai/v1\"\n\
[[model]]\nprovider = \"az\"\nid = \"my-deployment\"\ncontext_window = 128000\nmax_output = 16000\ntools = true\n",
        server.uri()
    ))
    .unwrap();
    build_router(&config, Arc::new(store), None, false).unwrap()
}

fn request() -> ModelRequest {
    ModelRequest {
        model: "az/my-deployment".into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hi")],
        ..ModelRequest::default()
    }
}

#[test]
fn an_azure_provider_must_say_where_its_resource_is() {
    let error = ProvidersConfig::parse("[[provider]]\nname = \"az\"\nkind = \"azure\"\n").unwrap_err();
    assert!(error.contains("needs its address"), "{error}");
}

#[tokio::test]
async fn a_key_is_sent_as_api_key_and_never_as_a_bearer_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/openai/v1/chat/completions"))
        .and(header("api-key", "plain-key-0123456789"))
        .respond_with(answer())
        .mount(&server)
        .await;
    router(&server, "plain-key-0123456789").generate(request(), CancellationToken::new()).await.unwrap();
    let seen = &server.received_requests().await.unwrap()[0];
    assert!(seen.headers.get("authorization").is_none(), "a key is not sent as a bearer token");
}

#[tokio::test]
async fn an_entra_token_is_sent_as_a_bearer_token_and_never_as_api_key() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/openai/v1/chat/completions"))
        .and(header("authorization", format!("Bearer {JWT}").as_str()))
        .respond_with(answer())
        .mount(&server)
        .await;
    router(&server, JWT).generate(request(), CancellationToken::new()).await.unwrap();
    assert!(server.received_requests().await.unwrap()[0].headers.get("api-key").is_none());
}

#[tokio::test]
async fn the_models_are_the_deployments_that_succeeded() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/openai/deployments"))
        .and(query_param("api-version", "2023-03-15-preview"))
        .and(header("api-key", "plain-key-0123456789"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
            {"id": "prod-chat", "model": "gpt-4o", "status": "succeeded"},
            {"id": "broken", "model": "gpt-4o", "status": "failed"},
            {"id": "my-deployment", "model": "gpt-5", "status": "succeeded"}
        ]})))
        .mount(&server)
        .await;
    let router = router(&server, "plain-key-0123456789");
    let models =
        router.provider("az").unwrap().discover.as_ref().unwrap().discover(&CancellationToken::new()).await.unwrap();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["prod-chat", "my-deployment"], "a deployment that failed is not offered");
    assert!(models[0].display_name.contains("gpt-4o"));
}
