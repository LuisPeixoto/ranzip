//! The two models the OCR engine runs (ADR-0048).
//!
//! Reading scanned pages needs a detection model (where the lines of text are) and a recognition model (what the letters say), about 12 MB
//! together. They are not in the program: turning on "Reading scans" fetches them once into `<home>/models/ocr/`. A model is code of a kind, the
//! parser of its file runs on whatever it is given, so nothing is loaded that does not hash to the value fixed here: a file that was swapped, cut
//! off or served by something else is refused and nothing is kept. The same check runs every time the models are loaded, so a file changed on disk
//! afterwards is not used either. The files can also be put there by hand (for a computer with no way out): the same check decides.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ranzip_memory::MemoryStack;
use ranzip_net::pinned::{self, Fetch, PinError, Size};
use url::Url;

use crate::HubError;

/// One model file: where it is fetched from and what it must be.
#[derive(Clone, Copy, Debug)]
pub struct ModelFile {
    /// The name it has on disk.
    pub name: &'static str,
    /// Where it is fetched from: `https`, or `http` for a server on this computer (tests).
    pub url: &'static str,
    /// Its SHA-256, in lowercase hex.
    pub sha256: &'static str,
    /// Its size in bytes. A body of any other size is refused without reading the rest.
    pub size: u64,
}

/// The model that finds the lines of text on a page.
pub const DETECTION: ModelFile = ModelFile {
    name: "text-detection.onnx",
    url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-detection.onnx",
    sha256: "a917b23dbd9524b465df7e922641b3ff2981623df4ded5a0234004ef2fee7cfe",
    size: 2_499_479,
};

/// The model that reads the letters of a line.
pub const RECOGNITION: ModelFile = ModelFile {
    name: "text-recognition.onnx",
    url: "https://ocrs-models.s3-accelerate.amazonaws.com/text-recognition.onnx",
    sha256: "86c145c2edb96c8caed5b1ebb8f44d706408922211451c309c625157dd6061c5",
    size: 9_713_177,
};

/// Both models, detection first.
pub const MODELS: [ModelFile; 2] = [DETECTION, RECOGNITION];

/// The two model files, in place and checked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelFiles {
    /// The detection model.
    pub detection: PathBuf,
    /// The recognition model.
    pub recognition: PathBuf,
}

/// How far a download has come, over both files.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Progress {
    /// Bytes received.
    pub done: u64,
    /// Bytes expected.
    pub total: u64,
}

/// Where the models live.
pub fn folder(home: &Path) -> PathBuf {
    home.join("models").join("ocr")
}

/// The model files, when both are in place and each is what it must be.
pub fn installed(home: &Path) -> Option<ModelFiles> {
    installed_in(&folder(home), &MODELS)
}

/// [`installed`] for a folder and a list of models (tests use their own).
pub fn installed_in(dir: &Path, models: &[ModelFile; 2]) -> Option<ModelFiles> {
    let ok = |model: &ModelFile| is_valid(&dir.join(model.name), model);
    (ok(&models[0]) && ok(&models[1]))
        .then(|| ModelFiles { detection: dir.join(models[0].name), recognition: dir.join(models[1].name) })
}

/// Whether the file is there with the size and the hash the model says.
fn is_valid(path: &Path, model: &ModelFile) -> bool {
    pinned::matches(path, model.sha256, model.size)
}

/// Whether reading scans is working.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum State {
    /// Turned off.
    Off,
    /// On, and the engine is loaded.
    Ready,
    /// On, but the model files are not there (or are not the right ones): nothing is read until they are downloaded again.
    Missing,
}

impl State {
    /// The word the screens and the command line use.
    pub fn as_str(self) -> &'static str {
        match self {
            State::Off => "off",
            State::Ready => "ready",
            State::Missing => "missing",
        }
    }
}

/// Make the memory stack read scans, or stop it, to match `on`. With `on` it loads the engine from the models in `<home>/models/ocr/`, after
/// checking them. Loading takes a moment and happens off the async threads.
pub async fn attach(stack: &MemoryStack, home: &Path, on: bool) -> Result<State, HubError> {
    if !on {
        stack.set_ocr(None);
        return Ok(State::Off);
    }
    let dir = home.to_path_buf();
    let found = tokio::task::spawn_blocking(move || installed(&dir)).await.map_err(|e| HubError::new(e.to_string()))?;
    let Some(files) = found else {
        stack.set_ocr(None);
        return Ok(State::Missing);
    };
    let reader = tokio::task::spawn_blocking(move || {
        ranzip_memory::index::ocr::OcrReader::from_files(&files.detection, &files.recognition)
    })
    .await
    .map_err(|e| HubError::new(e.to_string()))?
    .map_err(HubError::new)?;
    stack.set_ocr(Some(Arc::new(reader)));
    Ok(State::Ready)
}

/// Turn reading scans on: fetch the models if they are not there, check them and load the engine.
pub async fn enable(
    stack: &MemoryStack,
    home: &Path,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<(), HubError> {
    install(home, progress).await?;
    match attach(stack, home, true).await? {
        State::Ready => Ok(()),
        _ => Err(HubError::new("The OCR models were downloaded but could not be loaded.")),
    }
}

/// Whether the address may be fetched: `https`, or `http` for a server on this computer; no name or password in it.
fn allowed(url: &Url) -> bool {
    let loopback = match url.host() {
        Some(url::Host::Domain(name)) => name.eq_ignore_ascii_case("localhost"),
        Some(url::Host::Ipv4(ip)) => ip.is_loopback(),
        Some(url::Host::Ipv6(ip)) => ip.is_loopback(),
        None => return false,
    };
    (url.scheme() == "https" || (url.scheme() == "http" && loopback))
        && url.username().is_empty()
        && url.password().is_none()
}

/// Fetch the models into `<home>/models/ocr/`, unless they are there already, and check them.
pub async fn install(home: &Path, progress: &(dyn Fn(Progress) + Send + Sync)) -> Result<ModelFiles, HubError> {
    install_into(&folder(home), &MODELS, progress).await
}

/// [`install`] for a folder and a list of models (tests use their own).
pub async fn install_into(
    dir: &Path,
    models: &[ModelFile; 2],
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<ModelFiles, HubError> {
    let total: u64 = models.iter().map(|m| m.size).sum();
    if let Some(files) = installed_in(dir, models) {
        progress(Progress { done: total, total });
        return Ok(files);
    }
    for model in models {
        let url = Url::parse(model.url).map_err(|_| HubError::new("The address of an OCR model is not valid."))?;
        if !allowed(&url) {
            return Err(HubError::new("The OCR models must be fetched over https."));
        }
    }
    tokio::fs::create_dir_all(dir)
        .await
        .map_err(|e| HubError::new(format!("The folder for the OCR models could not be made: {e}.")))?;
    let mut done = 0u64;
    for model in models {
        let target = dir.join(model.name);
        if is_valid(&target, model) {
            done += model.size;
            progress(Progress { done, total });
            continue;
        }
        fetch(model, &target, done, total, progress).await?;
        done += model.size;
    }
    installed_in(dir, models).ok_or_else(|| HubError::new("The OCR models were downloaded but could not be read back."))
}

/// Download one model next to its place, check it and move it there. A failure leaves nothing behind.
async fn fetch(
    model: &ModelFile,
    target: &Path,
    before: u64,
    total: u64,
    progress: &(dyn Fn(Progress) + Send + Sync),
) -> Result<(), HubError> {
    let want = Fetch {
        url: model.url,
        sha256: model.sha256,
        size: Size::Exact(model.size),
        follow: Arc::new(allowed),
        timeout: Duration::from_secs(900),
    };
    pinned::fetch(&want, target, &|received| progress(Progress { done: before + received, total })).await.map_err(
        |error| match error {
            PinError::Request { reason, .. } => {
                HubError::new(format!("The OCR model {} could not be downloaded: {reason}.", model.name))
            }
            PinError::Status(status) => HubError::new(format!(
                "The OCR model {} could not be downloaded: the server answered {status}.",
                model.name
            )),
            PinError::Io(error) => HubError::new(format!("The OCR model {} could not be saved: {error}.", model.name)),
            mismatch => wrong(model, &mismatch.to_string()),
        },
    )
}

fn wrong(model: &ModelFile, why: &str) -> HubError {
    HubError::new(format!(
        "The file downloaded for the OCR model {} is not the one Ranzip expects ({why}). Nothing was kept.",
        model.name
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pinned_values_have_the_shape_of_a_sha256_and_a_size() {
        for model in MODELS {
            assert_eq!(model.sha256.len(), 64, "{}", model.name);
            assert!(model.sha256.chars().all(|c| c.is_ascii_hexdigit() && !c.is_ascii_uppercase()), "{}", model.name);
            assert!(model.size > 1_000_000 && model.size < 50_000_000, "{}", model.name);
            assert!(model.url.starts_with("https://") && model.url.ends_with(model.name), "{}", model.name);
        }
        assert_ne!(DETECTION.sha256, RECOGNITION.sha256);
    }

    #[test]
    fn only_https_or_this_computer_may_be_fetched() {
        let ok = |s: &str| allowed(&Url::parse(s).unwrap());
        assert!(ok("https://models.example.com/a.onnx"));
        assert!(ok("http://127.0.0.1:9/a.onnx"));
        assert!(ok("http://localhost/a.onnx"));
        assert!(ok("http://[::1]/a.onnx"));
        assert!(!ok("http://models.example.com/a.onnx"));
        assert!(!ok("ftp://127.0.0.1/a.onnx"));
        assert!(!ok("file:///etc/passwd"));
        assert!(!ok("https://user:pass@models.example.com/a.onnx"));
        assert!(!ok("http://127.0.0.1.example.com/a.onnx"));
    }
}
