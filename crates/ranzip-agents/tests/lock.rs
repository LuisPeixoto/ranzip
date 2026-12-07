//! Locking dependencies against a mock registry: what is pinned, and everything that is refused.

use base64::Engine;
use ranzip_agents::skills::lock::{Registries, lock};
use ranzip_agents::skills::packages::{Requirement, parse_requirement};
use serde_json::{Value, json};
use sha2::{Digest, Sha256, Sha512};
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn requirement(line: &str) -> Requirement {
    parse_requirement(line).unwrap()
}

async fn answer(server: &MockServer, route: &str, body: Value) {
    Mock::given(method("GET"))
        .and(path(route))
        .respond_with(ResponseTemplate::new(200).set_body_json(body))
        .mount(server)
        .await;
}

fn wheel(file: &str, host: &str) -> Value {
    json!({"filename": file, "url": format!("https://{host}/packages/{file}"), "size": 1234, "packagetype": "bdist_wheel",
           "digests": {"sha256": SHA}, "yanked": false})
}

fn registries(server: &MockServer) -> Registries {
    Registries { pypi: server.uri(), npm: server.uri() }
}

const HOSTED: &str = "files.pythonhosted.org";

#[tokio::test]
async fn a_pure_wheel_is_pinned_and_what_it_needs_must_be_listed() {
    let server = MockServer::start().await;
    answer(
        &server,
        "/pypi/a/1.0/json",
        json!({"info": {"requires_dist": ["b>=2", "pytest; extra == \"test\""]},
               "urls": [wheel("a-1.0.tar.gz", HOSTED), wheel("a-1.0-py3-none-any.whl", HOSTED)]}),
    )
    .await;
    answer(&server, "/pypi/b/2.1/json", json!({"info": {}, "urls": [wheel("b-2.1-py3-none-any.whl", HOSTED)]})).await;
    let error = lock(&[requirement("pypi a==1.0")], &registries(&server)).await.unwrap_err();
    assert!(error.contains("a needs b") && error.contains("pypi b==VERSION"), "{error}");
    assert!(!error.contains("pytest"), "an extra nobody asked for is not needed: {error}");

    let locked = lock(&[requirement("pypi a==1.0"), requirement("pypi b==2.1")], &registries(&server)).await.unwrap();
    let lines: Vec<String> = locked.iter().map(Requirement::line).collect();
    assert_eq!(
        lines,
        [
            format!("pypi a==1.0 1234 {SHA} https://{HOSTED}/packages/a-1.0-py3-none-any.whl"),
            format!("pypi b==2.1 1234 {SHA} https://{HOSTED}/packages/b-2.1-py3-none-any.whl"),
        ]
    );
}

#[tokio::test]
async fn a_native_package_pins_a_wheel_for_each_kind_of_processor() {
    let server = MockServer::start().await;
    let files = [
        "p-1-cp312-cp312-manylinux_2_28_x86_64.whl",
        "p-1-cp312-cp312-manylinux_2_28_aarch64.whl",
        "p-1-cp312-cp312-win_amd64.whl",
        "p-1-cp311-cp311-manylinux_2_28_x86_64.whl",
    ];
    answer(&server, "/pypi/p/1/json", json!({"info": {}, "urls": files.map(|f| wheel(f, HOSTED))})).await;
    let locked = lock(&[requirement("pypi p==1")], &registries(&server)).await.unwrap();
    let names: Vec<String> = locked.iter().map(|r| r.package().unwrap().file_name().to_string()).collect();
    assert_eq!(names, [files[0], files[1]]);
    assert!(locked.iter().all(|r| r.package().unwrap().is_native()));
}

#[tokio::test]
async fn what_cannot_be_used_is_refused() {
    let server = MockServer::start().await;
    let source_only = json!({"filename": "s-1.tar.gz", "url": format!("https://{HOSTED}/s-1.tar.gz"), "size": 1,
                             "packagetype": "sdist", "digests": {"sha256": SHA}});
    answer(&server, "/pypi/s/1/json", json!({"info": {}, "urls": [source_only]})).await;
    answer(&server, "/pypi/e/1/json", json!({"info": {}, "urls": [wheel("e-1-py3-none-any.whl", "evil.example.com")]}))
        .await;
    let error = lock(&[requirement("pypi s==1")], &registries(&server)).await.unwrap_err();
    assert!(error.contains("no wheel"), "{error}");
    let error = lock(&[requirement("pypi e==1")], &registries(&server)).await.unwrap_err();
    assert!(error.contains("not a place files are fetched from"), "{error}");
    let error = lock(&[requirement("pypi missing==1")], &registries(&server)).await.unwrap_err();
    assert!(error.contains("could not be looked up") && error.contains("404"), "{error}");
}

fn npm_info(body: &[u8], extra: Value) -> Value {
    let integrity = format!("sha512-{}", base64::engine::general_purpose::STANDARD.encode(Sha512::digest(body)));
    let mut info = json!({"dist": {"tarball": "https://registry.npmjs.org/n/-/n-1.0.0.tgz", "integrity": integrity}});
    info.as_object_mut().unwrap().extend(extra.as_object().unwrap().clone());
    info
}

async fn npm(extra: Value, served: &[u8], described: &[u8]) -> Result<Vec<Requirement>, String> {
    let server = MockServer::start().await;
    answer(&server, "/n/1.0.0", npm_info(described, extra)).await;
    Mock::given(method("GET"))
        .and(path("/n/-/n-1.0.0.tgz"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(served.to_vec()))
        .mount(&server)
        .await;
    lock(&[requirement("npm n==1.0.0")], &registries(&server)).await
}

#[tokio::test]
async fn an_npm_tarball_is_checked_against_the_registry_and_runs_nothing() {
    let body = b"a tarball";
    let locked = npm(json!({}), body, body).await.unwrap();
    let sha: String = Sha256::digest(body).iter().map(|b| format!("{b:02x}")).collect();
    assert_eq!(locked[0].line(), format!("npm n==1.0.0 9 {sha} https://registry.npmjs.org/n/-/n-1.0.0.tgz"));

    let error = npm(json!({}), b"another one", body).await.unwrap_err();
    assert!(error.contains("SHA-512"), "{error}");
    for extra in [json!({"scripts": {"postinstall": "node x.js"}}), json!({"gypfile": true})] {
        let error = npm(extra, body, body).await.unwrap_err();
        assert!(error.contains("runs a script when it is installed"), "{error}");
    }
    let needs = json!({"dependencies": {"left-pad": "^1"}, "peerDependencies": {"react": "*", "vue": "*"},
                       "peerDependenciesMeta": {"vue": {"optional": true}}});
    let error = npm(needs, body, body).await.unwrap_err();
    assert!(error.contains("n needs left-pad") && error.contains("n needs react") && !error.contains("vue"), "{error}");
}
