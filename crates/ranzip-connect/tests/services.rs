//! The catalogue of services is untrusted input until it passes its checks. Refusals first.

use std::collections::BTreeMap;

use ranzip_connect::{Manifest, Services, catalog_for};
use ranzip_providers::{ProviderKind, ProvidersConfig};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

fn manifest_of(bytes: &[u8]) -> Manifest {
    Manifest {
        size: bytes.len(),
        sha256: Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect(),
        as_of: "2026-12-01".into(),
        services: 0,
        models: 0,
    }
}

fn file(services: Value) -> Vec<u8> {
    serde_json::to_vec(&json!({"format": 1, "as_of": "2026-12-01", "source": "test", "prices": "usd", "services": services, "skipped": []}))
        .unwrap()
}

fn load(services: Value) -> Result<Services, String> {
    let bytes = file(services);
    Services::from_bytes(&bytes, &manifest_of(&bytes))
}

fn model(id: &str) -> Value {
    json!({"id": id, "name": id, "ctx": 32000, "out": 4000, "tools": true})
}

fn one(extra: Value) -> Value {
    let mut service = json!({"id": "acme", "name": "Acme", "kind": "openai-chat", "base_url": "https://api.acme.example/v1",
        "key_env": "ACME_API_KEY", "settings": [], "models": [model("m1")]});
    for (k, v) in extra.as_object().unwrap() {
        service[k] = v.clone();
    }
    json!([service])
}

#[test]
fn a_catalogue_that_does_not_match_its_manifest_is_refused() {
    let bytes = file(one(json!({})));
    let mut manifest = manifest_of(&bytes);
    let mut tampered = bytes.clone();
    let at = tampered.iter().position(|b| *b == b'A').unwrap();
    tampered[at] = b'B';
    let error = Services::from_bytes(&tampered, &manifest).unwrap_err();
    assert!(error.contains("SHA-256"), "{error}");
    manifest.size += 1;
    assert!(Services::from_bytes(&bytes, &manifest).unwrap_err().contains("bytes"));
    let big = vec![b' '; 7 * 1024 * 1024];
    assert!(Services::from_bytes(&big, &manifest_of(&big)).unwrap_err().contains("larger than the limit"));
}

#[test]
fn a_catalogue_with_the_wrong_shape_or_nonsense_is_refused() {
    let cases: Vec<(Value, &str)> = vec![
        (one(json!({"extra_field": 1})), "not valid"),
        (one(json!({"id": "Bad Id"})), "not valid or is listed twice"),
        (one(json!({"base_url": "http://api.acme.example/v1"})), "uses plain HTTP"),
        (one(json!({"base_url": "https://u:p@api.acme.example/v1"})), "Service"),
        (one(json!({"base_url": "https://api.acme.example/{region}/v1"})), "names a setting it does not list"),
        (one(json!({"models": [{"id": "m", "name": "m", "ctx": 1000, "out": 2000}]})), "numbers that make no sense"),
        (one(json!({"models": [{"id": "m", "name": "m", "ctx": 0, "out": 0}]})), "numbers that make no sense"),
        (
            one(
                json!({"models": [{"id": "m", "name": "m", "ctx": 1000, "out": 100, "price": {"in": -1.0, "out": 1.0}}]}),
            ),
            "numbers that make no sense",
        ),
    ];
    for (services, expected) in cases {
        let error = load(services.clone()).unwrap_err();
        assert!(error.contains(expected), "{services}: {error}");
    }
    let twice = json!([one(json!({}))[0].clone(), one(json!({}))[0].clone()]);
    assert!(load(twice).unwrap_err().contains("listed twice"));
}

#[test]
fn what_a_person_types_for_a_setting_cannot_change_where_the_address_goes() {
    let services = load(one(json!({
        "base_url": "https://api.acme.example/accounts/{account}/v1",
        "settings": [{"key": "account", "label": "account id", "kind": "text", "pattern": "^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$", "env": "ACME_ACCOUNT"}]
    })))
    .unwrap();
    let service = services.get("acme").unwrap();
    let long = "a".repeat(65);
    for hostile in ["evil.com/x", "a b", "../x", "a@b", "a#b", "a?b", "a/b", "", "  ", "x:80", "a\nb", long.as_str()] {
        let values = BTreeMap::from([("account".to_string(), hostile.to_string())]);
        assert!(service.provider_config(None, &values).is_err(), "{hostile:?} must be refused");
    }
    assert!(service.provider_config(None, &BTreeMap::new()).unwrap_err().contains("needs the account id"));
    let unknown = BTreeMap::from([("account".to_string(), "abc".to_string()), ("other".to_string(), "x".to_string())]);
    assert!(service.provider_config(None, &unknown).unwrap_err().contains("no setting called"));
    let values = BTreeMap::from([("account".to_string(), "abc123".to_string())]);
    let config = service.provider_config(Some("acme-work"), &values).unwrap();
    assert_eq!(config.name, "acme-work");
    assert_eq!(config.base_url.as_deref(), Some("https://api.acme.example/accounts/abc123/v1"));
    assert_eq!(config.api_key_env.as_deref(), Some("ACME_API_KEY"));
    assert_eq!(config.kind, ProviderKind::OpenaiChat);
}

#[test]
fn a_setting_that_is_a_whole_address_must_pass_the_address_rules() {
    let services = load(one(json!({
        "base_url": "{gateway}/v1",
        "settings": [{"key": "gateway", "label": "gateway address", "kind": "url", "env": "ACME_GATEWAY"}]
    })))
    .unwrap();
    let service = services.get("acme").unwrap();
    for hostile in ["http://evil.example", "ftp://x", "https://user:pw@x.example", "not a url"] {
        let values = BTreeMap::from([("gateway".to_string(), hostile.to_string())]);
        assert!(service.provider_config(None, &values).is_err(), "{hostile:?}");
    }
    let values = BTreeMap::from([("gateway".to_string(), "https://gw.example.com/".to_string())]);
    assert_eq!(service.provider_config(None, &values).unwrap().base_url.as_deref(), Some("https://gw.example.com/v1"));
}

#[test]
fn a_service_with_its_own_protocol_is_listed_but_not_built_as_a_chat_server() {
    let services = load(one(json!({"id": "cloudx", "kind": "some-cloud", "base_url": null}))).unwrap();
    let error = services.get("cloudx").unwrap().provider_config(None, &BTreeMap::new()).unwrap_err();
    assert!(error.contains("its own way"), "{error}");
}

#[test]
fn the_catalogue_that_ships_is_intact_and_has_what_it_promises() {
    let services = Services::embedded().expect("the shipped catalogue passes its own checks");
    assert!(services.all().len() >= 250, "{} services", services.all().len());
    assert!(services.all().iter().map(|s| s.models.len()).sum::<usize>() >= 5_000);
    for id in [
        "openrouter",
        "groq",
        "mistral",
        "deepseek",
        "cloudflare-workers-ai",
        "azure",
        "amazon-bedrock",
        "google-vertex",
        "opencode-go",
    ] {
        assert!(services.get(id).is_some(), "{id} is in the catalogue");
    }
    // A service whose models repeat its own address is not left out for it.
    let go = services.get("opencode-go").unwrap();
    assert!(!go.models.is_empty() && go.provider_kind().is_some());
    assert!(services.source().contains("MIT"), "the licence travels with the data");
    let search: Vec<&str> = services.search("open").iter().map(|s| s.id.as_str()).collect();
    assert!(search.contains(&"openrouter"), "{search:?}");
    assert!(services.search("zzzz-no-such").is_empty());
    // Every service that can be built has an address that passes the rules once its settings are filled in.
    for service in services.all().iter().filter(|s| s.provider_kind().is_some() && !s.built_in) {
        let values: BTreeMap<String, String> = service
            .settings
            .iter()
            .map(|s| {
                (s.key.clone(), if s.kind == "url" { "https://gateway.example.com".into() } else { "example1".into() })
            })
            .collect();
        service.provider_config(None, &values).unwrap_or_else(|e| panic!("{}: {e}", service.id));
    }
}

#[test]
fn a_services_models_are_added_without_replacing_what_is_known_and_the_file_wins() {
    let services = Services::embedded().unwrap();
    let config = ProvidersConfig::parse(
        "[[provider]]\nname = \"groq\"\nkind = \"openai-chat\"\nbase_url = \"https://api.groq.com/openai/v1\"\n\
[[model]]\nprovider = \"groq\"\nid = \"my-own\"\ncontext_window = 1000\nmax_output = 100\n",
    )
    .unwrap();
    let catalog = catalog_for(&config, &services).unwrap();
    assert!(catalog.list().filter(|m| m.provider == "groq").count() > 3, "the service's models are there");
    assert!(catalog.get("groq", "my-own").is_some(), "and the person's own");
    let embedded = ranzip_providers::Catalog::embedded();
    let known = embedded.get("anthropic", "claude-opus-5-5").unwrap();
    assert_eq!(catalog.get("anthropic", "claude-opus-5-5").unwrap(), known, "a curated entry is not replaced");
    assert!(catalog.list().filter(|m| m.provider == "anthropic").count() >= 7);
}

#[test]
fn every_service_that_cannot_be_connected_says_why_and_cloudflare_builds_from_its_two_settings() {
    let services = Services::embedded().unwrap();
    let mut left = Vec::new();
    for service in services.all() {
        match (service.provider_kind(), service.unsupported_reason()) {
            (Some(_), None) => {}
            (None, Some(reason)) => {
                assert!(reason.len() > 20, "{}: {reason}", service.id);
                left.push(service.id.as_str());
            }
            other => panic!("{}: {other:?}", service.id),
        }
    }
    left.sort_unstable();
    assert_eq!(
        left,
        ["gitlab", "google-vertex-anthropic", "sap-ai-core", "watsonx"],
        "what is not there yet is a short, known list"
    );
    let cloudflare = services.get("cloudflare-ai-gateway").unwrap();
    let values = BTreeMap::from([
        ("account".to_string(), "a1b2c3".to_string()),
        ("gateway".to_string(), "my-gateway".to_string()),
    ]);
    let config = cloudflare.provider_config(None, &values).unwrap();
    assert_eq!(config.base_url.as_deref(), Some("https://gateway.ai.cloudflare.com/v1/a1b2c3/my-gateway/compat"));
    assert_eq!(config.kind, ProviderKind::OpenaiChat);
    for hostile in ["a/b", "a b", "../x", ""] {
        let values =
            BTreeMap::from([("account".to_string(), hostile.to_string()), ("gateway".to_string(), "g".to_string())]);
        assert!(cloudflare.provider_config(None, &values).is_err(), "{hostile:?}");
    }
}
