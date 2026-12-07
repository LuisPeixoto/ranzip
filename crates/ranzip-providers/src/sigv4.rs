//! AWS Signature Version 4, for the requests Ranzip makes to Amazon Bedrock (ADR-0077).
//!
//! Pure: the date is given, nothing is read from the environment, and the result is the three headers to send. The code is
//! checked against the signature in AWS's own test suite (`get-vanilla`) and against requests of the shape Bedrock takes.

use hmac::{Hmac, Mac};
use sha2::{Digest, Sha256};

type HmacSha256 = Hmac<Sha256>;

/// What signs a request.
#[derive(Clone)]
pub struct AwsCredentials {
    /// The access key id.
    pub access_key_id: String,
    /// The secret access key.
    pub secret_access_key: String,
    /// The session token of temporary credentials.
    pub session_token: Option<String>,
}

impl std::fmt::Debug for AwsCredentials {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("AwsCredentials(***)")
    }
}

/// The headers that carry a signature.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Signed {
    /// `Authorization`.
    pub authorization: String,
    /// `X-Amz-Date`.
    pub amz_date: String,
    /// `X-Amz-Security-Token`, for temporary credentials.
    pub security_token: Option<String>,
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn hmac(key: &[u8], data: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(key).expect("HMAC takes a key of any length");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

/// Percent-encode everything but the unreserved characters. `keep_slash` leaves `/` for the path.
fn encode(text: &str, keep_slash: bool) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            b'/' if keep_slash => out.push('/'),
            other => out.push_str(&format!("%{other:02X}")),
        }
    }
    out
}

/// Sign a request. `path` is the path exactly as it is sent (already percent-encoded once); `query` the decoded pairs; `host`
/// the `Host` header's value, with the port when it is not the default. `amz_date` is `YYYYMMDDTHHMMSSZ`.
#[allow(clippy::too_many_arguments)]
pub fn sign(
    credentials: &AwsCredentials,
    method: &str,
    host: &str,
    path: &str,
    query: &[(String, String)],
    body: &[u8],
    region: &str,
    service: &str,
    amz_date: &str,
) -> Signed {
    let date = &amz_date[..8];
    let mut headers: Vec<(&str, String)> = vec![("host", host.to_string()), ("x-amz-date", amz_date.to_string())];
    if let Some(token) = &credentials.session_token {
        headers.push(("x-amz-security-token", token.clone()));
    }
    headers.sort_by(|a, b| a.0.cmp(b.0));
    let canonical_headers: String = headers.iter().map(|(k, v)| format!("{k}:{}\n", v.trim())).collect();
    let signed_headers = headers.iter().map(|(k, _)| *k).collect::<Vec<_>>().join(";");
    let mut pairs: Vec<(String, String)> = query.iter().map(|(k, v)| (encode(k, false), encode(v, false))).collect();
    pairs.sort();
    let canonical_query = pairs.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("&");
    // Every service but S3 encodes the path a second time.
    let canonical_path = encode(path, true);
    let canonical = format!(
        "{method}\n{canonical_path}\n{canonical_query}\n{canonical_headers}\n{signed_headers}\n{}",
        hex(&Sha256::digest(body))
    );
    let scope = format!("{date}/{region}/{service}/aws4_request");
    let to_sign = format!("AWS4-HMAC-SHA256\n{amz_date}\n{scope}\n{}", hex(&Sha256::digest(canonical.as_bytes())));
    let key = hmac(
        &hmac(&hmac(&hmac(format!("AWS4{}", credentials.secret_access_key).as_bytes(), date), region), service),
        "aws4_request",
    );
    let signature = hex(&hmac(&key, &to_sign));
    Signed {
        authorization: format!(
            "AWS4-HMAC-SHA256 Credential={}/{scope}, SignedHeaders={signed_headers}, Signature={signature}",
            credentials.access_key_id
        ),
        amz_date: amz_date.to_string(),
        security_token: credentials.session_token.clone(),
    }
}

/// `YYYYMMDDTHHMMSSZ` for a time given in seconds since the epoch.
pub fn amz_date(epoch_seconds: i64) -> String {
    let days = epoch_seconds.div_euclid(86_400);
    let secs = epoch_seconds.rem_euclid(86_400);
    // Civil date from days since 1970-01-01 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let year = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = if month <= 2 { year + 1 } else { year };
    format!("{year:04}{month:02}{day:02}T{:02}{:02}{:02}Z", secs / 3600, secs % 3600 / 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn example() -> AwsCredentials {
        AwsCredentials {
            access_key_id: "AKIDEXAMPLE".into(),
            secret_access_key: "wJalrXUtnFEMI/K7MDENG+bPxRfiCYEXAMPLEKEY".into(),
            session_token: None,
        }
    }

    #[test]
    fn it_matches_the_get_vanilla_request_of_the_aws_test_suite() {
        let signed =
            sign(&example(), "GET", "example.amazonaws.com", "/", &[], b"", "us-east-1", "service", "20150830T123600Z");
        assert_eq!(
            signed.authorization,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20150830/us-east-1/service/aws4_request, SignedHeaders=host;x-amz-date, Signature=5fa00fa31553b73ebf1942676e86291e8372ff2a2260956d9b8aae1d763fbf31"
        );
    }

    // The next two were produced by a second, independent implementation written in Python.
    #[test]
    fn a_bedrock_call_with_a_colon_in_the_model_id_and_a_session_token_is_signed_the_same_as_the_reference() {
        let credentials = AwsCredentials { session_token: Some("TOKEN123".into()), ..example() };
        let body = br#"{"messages":[{"role":"user","content":[{"text":"hi"}]}]}"#;
        let signed = sign(
            &credentials,
            "POST",
            "bedrock-runtime.us-east-1.amazonaws.com",
            "/model/anthropic.claude-3-5-sonnet-20241022-v2%3A0/converse-stream",
            &[],
            body,
            "us-east-1",
            "bedrock",
            "20260101T000000Z",
        );
        assert_eq!(
            signed.authorization,
            "AWS4-HMAC-SHA256 Credential=AKIDEXAMPLE/20260101/us-east-1/bedrock/aws4_request, SignedHeaders=host;x-amz-date;x-amz-security-token, Signature=0e1873241b72d42589d578574b1a79ffeddef4204f33326cccab0056c73f64dd"
        );
        assert_eq!(signed.security_token.as_deref(), Some("TOKEN123"));
    }

    #[test]
    fn query_parameters_are_sorted_and_encoded() {
        let signed = sign(
            &example(),
            "GET",
            "bedrock.eu-west-1.amazonaws.com",
            "/foundation-models",
            &[("byOutputModality".into(), "TEXT".into()), ("byInferenceType".into(), "ON_DEMAND".into())],
            b"",
            "eu-west-1",
            "bedrock",
            "20260101T000000Z",
        );
        assert!(
            signed
                .authorization
                .ends_with("Signature=56929183b784fd0d3f6b49bd2a1a41d34fd9c48346ce1ef4cc71ae5af9da5c57")
        );
    }

    #[test]
    fn the_secret_never_shows_in_debug_output_and_dates_are_formatted_in_utc() {
        assert_eq!(format!("{:?}", example()), "AwsCredentials(***)");
        assert_eq!(amz_date(0), "19700101T000000Z");
        assert_eq!(amz_date(1_440_938_160), "20150830T123600Z");
        assert_eq!(amz_date(1_767_225_600), "20260101T000000Z");
        assert_eq!(amz_date(951_782_400 + 86_399), "20000229T235959Z", "a leap day");
    }
}
