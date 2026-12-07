//! AWS credentials for Bedrock: profiles, single sign-on and a web identity. Refusals first.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use ranzip_connect::{Connect, ConnectError, Services, WebIdentity, parse_ini};
use ranzip_core::Secret;
use ranzip_providers::bedrock::Credential;
use ranzip_providers::secrets::MemoryStore;
use ranzip_providers::sigv4::AwsCredentials;
use ranzip_providers::{EnvStore, ProviderKind};
use ranzip_store::SqliteAccountStore;
use serde_json::json;
use wiremock::matchers::{header, method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn new_connect() -> Connect {
    Connect::new(
        SqliteAccountStore::open_in_memory().unwrap(),
        Arc::new(MemoryStore::new()),
        EnvStore::with_reader(Arc::new(|_| None)),
    )
}

async fn read(connect: &Connect) -> Result<Option<Secret>, ranzip_providers::secrets::SecretError> {
    let secrets = connect.secrets();
    tokio::task::spawn_blocking(move || secrets.get("bedrock")).await.unwrap()
}

fn keys_of(secret: &Secret) -> AwsCredentials {
    match Credential::from_secret(secret).unwrap() {
        Credential::Keys(keys) => keys,
        Credential::Bearer(_) => panic!("expected access keys"),
    }
}

fn aws_dir(config: &str, credentials: &str) -> tempfile::TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("config"), config).unwrap();
    std::fs::write(dir.path().join("credentials"), credentials).unwrap();
    dir
}

#[test]
fn bad_names_roles_regions_and_keys_are_refused_and_make_no_account() {
    let connect = new_connect();
    for profile in ["", "a b", "x/../y", &"a".repeat(65)] {
        assert!(
            matches!(
                connect.connect_aws_profile("bedrock", "p", profile, false, None, true),
                Err(ConnectError::Invalid(_))
            ),
            "{profile:?}"
        );
    }
    for role in ["not-an-arn", "arn:aws:iam::1:role/a b", &format!("arn:{}", "a".repeat(2050))] {
        assert!(
            connect
                .connect_aws_web_identity(
                    "bedrock",
                    "w",
                    &WebIdentity { role_arn: role, token_file: Path::new("/t"), region: "us-east-1", sts_url: None },
                    true
                )
                .is_err(),
            "{role:?}"
        );
    }
    assert!(
        connect
            .connect_aws_web_identity(
                "bedrock",
                "w",
                &WebIdentity {
                    role_arn: "arn:aws:iam::1:role/r",
                    token_file: Path::new("/t"),
                    region: "US EAST",
                    sts_url: None
                },
                true
            )
            .is_err()
    );
    let spaced = AwsCredentials { access_key_id: "AK ID".into(), secret_access_key: "x".into(), session_token: None };
    assert!(connect.connect_aws_keys("bedrock", "k", &spaced, true).is_err());
    assert!(connect.list(None).unwrap().is_empty());
}

#[test]
fn the_ini_reader_handles_profiles_comments_and_the_profile_prefix() {
    let text = "# a comment\n[default]\nregion = us-east-1\n\n[profile work]\n; another\naws_access_key_id = AKIA\nSSO_Role_Name=r\n[sso-session corp]\nsso_region = eu-west-1\n";
    let parsed = parse_ini(text);
    assert_eq!(parsed["default"]["region"], "us-east-1");
    assert_eq!(parsed["work"]["aws_access_key_id"], "AKIA");
    assert_eq!(parsed["work"]["sso_role_name"], "r", "keys are lower-cased");
    assert_eq!(parsed["sso-session corp"]["sso_region"], "eu-west-1");
    assert!(parse_ini("key = outside any section\n").is_empty());
}

#[tokio::test]
async fn a_profile_that_runs_a_program_or_assumes_a_role_or_is_missing_is_not_used() {
    let dir = aws_dir(
        "[profile runs]\ncredential_process = /usr/bin/some-tool --json\n[profile assumes]\nrole_arn = arn:aws:iam::1:role/r\nsource_profile = default\n[profile empty]\nregion = us-east-1\n",
        "",
    );
    for (profile, expected) in [
        ("runs", "credential_process"),
        ("assumes", "assumes a role"),
        ("empty", "no access keys"),
        ("ghost", "is not in"),
    ] {
        let connect = new_connect();
        connect.connect_aws_profile("bedrock", "p", profile, false, Some(dir.path()), true).unwrap();
        let error = read(&connect).await.unwrap_err();
        assert!(error.to_string().contains(expected), "{profile}: {error}");
        assert!(!error.to_string().contains("/usr/bin/some-tool") || profile == "runs", "{error}");
    }
}

#[tokio::test]
async fn a_profile_with_keys_yields_them_and_only_that_profile_is_read() {
    let dir = aws_dir(
        "[profile work]\nregion = us-east-1\n",
        "[work]\naws_access_key_id = AKIAWORK\naws_secret_access_key = secret-work\naws_session_token = tok\n[personal]\naws_access_key_id = AKIAHOME\naws_secret_access_key = secret-home\n",
    );
    let connect = new_connect();
    connect.connect_aws_profile("bedrock", "work", "work", false, Some(dir.path()), true).unwrap();
    let keys = keys_of(&read(&connect).await.unwrap().unwrap());
    assert_eq!((keys.access_key_id.as_str(), keys.session_token.as_deref()), ("AKIAWORK", Some("tok")));
}

#[tokio::test]
async fn single_sign_on_exchanges_the_cached_token_and_refuses_an_expired_or_missing_one() {
    let portal = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/federation/credentials"))
        .and(query_param("role_name", "Dev"))
        .and(query_param("account_id", "123456789012"))
        .and(header("x-amz-sso_bearer_token", "SSO-ACCESS-TOKEN"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"roleCredentials": {
            "accessKeyId": "ASIASSO", "secretAccessKey": "sso-secret", "sessionToken": "sso-session", "expiration": 4_102_444_800_000i64}})))
        .mount(&portal)
        .await;
    let config = "[profile dev]\nsso_session = corp\nsso_account_id = 123456789012\nsso_role_name = Dev\n[sso-session corp]\nsso_start_url = https://corp.awsapps.com/start\nsso_region = us-east-1\n";
    let dir = aws_dir(config, "");
    let cache = dir.path().join("sso").join("cache");
    let token = |expires: &str, url: &str| {
        json!({"startUrl": url, "accessToken": "SSO-ACCESS-TOKEN", "expiresAt": expires, "region": "us-east-1"})
            .to_string()
    };
    let connect = new_connect();
    connect.connect_aws_sso_at("bedrock", "dev", "dev", Some(dir.path()), &portal.uri(), true).unwrap();

    // No cache at all, then an expired token, then one for another start address: none is usable.
    assert!(read(&connect).await.unwrap_err().to_string().contains("aws sso login"));
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("a.json"), token("2020-01-01T00:00:00Z", "https://corp.awsapps.com/start")).unwrap();
    std::fs::write(cache.join("b.json"), token("2999-01-01T00:00:00Z", "https://other.awsapps.com/start")).unwrap();
    assert!(read(&connect).await.unwrap_err().to_string().contains("expired"));
    assert_eq!(portal.received_requests().await.unwrap().len(), 0, "nothing was sent without a usable sign-in");

    // A valid token for the profile's address: the keys of the role come back.
    std::fs::write(cache.join("c.json"), token("2999-01-01T00:00:00Z", "https://corp.awsapps.com/start")).unwrap();
    let keys = keys_of(&read(&connect).await.unwrap().unwrap());
    assert_eq!((keys.access_key_id.as_str(), keys.session_token.as_deref()), ("ASIASSO", Some("sso-session")));
}

#[tokio::test]
async fn single_sign_on_refused_by_the_portal_is_an_error_without_the_token() {
    let portal = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(
            ResponseTemplate::new(401).set_body_json(json!({"message": "Session token not found or invalid"})),
        )
        .mount(&portal)
        .await;
    let dir = aws_dir(
        "[profile dev]\nsso_start_url = https://c.awsapps.com/start\nsso_region = us-east-1\nsso_account_id = 1\nsso_role_name = R\n",
        "",
    );
    let cache = dir.path().join("sso").join("cache");
    std::fs::create_dir_all(&cache).unwrap();
    std::fs::write(cache.join("a.json"), json!({"startUrl": "https://c.awsapps.com/start", "accessToken": "TOP-SECRET-TOKEN", "expiresAt": "2999-01-01T00:00:00Z"}).to_string()).unwrap();
    let connect = new_connect();
    connect.connect_aws_sso_at("bedrock", "dev", "dev", Some(dir.path()), &portal.uri(), true).unwrap();
    let error = read(&connect).await.unwrap_err();
    assert!(error.to_string().contains("401"), "{error}");
    assert!(!error.to_string().contains("TOP-SECRET-TOKEN"), "{error}");
}

#[tokio::test]
async fn a_web_identity_is_exchanged_for_temporary_keys_and_the_token_is_in_no_error() {
    let sts = MockServer::start().await;
    Mock::given(method("POST"))
        .and(wiremock::matchers::body_string_contains("Action=AssumeRoleWithWebIdentity"))
        .and(wiremock::matchers::body_string_contains("WebIdentityToken=the-web-identity-token"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"AssumeRoleWithWebIdentityResponse": {"AssumeRoleWithWebIdentityResult": {"Credentials": {
            "AccessKeyId": "ASIAWEB", "SecretAccessKey": "web-secret", "SessionToken": "web-session", "Expiration": 4_102_444_800.0}}}})))
        .mount(&sts)
        .await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("token");
    std::fs::write(&file, "the-web-identity-token\n").unwrap();
    let connect = new_connect();
    connect
        .connect_aws_web_identity(
            "bedrock",
            "web",
            &WebIdentity {
                role_arn: "arn:aws:iam::1:role/r",
                token_file: &file,
                region: "us-east-1",
                sts_url: Some(&sts.uri()),
            },
            true,
        )
        .unwrap();
    let keys = keys_of(&read(&connect).await.unwrap().unwrap());
    assert_eq!((keys.access_key_id.as_str(), keys.session_token.as_deref()), ("ASIAWEB", Some("web-session")));

    // An empty token file, and a service that refuses: neither error holds the token.
    std::fs::write(&file, "").unwrap();
    let other = new_connect();
    other
        .connect_aws_web_identity(
            "bedrock",
            "web",
            &WebIdentity {
                role_arn: "arn:aws:iam::1:role/r",
                token_file: &file,
                region: "us-east-1",
                sts_url: Some(&sts.uri()),
            },
            true,
        )
        .unwrap();
    assert!(read(&other).await.unwrap_err().to_string().contains("empty"));
    let refusing = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({"Error": {"Message": "Not authorized"}})))
        .mount(&refusing)
        .await;
    std::fs::write(&file, "the-web-identity-token").unwrap();
    let third = new_connect();
    third
        .connect_aws_web_identity(
            "bedrock",
            "web",
            &WebIdentity {
                role_arn: "arn:aws:iam::1:role/r",
                token_file: &file,
                region: "us-east-1",
                sts_url: Some(&refusing.uri()),
            },
            true,
        )
        .unwrap();
    let error = read(&third).await.unwrap_err();
    assert!(error.to_string().contains("403") && !error.to_string().contains("the-web-identity-token"), "{error}");
}

#[test]
fn the_bedrock_service_makes_a_provider_with_its_region_and_refuses_other_regions() {
    let services = Services::embedded().unwrap();
    let service = services.get("amazon-bedrock").unwrap();
    assert_eq!(service.provider_kind(), Some(ProviderKind::Bedrock));
    for hostile in ["US-EAST-1", "us east", "../x", "a.b", "", "x"] {
        let values = BTreeMap::from([("region".to_string(), hostile.to_string())]);
        assert!(service.provider_config(None, &values).is_err(), "{hostile:?}");
    }
    let values = BTreeMap::from([("region".to_string(), "eu-west-1".to_string())]);
    let config = service.provider_config(None, &values).unwrap();
    assert_eq!(config.region.as_deref(), Some("eu-west-1"));
    assert_eq!(config.base_url.as_deref(), Some("https://bedrock-runtime.eu-west-1.amazonaws.com"));
    let china = BTreeMap::from([("region".to_string(), "cn-north-1".to_string())]);
    assert_eq!(
        service.provider_config(None, &china).unwrap().base_url.as_deref(),
        Some("https://bedrock-runtime.cn-north-1.amazonaws.com.cn")
    );
}
