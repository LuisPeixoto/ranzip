//! Fetching the Python module, once (ADR-0022). It is never bundled: it is 26 MB, and it is accepted only from one pinned
//! address and only if its SHA-256 is the one recorded here.

use std::sync::Arc;
use std::time::Duration;

use ranzip_net::pinned::{self, Fetch, PinError, Size};

use crate::runner::{Language, PYTHON_BYTES, PYTHON_SHA256, PYTHON_URL, Sandbox, SandboxError};

/// The only hosts a download may be redirected to (GitHub serves release files from its own storage).
fn trusted(host: &str) -> bool {
    host == "github.com" || host.ends_with(".githubusercontent.com")
}

fn failure(error: PinError) -> SandboxError {
    SandboxError::Failed(match error {
        PinError::Request { detail, .. } => format!("The download failed: {detail}"),
        PinError::Status(status) => format!("The download failed (HTTP {status})."),
        PinError::TooLarge | PinError::WrongSize | PinError::TooShort => {
            "The download is larger than the Python module should be, so it was stopped.".into()
        }
        PinError::WrongHash => {
            "What was downloaded is not the Python module Ranzip expects (its checksum differs), so it was thrown away."
                .into()
        }
        PinError::Io(error) => error.to_string(),
    })
}

impl Sandbox {
    /// Download Python into the data folder and compile it for this computer. `progress` is told how many bytes have arrived and how many are expected.
    pub async fn install_python(&self, progress: impl Fn(u64, u64) + Send + Sync) -> Result<(), SandboxError> {
        self.install_python_from(PYTHON_URL, progress).await
    }

    /// The same from another address (for tests); the checksum is still the pinned one.
    pub async fn install_python_from(
        &self,
        url: &str,
        progress: impl Fn(u64, u64) + Send + Sync,
    ) -> Result<(), SandboxError> {
        let want = Fetch {
            url,
            sha256: PYTHON_SHA256,
            size: Size::AtMost(PYTHON_BYTES + 1024),
            follow: Arc::new(|url| url.scheme() == "https" && url.host_str().is_some_and(trusted)),
            timeout: Duration::from_secs(600),
        };
        pinned::fetch(&want, &self.python_file(), &|received| progress(received, PYTHON_BYTES))
            .await
            .map_err(failure)?;
        self.prepare(Language::Python).await
    }
}
