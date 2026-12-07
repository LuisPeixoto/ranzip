//! Fetching a file that is accepted only if it is exactly the one pinned: its size and SHA-256 (ADR-0022, ADR-0048, ADR-0064).
//!
//! The body is written to a `.part` file next to its place and moved there only once it matched, so a failure, a wrong file or a
//! server that sends too much leaves nothing behind. The caller says which redirects may be followed; the first address is its
//! own to check. A server on this computer is reached directly, never through the system's proxy.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use reqwest::Url;
use reqwest::redirect::Policy;
use sha2::{Digest, Sha256};
use tokio::io::AsyncWriteExt;

/// How large the file may be.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// Exactly this many bytes.
    Exact(u64),
    /// At most this many; the hash decides the rest.
    AtMost(u64),
}

impl Size {
    fn limit(self) -> u64 {
        match self {
            Size::Exact(n) | Size::AtMost(n) => n,
        }
    }
}

/// Whether a redirect to an address may be followed.
pub type Follow = Arc<dyn Fn(&Url) -> bool + Send + Sync>;

/// What to fetch and what it must be.
#[derive(Clone)]
pub struct Fetch<'a> {
    /// Where from.
    pub url: &'a str,
    /// Its SHA-256 in lowercase hex.
    pub sha256: &'a str,
    /// Its size.
    pub size: Size,
    /// Which redirects may be followed (at most five).
    pub follow: Follow,
    /// How long the whole transfer may take.
    pub timeout: Duration,
}

/// Why a file could not be fetched. No address is ever part of a message: it can carry a token behind a proxy.
#[derive(Debug, thiserror::Error)]
pub enum PinError {
    /// The request failed before or during the transfer.
    #[error("{reason}")]
    Request {
        /// In words.
        reason: &'static str,
        /// The library's own description, without the address.
        detail: String,
    },
    /// The server answered something else.
    #[error("the server answered {0}")]
    Status(u16),
    /// The server said the file is another size.
    #[error("it is not the size expected")]
    WrongSize,
    /// More arrived than may.
    #[error("it is larger than expected")]
    TooLarge,
    /// Less arrived than must.
    #[error("it is shorter than expected")]
    TooShort,
    /// The content differs from what was pinned.
    #[error("its SHA-256 is not the one that is fixed for it")]
    WrongHash,
    /// It could not be kept.
    #[error("{0}")]
    Io(#[from] std::io::Error),
}

fn request_error(error: reqwest::Error) -> PinError {
    let reason = if error.is_timeout() {
        "it took too long"
    } else if error.is_connect() {
        "the server could not be reached"
    } else if error.is_redirect() {
        "it was sent somewhere that is not allowed"
    } else {
        "the connection failed"
    };
    PinError::Request { reason, detail: error.without_url().to_string() }
}

fn on_this_computer(url: &Url) -> bool {
    match url.host_str() {
        Some(host) => {
            let host = host.trim_start_matches('[').trim_end_matches(']');
            host.eq_ignore_ascii_case("localhost") || host.parse::<std::net::IpAddr>().is_ok_and(|ip| ip.is_loopback())
        }
        None => false,
    }
}

/// Ask for `url`, following only the redirects `follow` allows, and give back a successful answer.
async fn get(url: &str, follow: Follow, timeout: Duration) -> Result<reqwest::Response, PinError> {
    // Installed once; an error means one is already there.
    let _ = rustls::crypto::ring::default_provider().install_default();
    let url =
        Url::parse(url).map_err(|e| PinError::Request { reason: "the address is not valid", detail: e.to_string() })?;
    let builder = reqwest::Client::builder()
        .connect_timeout(Duration::from_secs(15))
        .timeout(timeout)
        .user_agent(concat!("ranzip/", env!("CARGO_PKG_VERSION")))
        .redirect(Policy::custom(move |attempt| {
            if attempt.previous().len() < 5 && follow(attempt.url()) {
                attempt.follow()
            } else {
                attempt.error("the download was sent somewhere Ranzip does not trust")
            }
        }));
    let builder = if on_this_computer(&url) { builder.no_proxy() } else { builder };
    let client = builder.build().map_err(request_error)?;
    let response = client.get(url).send().await.map_err(request_error)?;
    if !response.status().is_success() {
        return Err(PinError::Status(response.status().as_u16()));
    }
    Ok(response)
}

/// Read at most `max` bytes from `url`, such as a registry's description of a package. Nothing is written.
pub async fn download(url: &str, follow: Follow, max: u64) -> Result<Vec<u8>, PinError> {
    let mut response = get(url, follow, Duration::from_secs(120)).await?;
    if response.content_length().is_some_and(|n| n > max) {
        return Err(PinError::TooLarge);
    }
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        if body.len() as u64 + chunk.len() as u64 > max {
            return Err(PinError::TooLarge);
        }
        body.extend_from_slice(&chunk);
    }
    Ok(body)
}

/// Where the transfer is written while it arrives.
fn partial(dest: &Path) -> PathBuf {
    let mut name = dest.file_name().unwrap_or_default().to_os_string();
    name.push(".part");
    dest.with_file_name(name)
}

/// Fetch `want` into `dest`. `progress` is told how many bytes have arrived. Nothing is left at `dest` or beside it unless the
/// file matched.
pub async fn fetch(want: &Fetch<'_>, dest: &Path, progress: &(dyn Fn(u64) + Send + Sync)) -> Result<(), PinError> {
    let mut response = get(want.url, want.follow.clone(), want.timeout).await?;
    if let Size::Exact(size) = want.size
        && response.content_length().is_some_and(|n| n != size)
    {
        return Err(PinError::WrongSize);
    }
    if let Some(parent) = dest.parent() {
        tokio::fs::create_dir_all(parent).await?;
    }
    let part = partial(dest);
    let written = write(&mut response, want, &part, progress).await;
    let kept = match written {
        Ok(()) => tokio::fs::rename(&part, dest).await.map_err(PinError::from),
        Err(error) => Err(error),
    };
    if kept.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    kept
}

async fn write(
    response: &mut reqwest::Response,
    want: &Fetch<'_>,
    part: &Path,
    progress: &(dyn Fn(u64) + Send + Sync),
) -> Result<(), PinError> {
    let mut file = tokio::fs::File::create(part).await?;
    let mut hasher = Sha256::new();
    let mut received = 0u64;
    while let Some(chunk) = response.chunk().await.map_err(request_error)? {
        received += chunk.len() as u64;
        if received > want.size.limit() {
            return Err(PinError::TooLarge);
        }
        hasher.update(&chunk);
        file.write_all(&chunk).await?;
        progress(received);
    }
    file.flush().await?;
    if let Size::Exact(size) = want.size
        && received != size
    {
        return Err(PinError::TooShort);
    }
    let found: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if found != want.sha256 {
        return Err(PinError::WrongHash);
    }
    Ok(())
}

/// Whether the file at `path` is a plain file with this size and SHA-256. Reads at most one byte more than the size. Used each
/// time a fetched file is about to be used, so one changed on disk is not.
pub fn matches(path: &Path, sha256: &str, size: u64) -> bool {
    let Ok(file) = std::fs::File::open(path) else { return false };
    let Ok(meta) = file.metadata() else { return false };
    if !meta.is_file() || meta.len() != size {
        return false;
    }
    let mut hasher = Sha256::new();
    let mut limited = file.take(size + 1);
    let mut buffer = vec![0u8; 64 * 1024];
    let mut read = 0u64;
    loop {
        match limited.read(&mut buffer) {
            Ok(0) => break,
            Ok(n) => {
                read += n as u64;
                hasher.update(&buffer[..n]);
            }
            Err(_) => return false,
        }
    }
    let found: String = hasher.finalize().iter().map(|b| format!("{b:02x}")).collect();
    read == size && found == sha256
}
