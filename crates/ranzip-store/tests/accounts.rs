//! Accounts of model providers: the refusals, then the rules of the active account, and what survives a restart.

use ranzip_core::Error;
use ranzip_store::SqliteAccountStore;
use ranzip_store::accounts::{MAX_ACCOUNTS_PER_PROVIDER, is_account_id};
use serde_json::json;

fn code(error: Error) -> String {
    match error {
        Error::Refused(reason) => reason.code.to_string(),
        other => panic!("expected a refusal, got {other:?}"),
    }
}

#[test]
fn labels_are_checked_and_not_used_twice() {
    let store = SqliteAccountStore::open_in_memory().unwrap();
    for bad in ["", " padded", "padded ", "line\nbreak", &"x".repeat(41)] {
        let error = store.add("anthropic", bad, "key", &json!({}), false, 1).unwrap_err();
        assert_eq!(code(error), "account.label_invalid", "{bad:?}");
    }
    store.add("anthropic", "work", "key", &json!({}), false, 1).unwrap();
    assert_eq!(code(store.add("anthropic", "work", "key", &json!({}), false, 2).unwrap_err()), "account.exists");
    store.add("openai", "work", "key", &json!({}), false, 2).expect("the same label for another provider is fine");
}

#[test]
fn a_provider_has_a_limited_number_of_accounts_and_unknown_ids_are_refused() {
    let store = SqliteAccountStore::open_in_memory().unwrap();
    for n in 0..MAX_ACCOUNTS_PER_PROVIDER {
        store.add("p", &format!("a{n}"), "key", &json!({}), false, n as i64).unwrap();
    }
    assert_eq!(code(store.add("p", "one more", "key", &json!({}), false, 99).unwrap_err()), "account.too_many");
    assert_eq!(code(store.activate("acct-000000000000").unwrap_err()), "account.not_found");
    assert_eq!(code(store.remove("acct-000000000000").unwrap_err()), "account.not_found");
    assert_eq!(code(store.rename("acct-000000000000", "x").unwrap_err()), "account.not_found");
}

#[test]
fn the_first_account_is_active_and_activating_another_switches_exactly_one() {
    let store = SqliteAccountStore::open_in_memory().unwrap();
    let work = store.add("anthropic", "work", "key", &json!({}), false, 1).unwrap();
    let home = store.add("anthropic", "home", "env", &json!({"variable": "MY_KEY"}), false, 2).unwrap();
    assert!(is_account_id(&work.id) && is_account_id(&home.id));
    assert!(work.active && !home.active, "the first account is active");
    assert_eq!(store.active("anthropic").unwrap().unwrap().id, work.id);
    store.activate(&home.id).unwrap();
    let all = store.list(Some("anthropic")).unwrap();
    assert_eq!(all.iter().filter(|a| a.active).count(), 1);
    assert_eq!(store.active("anthropic").unwrap().unwrap().id, home.id);
    assert_eq!(store.active("openai").unwrap(), None);
}

#[test]
fn removing_the_active_account_promotes_the_oldest_left_and_the_last_one_leaves_none() {
    let store = SqliteAccountStore::open_in_memory().unwrap();
    let a = store.add("p", "a", "key", &json!({}), false, 1).unwrap();
    let b = store.add("p", "b", "key", &json!({}), false, 2).unwrap();
    let c = store.add("p", "c", "key", &json!({}), true, 3).unwrap();
    assert_eq!(store.active("p").unwrap().unwrap().id, c.id);
    store.remove(&c.id).unwrap();
    assert_eq!(store.active("p").unwrap().unwrap().id, a.id, "the oldest takes over");
    store.remove(&a.id).unwrap();
    store.remove(&b.id).unwrap();
    assert_eq!(store.active("p").unwrap(), None);
    assert!(store.list(None).unwrap().is_empty());
}

#[test]
fn rename_keeps_labels_unique() {
    let store = SqliteAccountStore::open_in_memory().unwrap();
    let a = store.add("p", "a", "key", &json!({}), false, 1).unwrap();
    store.add("p", "b", "key", &json!({}), false, 2).unwrap();
    assert_eq!(code(store.rename(&a.id, "b").unwrap_err()), "account.exists");
    store.rename(&a.id, "a").expect("the same name is not a clash");
    store.rename(&a.id, "primary").unwrap();
    assert_eq!(store.get(&a.id).unwrap().unwrap().label, "primary");
}

#[test]
fn approvals_are_bound_to_a_hash_and_a_provider_and_can_be_taken_back() {
    let store = SqliteAccountStore::open_in_memory().unwrap();
    assert!(!store.command_approved("h1", "p").unwrap());
    store.approve_command("h1", "p", 1).unwrap();
    assert!(store.command_approved("h1", "p").unwrap());
    assert!(!store.command_approved("h1", "other").unwrap(), "another provider does not inherit it");
    assert!(!store.command_approved("h2", "p").unwrap(), "a different command is not approved");
    store.revoke_command("h1").unwrap();
    assert!(!store.command_approved("h1", "p").unwrap());
}

#[test]
fn accounts_approvals_and_the_model_list_survive_a_restart() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("ranzip.db");
    {
        let store = SqliteAccountStore::open(&path).unwrap();
        store.add("anthropic", "work", "key", &json!({"note": "n"}), false, 5).unwrap();
        store.approve_command("h", "p", 6).unwrap();
        store.save_models("lmstudio", &json!([{"id": "m"}]), 7).unwrap();
    }
    let store = SqliteAccountStore::open(&path).unwrap();
    let account = store.active("anthropic").unwrap().unwrap();
    assert_eq!((account.label.as_str(), account.detail["note"].as_str()), ("work", Some("n")));
    assert!(store.command_approved("h", "p").unwrap());
    assert_eq!(store.cached_models("lmstudio").unwrap(), Some((7, json!([{"id": "m"}]))));
    assert_eq!(store.cached_models("vllm").unwrap(), None);
}
