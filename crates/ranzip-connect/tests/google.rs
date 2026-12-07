//! Google credentials for Vertex AI: what is refused comes first, then how a token is asked for and kept.

use std::collections::BTreeMap;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::{STANDARD, URL_SAFE_NO_PAD};
use ranzip_connect::{Connect, ConnectError, Services};
use ranzip_core::{ExecutionId, Message, ModelGateway, ModelRequest};
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{EnvStore, ProviderKind, ProvidersConfig};
use ranzip_store::SqliteAccountStore;
use ring::signature::{RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use serde_json::{Value, json};
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const PRIVATE_KEY: &str = "-----BEGIN PRIVATE KEY-----\nMIIEvAIBADANBgkqhkiG9w0BAQEFAASCBKYwggSiAgEAAoIBAQDL+ewp8lcdhNFc\n17qtzyAy/PVstRoJgAqt801uaOE5gjYdXR+Cn4arAKdkLhrTWogflGWrB5400Nuv\nCrCzdoUMiJNjLwqZr3HVP7GlaGekfIkVJDyyjhtPek5EARQT+YeTEJ2FST4rwipA\nldiY/AEF8bUWezfi9Wgf43oq08EaNIgnuLXf454fvaIJLV0mp1EY4sXD3HyNVAEm\n7YKO9+UKvmutdWFkPuBIO5q2qeiZInZBEiA8zdHEI1CxBN5KBBvmr3wqtGxtARwU\nXobi7isC5LOBsbnnWpAlyRT2u7dHNsMj/OijB1BnuqMPSNPLg3ILdo0fBSZaVRoO\nkAZtORi5AgMBAAECggEAMbBvTIShnipFykUvT7n+UQ14SAQSFLBhaaC0gyn/e7/x\nqNOPooV0C+I75NaqaERMlszSu4g+jQU4DvsesokzvirjJK1H+spXg6hhgTbe0J4Z\n0tGiC6k8k+7qc/yDRJ5r3XKVvOtrvsMtAdC/E/2HzkfkYlaf9aTsuZ/zmc095EDq\nVXc+r2nk2oQ3Yc3vxmlZCwZO/txg29eFzriM9AR4vbzHssG5V5oNJABo8cTMSPdh\n1L8NOmxSwHaVp4KLrFvNaUUqMJ+ELEI200W1bw/i3JqZNGWV7bxMmHypVlGIytCu\nPLYOxWINrjl3uSBvyGxJ91WUTcEeNTz4AK6dH3OHpQKBgQDwJNSlS/jXw+RgGgNo\nh0LPJIIVFOo/Ptx10G4NxWnGxQ9Wftk/yex0zkr6dztfsd9so+cYV+0c//ETJOra\nAexWpBXWZjE+iqxPuCFlOwLDbu2NdrttHo4rfMqmh2ecRzRnZll8GwyZp3TqVMYl\nMTuiVBUzE8869jNy4eafXPXFTwKBgQDZcb+EtZTax+htqVurySVeyKDcuqE8GbB9\nj1IIt8Pzrf/wzk/+wN0s7DJzaSzar6Af2j9hN8Uv5zYikyNINS4MBZPV4FJrentc\nfedliT1Dz9lbxsSupCuvMdEqzJtMp7JLXNiOdE6f2Th2IBcSdJCaufgejF3MoVGH\np7R8Z7lPdwKBgAIXoA6socdneobn0x3HB+r8G3IJk5zndE5GeZ7/GFPWBbMwOb5X\niQrffUG/ZjIIP7UXnHzWz0cQZ85N5QnvOFrs5Q/QJh+wX532MbxLDlQblFBGN43U\n1VJFrRJUXa+74xX/i0oMhkiUb+1Wvb83NZjNeL3QL18JJBudIkBDNBT7AoGASQX7\nNF0qrUJ/WvyKLamyZB9qblY6uY1DCRetjAHyy43+qucOVFZ+sIxt8PY8OwDJ/Ih1\nyndJQGoccwYIzkIVwbHJ0QSxiSir7wbVQ/MP4QsXSsv411GI3iATx5TI/rg+lzKK\nA2Up1mLDpF/of6knut6DZfbrtUHjuHPol/LZd8cCgYAtLepE5psKnpjLc0gBj24e\n3N+f+0qZta6T4ChR4V9pQyMKZTmQ6ahp1y+JHjvGIBTqotICmemlH416O5SQVoSf\nVosVdpqG5aLjqULi3liVrQsqvMG8/cQrfFV5Yg/t6s7HCX/6my9buLAggu+Elpph\nMglrJz13A3RQB7YVuiUJZA==\n-----END PRIVATE KEY-----";
const PUBLIC_KEY_DER: &str = "MIIBCgKCAQEAy/nsKfJXHYTRXNe6rc8gMvz1bLUaCYAKrfNNbmjhOYI2HV0fgp+GqwCnZC4a01qIH5RlqweeNNDbrwqws3aFDIiTYy8Kma9x1T+xpWhnpHyJFSQ8so4bT3pORAEUE/mHkxCdhUk+K8IqQJXYmPwBBfG1Fns34vVoH+N6KtPBGjSIJ7i13+OeH72iCS1dJqdRGOLFw9x8jVQBJu2CjvflCr5rrXVhZD7gSDuatqnomSJ2QRIgPM3RxCNQsQTeSgQb5q98KrRsbQEcFF6G4u4rAuSzgbG551qQJckU9ru3RzbDI/zoowdQZ7qjD0jTy4NyC3aNHwUmWlUaDpAGbTkYuQIDAQAB";

fn service_account(token_uri: &str) -> String {
    json!({"type": "service_account", "project_id": "demo-project", "client_email": "ranzip@demo-project.iam.gserviceaccount.com",
        "private_key": PRIVATE_KEY, "token_uri": token_uri}).to_string()
}

fn new_connect() -> (Connect, Arc<MemoryStore>) {
    let keychain = Arc::new(MemoryStore::new());
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        keychain.clone(),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    (connect, keychain)
}

async fn read(connect: &Connect) -> Result<Option<ranzip_core::Secret>, ranzip_providers::secrets::SecretError> {
    let secrets = connect.secrets();
    tokio::task::spawn_blocking(move || secrets.get("vertex")).await.unwrap()
}

#[test]
fn files_that_are_not_google_credentials_are_refused_and_make_no_account() {
    let (connect, _) = new_connect();
    let mut bad: Vec<String> = vec![
        "not json".into(),
        "{}".into(),
        json!({"type": "something_else"}).to_string(),
        json!({"type": "service_account", "client_email": "a@b"}).to_string(),
        json!({"type": "service_account", "client_email": "a@b", "private_key": "not a pem"}).to_string(),
        json!({"type": "service_account", "client_email": "a@b", "private_key": "-----BEGIN PRIVATE KEY-----\nAAAA\n-----END PRIVATE KEY-----"}).to_string(),
        json!({"type": "authorized_user", "client_id": "x"}).to_string(),
        " ".repeat(9 * 1024),
    ];
    bad.push(service_account("http://evil.example.com/token"));
    for text in bad {
        assert!(
            matches!(connect.connect_google("vertex", "g", &text, true), Err(ConnectError::Invalid(_))),
            "{}",
            &text[..text.len().min(60)]
        );
    }
    assert!(connect.list(None).unwrap().is_empty());
}

#[test]
fn the_file_is_kept_in_the_keychain_as_one_word_and_not_as_it_was_written() {
    let (connect, keychain) = new_connect();
    let account =
        connect.connect_google("vertex", "g", &service_account("https://oauth2.googleapis.com/token"), true).unwrap();
    let stored = keychain.get(&account.id).unwrap().unwrap();
    assert!(!stored.expose().contains("BEGIN PRIVATE KEY") && !stored.expose().contains(char::is_whitespace));
    let decoded = String::from_utf8(STANDARD.decode(stored.expose()).unwrap()).unwrap();
    assert!(decoded.contains("service_account"));
    assert_eq!(account.detail, json!({}), "nothing of the file is in the database");
}

#[tokio::test]
async fn a_service_account_signs_a_request_for_a_token_and_the_token_is_kept() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/token"))
        .and(body_string_contains("grant_type=urn%3Aietf%3Aparams%3Aoauth%3Agrant-type%3Ajwt-bearer"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "ya29.token", "token_type": "Bearer", "expires_in": 3599})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let (connect, _) = new_connect();
    connect.connect_google("vertex", "sa", &service_account(&format!("{}/token", server.uri())), true).unwrap();
    let secrets = connect.secrets();
    assert!(secrets.present("vertex").unwrap());
    let both = tokio::task::spawn_blocking(move || {
        let first = secrets.get("vertex").unwrap().unwrap().expose().to_string();
        let second = secrets.get("vertex").unwrap().unwrap().expose().to_string();
        (first, second)
    })
    .await
    .unwrap();
    assert_eq!(both, ("ya29.token".to_string(), "ya29.token".to_string()), "the second read does not call the server");

    // The request that was sent holds a JWT signed with the account's key, for the right audience and scope.
    let body = String::from_utf8(server.received_requests().await.unwrap()[0].body.clone()).unwrap();
    let assertion = body.split('&').find_map(|p| p.strip_prefix("assertion=")).unwrap().to_string();
    let parts: Vec<&str> = assertion.split('.').collect();
    assert_eq!(parts.len(), 3);
    let claims: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[1]).unwrap()).unwrap();
    assert_eq!(claims["iss"], "ranzip@demo-project.iam.gserviceaccount.com");
    assert_eq!(claims["scope"], "https://www.googleapis.com/auth/cloud-platform");
    assert_eq!(claims["aud"], format!("{}/token", server.uri()));
    assert_eq!(claims["exp"].as_i64().unwrap() - claims["iat"].as_i64().unwrap(), 3600);
    let header: Value = serde_json::from_slice(&URL_SAFE_NO_PAD.decode(parts[0]).unwrap()).unwrap();
    assert_eq!(header["alg"], "RS256");
    let public = STANDARD.decode(PUBLIC_KEY_DER).unwrap();
    let signature = URL_SAFE_NO_PAD.decode(parts[2]).unwrap();
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, &public)
        .verify(format!("{}.{}", parts[0], parts[1]).as_bytes(), &signature)
        .expect("the signature verifies with the public half of the key");
}

#[tokio::test]
async fn application_default_credentials_renew_with_the_refresh_token_and_a_refusal_says_nothing_secret() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/ok"))
        .and(body_string_contains("grant_type=refresh_token"))
        .and(body_string_contains("refresh_token=1%2F%2Frefresh-secret"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "ya29.user", "token_type": "Bearer", "expires_in": 3599})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/revoked"))
        .respond_with(ResponseTemplate::new(400).set_body_json(
            json!({"error": "invalid_grant", "error_description": "Token has been expired or revoked."}),
        ))
        .mount(&server)
        .await;
    let user = |uri: &str| {
        json!({"type": "authorized_user", "client_id": "id", "client_secret": "client-secret", "refresh_token": "1//refresh-secret", "token_uri": uri}).to_string()
    };
    let (connect, _) = new_connect();
    connect.connect_google("vertex", "me", &user(&format!("{}/ok", server.uri())), true).unwrap();
    assert_eq!(read(&connect).await.unwrap().unwrap().expose(), "ya29.user");
    let (revoked, _) = new_connect();
    revoked.connect_google("vertex", "me", &user(&format!("{}/revoked", server.uri())), true).unwrap();
    let error = read(&revoked).await.unwrap_err().to_string();
    assert!(error.contains("sign in again"), "{error}");
    assert!(!error.contains("refresh-secret") && !error.contains("client-secret"), "{error}");
}

#[test]
fn the_project_and_location_cannot_change_where_the_address_goes() {
    let services = Services::embedded().unwrap();
    let service = services.get("google-vertex").unwrap();
    assert_eq!(service.provider_kind(), Some(ProviderKind::Vertex));
    let values = |project: &str, location: &str| {
        BTreeMap::from([("project".to_string(), project.to_string()), ("location".to_string(), location.to_string())])
    };
    for (project, location) in [
        ("Demo", "us-central1"),
        ("demo.project", "us-central1"),
        ("demo-project", "us central"),
        ("demo-project", "../x"),
        ("a", "us-central1"),
        ("demo-project-", "us-central1"),
        ("demo-project", ""),
    ] {
        assert!(service.provider_config(None, &values(project, location)).is_err(), "{project:?} {location:?}");
    }
    let regional = service.provider_config(None, &values("demo-project", "europe-west4")).unwrap();
    assert_eq!(
        regional.base_url.as_deref(),
        Some(
            "https://europe-west4-aiplatform.googleapis.com/v1/projects/demo-project/locations/europe-west4/endpoints/openapi"
        )
    );
    let global = service.provider_config(None, &values("demo-project", "global")).unwrap();
    assert_eq!(
        global.base_url.as_deref(),
        Some("https://aiplatform.googleapis.com/v1/projects/demo-project/locations/global/endpoints/openapi")
    );
    assert!(
        service.models_for("vertex").iter().all(|m| m.id.starts_with("google/")),
        "models are named with their publisher"
    );
}

#[tokio::test]
async fn a_call_to_vertex_carries_the_token_of_the_service_account() {
    let token = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "ya29.token", "token_type": "Bearer", "expires_in": 3599})),
        )
        .mount(&token)
        .await;
    let vertex = MockServer::start().await;
    let answer = "data: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\ndata: {\"id\":\"1\",\"model\":\"m\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\ndata: [DONE]\n\n";
    Mock::given(method("POST"))
        .and(path("/v1/projects/demo-project/locations/global/endpoints/openapi/chat/completions"))
        .and(header("authorization", "Bearer ya29.token"))
        .and(body_string_contains("google/gemini-2.5-flash"))
        .respond_with(ResponseTemplate::new(200).set_body_raw(answer, "text/event-stream"))
        .mount(&vertex)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"vertex\"\nkind = \"vertex\"\nbase_url = \"{}/v1/projects/demo-project/locations/global/endpoints/openapi\"\n\
[[model]]\nprovider = \"vertex\"\nid = \"google/gemini-2.5-flash\"\ncontext_window = 1000000\nmax_output = 64000\ntools = true\n",
        vertex.uri()
    ))
    .unwrap();
    let (connect, _) = new_connect();
    connect.connect_google("vertex", "sa", &service_account(&format!("{}/token", token.uri())), true).unwrap();
    let router = ranzip_connect::build_router(&config, &connect, None, false).unwrap();
    let request = ModelRequest {
        model: "vertex/google/gemini-2.5-flash".into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hi")],
        ..ModelRequest::default()
    };
    let response = router.generate(request, CancellationToken::new()).await.unwrap();
    assert_eq!((response.text.as_str(), response.account.as_deref()), ("ok", Some("sa")));
    let found = connect.discover(&router, &CancellationToken::new()).await;
    assert!(
        found.iter().any(|l| l.provider == "vertex" && l.models.is_ok()),
        "a provider with no listing is not an error"
    );
}
