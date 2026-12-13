//! Ranzip providers: adapters that put real AI models behind the `ModelGateway` contract.
//!
//! One adapter per API family (Anthropic, OpenAI Responses, Chat Completions, Ollama, Gemini), built on a shared HTTP client,
//! streaming parsers, a model catalogue, secret stores and `providers.toml` (ADR-0009 to ADR-0012).

pub mod adapter;
pub mod anthropic;
pub mod bedrock;
pub mod catalog;
pub mod claude_code;
pub mod config;
pub mod embed;
pub mod eventstream;
pub mod gemini;
pub mod http;
pub mod images;
pub mod ndjson;
pub mod ollama;
pub mod openai_chat;
pub mod openai_responses;
pub mod registry;
pub mod router;
pub mod secrets;
pub mod sigv4;
pub mod sse;

pub use anthropic::{AnthropicGateway, AnthropicOptions};
pub use bedrock::{BedrockGateway, BedrockOptions};
pub use catalog::{CacheTtl, Catalog, Latency, ModelInfo, ModelKind, Price};
pub use claude_code::ClaudeCodeGateway;
pub use config::{
    CHAT_PRESETS, Capability, Order, Policy, ProviderConfig, ProviderKind, ProvidersConfig, Removal, RouteConfig,
    Selector, Timeouts, ValueRef, config_path, is_built_in,
};
pub use embed::{EMBEDDING_MODELS, EmbeddingChoice, EmbeddingModel};
pub use gemini::{GeminiGateway, GeminiOptions};
pub use http::{
    Extras, Header, HttpClient, HttpConfig, classify, classify_stream_error, is_loopback, retry_after_ms,
    validate_base_url,
};
pub use ndjson::NdjsonReader;
pub use ollama::{EmbeddingModelInfo, OllamaGateway, OllamaOptions};
pub use openai_chat::{OpenAiChatGateway, OpenAiChatOptions};
pub use openai_responses::{OpenAiOptions, OpenAiResponsesGateway};
pub use registry::{
    Discovered, Hooks, KeyStatus, ProviderStatus, build_router, build_router_with, catalog_for, discover_all,
    embedding_choices, env_store_for, provider_statuses, secrets_with, standard_secrets,
};
pub use router::{AccountLabels, Candidate, ProviderEntry, Resolved, Router};
pub use secrets::{ChainStore, EnvStore, KeychainStore, MemoryStore, NoKeychain, SecretError, SecretStore, get_async};
pub use sse::{SseEvent, SseParser, SseReader};
