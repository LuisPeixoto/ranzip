//! Reading `providers.toml` again while the program runs (issue #139): a provider added is used from the next call, a key named by an
//! environment variable is found, and a configuration that cannot be used changes nothing.

use std::sync::Arc;

use ranzip_connect::{Connect, apply_config, build_router, reload_router};
use ranzip_core::StepPhase;
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::{EnvStore, ModelInfo, ProvidersConfig};
use ranzip_store::SqliteAccountStore;

fn connect() -> Connect {
    let reader: ranzip_providers::secrets::Reader =
        Arc::new(|name| (name == "ACME_TOKEN").then(|| "k-123".to_string()));
    Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(reader),
    )
}

fn config(text: &str) -> ProvidersConfig {
    ProvidersConfig::parse(text).unwrap()
}

const ACME: &str = "[[provider]]\nname = \"acme\"\nkind = \"openai-chat\"\nbase_url = \"https://api.acme.example/v1\"\napi_key_env = \"ACME_TOKEN\"\n";

#[test]
fn a_provider_added_to_the_file_is_used_without_starting_again_and_leaves_the_same_way() {
    let accounts = connect();
    // A secret store handed out before the change, as the app holds one.
    let secrets = accounts.secrets();
    let empty = config("");
    let router = build_router(&empty, &accounts, None, false).unwrap();
    assert!(router.resolve("acme/small", StepPhase::Start).is_err());
    assert!(secrets.get("acme").unwrap().is_none());

    reload_router(&router, &config(ACME), &accounts, None).unwrap();
    assert!(router.resolve("acme/small", StepPhase::Start).is_ok());
    assert!(router.provider("acme").is_some());
    assert_eq!(secrets.get("acme").unwrap().map(|s| s.expose().to_string()).as_deref(), Some("k-123"));

    reload_router(&router, &empty, &accounts, None).unwrap();
    assert!(router.provider("acme").is_none());
    assert!(secrets.get("acme").unwrap().is_none(), "the variable it named is no longer read");
}

#[test]
fn a_configuration_that_cannot_be_used_changes_nothing() {
    let accounts = connect();
    let router = build_router(&config(ACME), &accounts, None, false).unwrap();
    // A model with numbers that make no sense cannot go into the catalogue, so no router can be built.
    let mut broken = config("");
    broken.models.push(ModelInfo { provider: "other".into(), id: "x".into(), ..ModelInfo::default() });
    assert!(reload_router(&router, &broken, &accounts, None).is_err());
    assert!(router.provider("acme").is_some());
    assert!(accounts.secrets().get("acme").unwrap().is_some());
}

#[test]
fn what_is_applied_is_written_and_what_cannot_be_written_is_not_used() {
    let accounts = connect();
    let router = build_router(&config(""), &accounts, None, false).unwrap();
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("providers.toml");

    apply_config(&router, &config(ACME), &accounts, None, &path).unwrap();
    assert_eq!(ProvidersConfig::load(&path).unwrap(), *router.config());
    assert!(router.provider("acme").is_some());

    // A folder where the file should be: nothing can be written there.
    let blocked = folder.path().join("blocked");
    std::fs::create_dir_all(blocked.join("inside")).unwrap();
    assert!(apply_config(&router, &config(""), &accounts, None, &blocked).is_err());
    assert!(router.provider("acme").is_some(), "what could not be kept is not used");
    assert!(accounts.secrets().get("acme").unwrap().is_some());
}

#[test]
fn a_provider_turned_off_and_on_again_keeps_the_models_it_was_found_to_have() {
    let accounts = connect();
    let on = config(ACME);
    let mut off = on.clone();
    off.providers[0].enabled = false;
    let router = build_router(&on, &accounts, None, false).unwrap();
    router.learn(vec![ModelInfo {
        provider: "acme".into(),
        id: "found".into(),
        context_window: 8_000,
        max_output: 1_000,
        ..ModelInfo::default()
    }]);

    reload_router(&router, &off, &accounts, None).unwrap();
    assert!(router.resolve("acme/found", StepPhase::Start).is_err(), "it is off");
    reload_router(&router, &on, &accounts, None).unwrap();
    assert!(router.model_info("acme", "found").is_some());
}
