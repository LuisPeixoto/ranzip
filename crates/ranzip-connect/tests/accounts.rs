//! Accounts and how a credential is found. The refusals come first.

use std::sync::Arc;

use ranzip_connect::{Connect, ConnectError};
use ranzip_core::Secret;
use ranzip_providers::secrets::{MemoryStore, SecretError, SecretStore};
use ranzip_providers::{AccountLabels, EnvStore};
use ranzip_store::SqliteAccountStore;

fn connect_with(env: &'static [(&'static str, &'static str)]) -> (Connect, Arc<MemoryStore>) {
    let keychain = Arc::new(MemoryStore::new());
    let reader: ranzip_providers::secrets::Reader =
        Arc::new(move |name| env.iter().find(|(k, _)| *k == name).map(|(_, v)| (*v).to_string()));
    let connect =
        Connect::new(SqliteAccountStore::open_in_memory().unwrap(), keychain.clone(), EnvStore::with_reader(reader));
    (connect, keychain)
}

fn key(text: &str) -> Secret {
    Secret::new(text)
}

/// A keychain that refuses to write.
struct Locked;
impl SecretStore for Locked {
    fn get(&self, _: &str) -> Result<Option<Secret>, SecretError> {
        Ok(None)
    }
    fn set(&self, _: &str, _: &Secret) -> Result<(), SecretError> {
        Err(SecretError::Failed("the keychain is locked".into()))
    }
    fn remove(&self, _: &str) -> Result<bool, SecretError> {
        Ok(false)
    }
    fn describe(&self) -> String {
        "a locked keychain".into()
    }
}

#[test]
fn bad_requests_are_refused_and_leave_nothing_behind() {
    let (connect, keychain) = connect_with(&[]);
    for provider in ["sim", "Not A Slug", ""] {
        assert!(connect.connect_key(provider, "work", &key("sk-abc"), false).is_err(), "{provider:?}");
    }
    assert!(matches!(
        connect.connect_key("anthropic", "work", &key("has a space"), false),
        Err(ConnectError::Secret(_))
    ));
    assert!(matches!(connect.connect_key("anthropic", "work", &key(""), false), Err(ConnectError::Secret(_))));
    for variable in ["lower", "HAS SPACE", "", "A-B"] {
        let error = connect.connect_env("anthropic", "env", variable, false).unwrap_err();
        assert!(matches!(error, ConnectError::Invalid(_)), "{variable:?}");
    }
    assert!(connect.list(None).unwrap().is_empty(), "a refused request makes no account");
    assert!(keychain.get("anything").unwrap().is_none());
}

#[test]
fn a_keychain_that_refuses_leaves_no_account_without_its_key() {
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(Locked),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    let error = connect.connect_key("anthropic", "work", &key("sk-secret-value-123"), false).unwrap_err();
    assert!(error.to_string().contains("locked"), "{error}");
    assert!(!error.to_string().contains("sk-secret-value-123"), "the key is not in the message");
    assert!(connect.list(None).unwrap().is_empty());
}

#[test]
fn a_saved_account_beats_the_environment_and_a_chosen_account_never_falls_through() {
    let (connect, keychain) = connect_with(&[("ANTHROPIC_API_KEY", "from-the-environment")]);
    let secrets = connect.secrets();
    assert_eq!(
        secrets.get("anthropic").unwrap().unwrap().expose(),
        "from-the-environment",
        "no account: the environment"
    );

    let work = connect.connect_key("anthropic", "work", &key("sk-work-0123456789"), false).unwrap();
    assert_eq!(secrets.get("anthropic").unwrap().unwrap().expose(), "sk-work-0123456789", "the account wins");
    assert_eq!(keychain.get(&work.id).unwrap().unwrap().expose(), "sk-work-0123456789", "kept under the account's id");
    assert!(keychain.get("anthropic").unwrap().is_none(), "not under the provider's name");

    // The chosen account's secret goes missing: the call fails by itself instead of using another credential.
    keychain.remove(&work.id).unwrap();
    assert!(secrets.get("anthropic").unwrap().is_none(), "no fall-through to the environment");
}

#[test]
fn a_key_from_before_accounts_is_the_default_and_beats_the_environment() {
    let (connect, _) = connect_with(&[("OPENAI_API_KEY", "from-the-environment")]);
    let secrets = connect.secrets();
    secrets.set("openai", &key("sk-old-0123456789")).unwrap();
    assert_eq!(secrets.get("openai").unwrap().unwrap().expose(), "sk-old-0123456789");
    assert!(secrets.remove("openai").unwrap());
    assert_eq!(secrets.get("openai").unwrap().unwrap().expose(), "from-the-environment");
}

#[test]
fn switching_accounts_changes_the_credential_and_removing_one_removes_its_secret() {
    let (connect, keychain) = connect_with(&[]);
    let work = connect.connect_key("anthropic", "work", &key("sk-work-0123456789"), false).unwrap();
    let home = connect.connect_key("anthropic", "home", &key("sk-home-0123456789"), false).unwrap();
    let secrets = connect.secrets();
    assert_eq!(secrets.get("anthropic").unwrap().unwrap().expose(), "sk-work-0123456789");
    connect.use_account(&home.id).unwrap();
    assert_eq!(secrets.get("anthropic").unwrap().unwrap().expose(), "sk-home-0123456789");
    connect.disconnect(&home.id).unwrap();
    assert!(keychain.get(&home.id).unwrap().is_none(), "the secret went with the account");
    assert_eq!(secrets.get("anthropic").unwrap().unwrap().expose(), "sk-work-0123456789", "the other one took over");
    assert_eq!(connect.active("anthropic").unwrap().unwrap().id, work.id);
}

#[test]
fn an_environment_account_reads_the_variable_and_stores_nothing() {
    let (connect, keychain) = connect_with(&[]);
    // PATH is set in every environment these tests run in; the name below is set in none.
    let present = connect.connect_env("a", "present", "PATH", true).unwrap();
    assert_eq!(present.method, "env");
    assert!(connect.secrets().get("a").unwrap().is_some());
    let absent = connect.connect_env("b", "absent", "RANZIP_TEST_THIS_IS_NEVER_SET", true).unwrap();
    assert!(connect.secrets().get("b").unwrap().is_none());
    assert!(keychain.get(&present.id).unwrap().is_none() && keychain.get(&absent.id).unwrap().is_none());
}

#[test]
fn calls_report_the_account_label_only_when_the_provider_has_one() {
    let (connect, _) = connect_with(&[]);
    assert_eq!(connect.used("anthropic"), None);
    let account = connect.connect_key("anthropic", "work", &key("sk-work-0123456789"), false).unwrap();
    assert_eq!(connect.used("anthropic"), Some("work".into()));
    assert!(connect.list(Some("anthropic")).unwrap()[0].last_used_at.is_some(), "the use is noted");
    connect.rename(&account.id, "office").unwrap();
    assert_eq!(connect.used("anthropic"), Some("office".into()));
}

#[test]
fn forgetting_a_provider_takes_its_accounts_keys_and_approvals_and_nobody_elses() {
    let (connect, keychain) = connect_with(&[("ACME_TOKEN", "from-env")]);
    let argv = vec!["/usr/bin/true".to_string()];
    connect.connect_key("acme", "work", &key("sk-1"), true).unwrap();
    connect.connect_env("acme", "ci", "ACME_TOKEN", false).unwrap();
    connect.connect_command("acme", "script", &argv, true, false).unwrap();
    connect.connect_key("other", "work", &key("sk-2"), true).unwrap();
    keychain.set("acme", &key("sk-old")).unwrap();
    keychain.set("other", &key("sk-kept")).unwrap();
    assert!(connect.has_own_key("acme").unwrap());
    assert!(connect.command_is_approved("acme", &argv));

    let forgotten = connect.forget_provider("acme").unwrap();
    assert_eq!(forgotten.accounts.len(), 3);
    assert!(forgotten.key);
    assert!(connect.list(Some("acme")).unwrap().is_empty());
    assert!(!connect.has_own_key("acme").unwrap());
    assert!(!connect.command_is_approved("acme", &argv), "a command approved before has to be approved again");
    // Only the keychain was emptied: the environment variable is the person's.
    assert_eq!(connect.list(Some("other")).unwrap().len(), 1);
    assert_eq!(keychain.get("other").unwrap().unwrap().expose(), "sk-kept");
    assert!(connect.forget_provider("sim").is_err());
}
