//! LM Studio and vLLM: what their listings say, and that a key is optional.

use std::sync::Arc;

use ranzip_core::ModelErrorKind;
use ranzip_providers::adapter::Discover;
use ranzip_providers::openai_chat::Listing;
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{Catalog, HttpClient, HttpConfig, OpenAiChatGateway, OpenAiChatOptions, validate_base_url};
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn gateway(address: &str, listing: Listing) -> OpenAiChatGateway {
    OpenAiChatGateway::new(
        "local",
        HttpClient::new("local", HttpConfig::default()).unwrap(),
        &validate_base_url(address).unwrap(),
        Arc::new(MemoryStore::new()),
        "local",
        Arc::new(Catalog::embedded()),
        OpenAiChatOptions { require_key: Some(false), listing, ..OpenAiChatOptions::default() },
    )
    .unwrap()
}

#[tokio::test]
async fn lm_studio_models_that_only_embed_are_left_out_and_the_real_context_is_read() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v0/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
            {"id": "qwen3-8b", "type": "llm", "max_context_length": 40960, "loaded_context_length": 8192, "capabilities": ["tool_use"]},
            {"id": "llava-7b", "type": "vlm", "max_context_length": 4096, "capabilities": []},
            {"id": "nomic-embed", "type": "embeddings", "max_context_length": 2048},
            {"id": "plain", "type": "llm", "max_context_length": 16000}
        ]})))
        .mount(&server)
        .await;
    let models =
        gateway(&format!("{}/v1", server.uri()), Listing::LmStudio).discover(&CancellationToken::new()).await.unwrap();
    let ids: Vec<&str> = models.iter().map(|m| m.id.as_str()).collect();
    assert_eq!(ids, ["qwen3-8b", "llava-7b", "plain"], "the embeddings model is not offered");
    assert_eq!(models[0].context_window, 8192, "the loaded context, not the most it could do");
    assert!(models[0].tools && !models[0].assumed);
    assert!(models[1].vision && !models[1].tools, "a vision model that says it has no tool use");
    assert!(models[2].tools, "a model that says nothing about tools is given the benefit of the doubt");
}

#[tokio::test]
async fn an_lm_studio_without_the_own_listing_falls_back_to_the_standard_one() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v0/models"))
        .respond_with(ResponseTemplate::new(404))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(
            ResponseTemplate::new(200).set_body_json(json!({"data": [{"id": "m1"}, {"id": "text-embedding-nomic"}]})),
        )
        .mount(&server)
        .await;
    let models =
        gateway(&format!("{}/v1", server.uri()), Listing::LmStudio).discover(&CancellationToken::new()).await.unwrap();
    assert_eq!(models.iter().map(|m| m.id.as_str()).collect::<Vec<_>>(), ["m1"]);
    assert!(models[0].assumed, "no window was reported");
}

#[tokio::test]
async fn vllm_gives_the_window_of_each_model_and_leaves_out_embedders() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/models"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"data": [
            {"id": "meta-llama/Llama-3.1-8B-Instruct", "max_model_len": 131072},
            {"id": "BAAI/bge-large-embed", "max_model_len": 512},
            {"id": "no-window"}
        ]})))
        .mount(&server)
        .await;
    let models =
        gateway(&format!("{}/v1", server.uri()), Listing::Vllm).discover(&CancellationToken::new()).await.unwrap();
    assert_eq!(models.len(), 2);
    assert_eq!((models[0].context_window, models[0].assumed), (131_072, false));
    assert!(models[1].assumed, "a model with no `max_model_len` has an assumed window");
}

#[tokio::test]
async fn a_key_is_optional_even_for_a_server_that_is_not_on_this_computer() {
    // Nothing answers at this address, but the failure must be about reaching it, never about a missing key.
    let remote = gateway("https://lm-studio.invalid/v1", Listing::LmStudio);
    let error = remote.discover(&CancellationToken::new()).await.unwrap_err();
    assert_ne!(error.kind(), ModelErrorKind::Auth, "{error}");
}
