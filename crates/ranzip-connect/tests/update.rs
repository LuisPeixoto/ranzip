//! Updating the catalogue of services: what is refused comes first, and nothing is kept until a person says so.

use ranzip_connect::update::{diff, folder};
use ranzip_connect::{Manifest, Services};
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn service(id: &str, models: &[(&str, Option<f64>)]) -> Value {
    let models: Vec<Value> = models
        .iter()
        .map(|(m, price)| {
            let mut v = json!({"id": m, "name": m, "ctx": 32000, "out": 4000});
            if let Some(p) = price {
                v["price"] = json!({"in": 1.0, "out": p});
            }
            v
        })
        .collect();
    json!({"id": id, "name": id, "kind": "openai-chat", "base_url": format!("https://api.{id}.example/v1"), "settings": [], "models": models})
}

fn catalogue(as_of: &str, services: Vec<Value>) -> (Vec<u8>, Manifest) {
    let bytes = serde_json::to_vec(
        &json!({"format": 1, "as_of": as_of, "source": "test", "prices": "usd", "services": services, "skipped": []}),
    )
    .unwrap();
    let manifest = Manifest {
        size: bytes.len(),
        sha256: Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect(),
        as_of: as_of.into(),
        services: 0,
        models: 0,
    };
    (bytes, manifest)
}

async fn serve(bytes: &[u8], manifest: &Manifest) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/services.json"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(bytes.to_vec()))
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/services.manifest.json"))
        .respond_with(ResponseTemplate::new(200).set_body_json(manifest))
        .mount(&server)
        .await;
    server
}

#[tokio::test]
async fn a_catalogue_that_fails_its_checks_is_refused_and_nothing_is_kept() {
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let (good, manifest) = catalogue("2027-01-01", vec![service("acme", &[("m", Some(1.0))])]);

    // The bytes are not the ones the manifest describes.
    let mut tampered = good.clone();
    let at = tampered.iter().position(|b| *b == b'a').unwrap();
    tampered[at] = b'b';
    let server = serve(&tampered, &manifest).await;
    let error = Services::check_for_update(dir.path(), &server.uri(), &cancel).await.unwrap_err();
    assert!(error.contains("SHA-256") || error.contains("not valid"), "{error}");

    // Older than what is in use.
    let (old, old_manifest) = catalogue("2020-01-01", vec![service("acme", &[("m", Some(1.0))])]);
    let server = serve(&old, &old_manifest).await;
    let error = Services::check_for_update(dir.path(), &server.uri(), &cancel).await.unwrap_err();
    assert!(error.contains("older than the one in use"), "{error}");

    // A manifest that claims more than the limit allows.
    let mut huge = manifest.clone();
    huge.size = 50 * 1024 * 1024;
    let server = serve(&good, &huge).await;
    assert!(
        Services::check_for_update(dir.path(), &server.uri(), &cancel)
            .await
            .unwrap_err()
            .contains("larger than the limit")
    );

    // Not JSON at all, and a server that is not there.
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_body_string("<html>sign in</html>"))
        .mount(&server)
        .await;
    assert!(Services::check_for_update(dir.path(), &server.uri(), &cancel).await.is_err());
    let server = MockServer::start().await;
    assert!(Services::check_for_update(dir.path(), &server.uri(), &cancel).await.is_err(), "a 404");

    // Plain HTTP to another computer is not an address Ranzip talks to.
    assert!(Services::check_for_update(dir.path(), "http://catalogue.example.com/data", &cancel).await.is_err());

    assert!(!folder(dir.path()).exists(), "a refused catalogue left nothing behind");
}

#[tokio::test]
async fn a_catalogue_that_passes_is_shown_with_its_changes_and_kept_only_when_applied() {
    let dir = tempfile::tempdir().unwrap();
    let cancel = CancellationToken::new();
    let (bytes, manifest) =
        catalogue("2027-01-01", vec![service("acme", &[("m", Some(1.0))]), service("zeta", &[("z", None)])]);
    let server = serve(&bytes, &manifest).await;
    let pending =
        Services::check_for_update(dir.path(), &server.uri(), &cancel).await.unwrap().expect("a newer catalogue");
    assert_eq!(pending.services.all().len(), 2);
    assert!(pending.diff.services_added.contains(&"acme".to_string()));
    assert!(pending.diff.services_removed.len() > 100, "the shipped catalogue's services are not in this small one");
    assert!(!folder(dir.path()).exists(), "checking writes nothing");

    let (kept, why) = Services::load(dir.path()).unwrap();
    assert!(kept.all().len() > 100 && why.is_none(), "still the shipped catalogue");

    pending.apply(dir.path()).unwrap();
    let (updated, why) = Services::load(dir.path()).unwrap();
    assert_eq!(updated.as_of(), "2027-01-01");
    assert_eq!(updated.all().len(), 2);
    assert!(why.is_none());

    // Asking again finds nothing newer.
    assert!(Services::check_for_update(dir.path(), &server.uri(), &cancel).await.unwrap().is_none());
}

#[test]
fn a_kept_catalogue_that_was_damaged_or_is_older_is_not_used_and_the_reason_is_said() {
    let dir = tempfile::tempdir().unwrap();
    let kept = folder(dir.path());
    std::fs::create_dir_all(&kept).unwrap();
    let (bytes, manifest) = catalogue("2027-01-01", vec![service("acme", &[("m", Some(1.0))])]);
    std::fs::write(kept.join("services.json"), &bytes).unwrap();
    std::fs::write(kept.join("services.manifest.json"), serde_json::to_string(&manifest).unwrap()).unwrap();
    assert_eq!(Services::load(dir.path()).unwrap().0.all().len(), 1, "intact: used");

    // One byte changed on disk: the hash no longer matches.
    let mut damaged = bytes.clone();
    let at = damaged.iter().position(|b| *b == b'a').unwrap();
    damaged[at] = b'b';
    std::fs::write(kept.join("services.json"), &damaged).unwrap();
    let (services, why) = Services::load(dir.path()).unwrap();
    assert!(services.all().len() > 100, "the shipped catalogue is used");
    assert!(why.unwrap().contains("SHA-256"));

    // Older than what ships.
    let (old, old_manifest) = catalogue("2020-01-01", vec![service("acme", &[("m", Some(1.0))])]);
    std::fs::write(kept.join("services.json"), &old).unwrap();
    std::fs::write(kept.join("services.manifest.json"), serde_json::to_string(&old_manifest).unwrap()).unwrap();
    let (services, why) = Services::load(dir.path()).unwrap();
    assert!(services.all().len() > 100);
    assert!(why.unwrap().contains("older"));
}

#[test]
fn the_diff_counts_new_and_gone_models_and_changed_prices() {
    let load = |services: Vec<Value>| {
        let (bytes, manifest) = catalogue("2027-01-01", services);
        Services::from_bytes(&bytes, &manifest).unwrap()
    };
    let before = load(vec![service("a", &[("m1", Some(1.0)), ("m2", Some(2.0))]), service("gone", &[("x", None)])]);
    let after = load(vec![service("a", &[("m1", Some(1.5)), ("m3", None)]), service("new", &[("y", None)])]);
    let changes = diff(&before, &after);
    assert_eq!(changes.services_added, ["new"]);
    assert_eq!(changes.services_removed, ["gone"]);
    assert_eq!((changes.models_added, changes.models_removed), (2, 2), "m3 and y are new; m2 and x are gone");
    assert_eq!(changes.price_changes_total, 1);
    assert_eq!(changes.price_changes[0].from, Some(1.0));
    assert_eq!(changes.price_changes[0].to, Some(1.5));
    assert!(diff(&before, &before).is_empty());
}
