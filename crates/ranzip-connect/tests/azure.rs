//! Azure: the resource name, service principal tokens and the Azure CLI. Refusals first.

use std::collections::BTreeMap;
use std::sync::Arc;

use ranzip_connect::{Connect, ConnectError, EntraApp, Services};
use ranzip_core::{ExecutionId, Message, ModelGateway, ModelRequest, Secret};
use ranzip_providers::secrets::{MemoryStore, SecretStore};
use ranzip_providers::{EnvStore, ProviderKind, ProvidersConfig};
use ranzip_store::SqliteAccountStore;
use serde_json::json;
use tokio_util::sync::CancellationToken;
use wiremock::matchers::{body_string_contains, header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

const JWT: &str = "eyJhbGciOiJSUzI1NiJ9.eyJhdWQiOiJ4In0.c2lnbmF0dXJl";

fn new_connect() -> (Connect, Arc<MemoryStore>) {
    let keychain = Arc::new(MemoryStore::new());
    let connect = Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        keychain.clone(),
        EnvStore::with_reader(Arc::new(|_| None)),
    );
    (connect, keychain)
}

fn secret(text: &str) -> Secret {
    Secret::new(text)
}

#[test]
fn bad_tenants_applications_and_authorities_are_refused() {
    let (connect, _) = new_connect();
    let try_with = |tenant: &str, client: &str, authority: Option<&str>| {
        connect.connect_entra(
            "az",
            "sp",
            &EntraApp { tenant, client_id: client, authority },
            &secret("client-secret-0123"),
            true,
        )
    };
    for tenant in ["", "evil.com/../x", "a b", "-lead", "a..b", "x/y"] {
        assert!(
            matches!(try_with(tenant, "11111111-2222-3333-4444-555555555555", None), Err(ConnectError::Invalid(_))),
            "{tenant:?}"
        );
    }
    for client in ["", "a b", "x/y", &"a".repeat(65)] {
        assert!(
            matches!(try_with("contoso.onmicrosoft.com", client, None), Err(ConnectError::Invalid(_))),
            "{client:?}"
        );
    }
    for authority in ["http://login.example.com", "ftp://x", "not a url"] {
        assert!(
            matches!(try_with("contoso", "app-id", Some(authority)), Err(ConnectError::Invalid(_))),
            "{authority:?}"
        );
    }
    assert!(
        connect
            .connect_entra(
                "az",
                "sp",
                &EntraApp { tenant: "contoso", client_id: "app-id", authority: None },
                &secret("has a space"),
                true
            )
            .is_err()
    );
    assert!(connect.list(None).unwrap().is_empty(), "nothing was made");
}

#[tokio::test]
async fn a_token_endpoint_that_refuses_or_misbehaves_is_an_error_without_the_secret() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/contoso/oauth2/v2.0/token"))
        .respond_with(
            ResponseTemplate::new(401)
                .set_body_json(json!({"error": "invalid_client", "error_description": "wrong secret"})),
        )
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/mac/oauth2/v2.0/token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": "x", "token_type": "MAC", "expires_in": 3600})),
        )
        .mount(&server)
        .await;
    let (connect, _) = new_connect();
    connect
        .connect_entra(
            "az",
            "refused",
            &EntraApp { tenant: "contoso", client_id: "app-id", authority: Some(&server.uri()) },
            &secret("client-secret-0123456789"),
            true,
        )
        .unwrap();
    let secrets = connect.secrets();
    let error = tokio::task::spawn_blocking(move || secrets.get("az")).await.unwrap().unwrap_err();
    let text = error.to_string();
    assert!(text.contains("invalid_client"), "{text}");
    assert!(!text.contains("client-secret-0123456789"), "the secret stays out of the message");

    let (connect, _) = new_connect();
    connect
        .connect_entra(
            "az",
            "mac",
            &EntraApp { tenant: "mac", client_id: "app-id", authority: Some(&server.uri()) },
            &secret("client-secret-0123456789"),
            true,
        )
        .unwrap();
    let secrets = connect.secrets();
    let error = tokio::task::spawn_blocking(move || secrets.get("az")).await.unwrap().unwrap_err();
    assert!(error.to_string().contains("not a bearer token"), "{error}");
}

#[tokio::test]
async fn a_service_principal_is_exchanged_for_a_token_once_and_the_token_is_kept() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/contoso.onmicrosoft.com/oauth2/v2.0/token"))
        .and(body_string_contains("grant_type=client_credentials"))
        .and(body_string_contains("client_id=app-id"))
        .and(body_string_contains("client_secret=client-secret-0123456789"))
        .and(body_string_contains("scope=https%3A%2F%2Fcognitiveservices.azure.com%2F.default"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": JWT, "token_type": "Bearer", "expires_in": 3600})),
        )
        .expect(1)
        .mount(&server)
        .await;
    let (connect, keychain) = new_connect();
    let account = connect
        .connect_entra(
            "az",
            "sp",
            &EntraApp { tenant: "contoso.onmicrosoft.com", client_id: "app-id", authority: Some(&server.uri()) },
            &secret("client-secret-0123456789"),
            true,
        )
        .unwrap();
    assert!(keychain.get(&account.id).unwrap().is_some(), "the client secret is in the keychain");
    let secrets = connect.secrets();
    assert!(secrets.present("az").unwrap(), "asking whether it is there does not call the server");
    assert_eq!(server.received_requests().await.unwrap().len(), 0);
    let first = secrets.clone();
    let token = tokio::task::spawn_blocking(move || {
        let a = first.get("az").unwrap().unwrap().expose().to_string();
        let b = first.get("az").unwrap().unwrap().expose().to_string();
        (a, b)
    })
    .await
    .unwrap();
    assert_eq!(token, (JWT.to_string(), JWT.to_string()));
    // `expect(1)` checks on drop that the second read did not call the server again.
}

#[tokio::test]
async fn a_call_to_azure_carries_the_token_of_the_service_principal() {
    let token_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/contoso/oauth2/v2.0/token"))
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_json(json!({"access_token": JWT, "token_type": "Bearer", "expires_in": 3600})),
        )
        .mount(&token_server)
        .await;
    let azure = MockServer::start().await;
    let answer = "data: {\"id\":\"1\",\"model\":\"d\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"ok\"},\"finish_reason\":null}]}\n\n\
data: {\"id\":\"1\",\"model\":\"d\",\"choices\":[{\"index\":0,\"delta\":{},\"finish_reason\":\"stop\"}],\"usage\":{\"prompt_tokens\":1,\"completion_tokens\":1}}\n\n\
data: [DONE]\n\n";
    Mock::given(method("POST"))
        .and(path("/openai/v1/chat/completions"))
        .and(header("authorization", format!("Bearer {JWT}").as_str()))
        .respond_with(ResponseTemplate::new(200).set_body_raw(answer, "text/event-stream"))
        .mount(&azure)
        .await;
    let config = ProvidersConfig::parse(&format!(
        "[[provider]]\nname = \"az\"\nkind = \"azure\"\nbase_url = \"{}/openai/v1\"\n\
[[model]]\nprovider = \"az\"\nid = \"dep\"\ncontext_window = 128000\nmax_output = 16000\ntools = true\n",
        azure.uri()
    ))
    .unwrap();
    let (connect, _) = new_connect();
    connect
        .connect_entra(
            "az",
            "sp",
            &EntraApp { tenant: "contoso", client_id: "app-id", authority: Some(&token_server.uri()) },
            &secret("client-secret-0123456789"),
            true,
        )
        .unwrap();
    let router = ranzip_connect::build_router(&config, &connect, None, false).unwrap();
    let request = ModelRequest {
        model: "az/dep".into(),
        execution_id: ExecutionId::new(),
        messages: vec![Message::user("hi")],
        ..ModelRequest::default()
    };
    let response = router.generate(request, CancellationToken::new()).await.unwrap();
    assert_eq!(response.text, "ok");
    assert_eq!(response.account.as_deref(), Some("sp"));
}

#[test]
fn the_azure_cli_is_a_command_that_has_to_be_approved_first() {
    let (connect, _) = new_connect();
    match connect.connect_azure_cli("az", "cli", false, true) {
        Err(ConnectError::NeedsApproval { command, .. }) => {
            assert!(command.starts_with("az account get-access-token"), "{command}");
            assert!(command.contains("https://cognitiveservices.azure.com"));
        }
        other => panic!("expected an approval to be asked, got {other:?}"),
    }
    assert!(connect.list(None).unwrap().is_empty());
    let account = connect.connect_azure_cli("az", "cli", true, true).unwrap();
    assert_eq!(account.method, "command");
}

#[test]
fn the_resource_name_cannot_change_where_the_address_goes() {
    let services = Services::embedded().unwrap();
    for id in ["azure", "azure-cognitive-services"] {
        let service = services.get(id).unwrap();
        assert_eq!(service.provider_kind(), Some(ProviderKind::Azure));
        for hostile in ["evil.com", "a/b", "a@b", "a b", "x.y", "-lead", "", &"a".repeat(64)] {
            let values = BTreeMap::from([("resource".to_string(), hostile.to_string())]);
            assert!(service.provider_config(None, &values).is_err(), "{id}: {hostile:?}");
        }
    }
    let values = BTreeMap::from([("resource".to_string(), "my-resource".to_string())]);
    assert_eq!(
        services.get("azure").unwrap().provider_config(None, &values).unwrap().base_url.as_deref(),
        Some("https://my-resource.openai.azure.com/openai/v1")
    );
    assert_eq!(
        services.get("azure-cognitive-services").unwrap().provider_config(None, &values).unwrap().base_url.as_deref(),
        Some("https://my-resource.cognitiveservices.azure.com/openai/v1")
    );
}
