//! Updating the catalogue of services when a person asks (ADR-0075).
//!
//! Nothing here runs by itself and nothing runs during a run: the router is built from whatever copy is on disk when it is
//! built. A downloaded catalogue is untrusted until it passes the checks of [`Services::from_bytes`] against its manifest, is
//! not older than the one in use, and its changes have been shown. It is then written beside the data, never over the copy
//! that ships.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::time::Duration;

use ranzip_providers::{HttpClient, HttpConfig, validate_base_url};
use tokio_util::sync::CancellationToken;

use crate::services::{MAX_FILE_BYTES, Manifest, Services};

/// Where the latest catalogue is published.
pub const DEFAULT_SOURCE: &str =
    "https://raw.githubusercontent.com/LuisPeixoto/ranzip/main/crates/ranzip-connect/data/";
const FILE: &str = "services.json";
const MANIFEST: &str = "services.manifest.json";
const FOLDER: &str = "services";
/// The most price changes listed in a diff.
const MAX_PRICE_CHANGES: usize = 200;

/// A price that changed.
#[derive(Clone, Debug, PartialEq)]
pub struct PriceChange {
    /// The service.
    pub service: String,
    /// The model.
    pub model: String,
    /// Output price before, per million tokens.
    pub from: Option<f64>,
    /// Output price after.
    pub to: Option<f64>,
}

/// What a new catalogue changes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Diff {
    /// Services that are new.
    pub services_added: Vec<String>,
    /// Services that are gone.
    pub services_removed: Vec<String>,
    /// How many models are new.
    pub models_added: usize,
    /// How many models are gone.
    pub models_removed: usize,
    /// Output prices that changed (the first ones, up to a limit).
    pub price_changes: Vec<PriceChange>,
    /// How many price changes there are in all.
    pub price_changes_total: usize,
}

impl Diff {
    /// True when nothing a person would notice changed.
    pub fn is_empty(&self) -> bool {
        self.services_added.is_empty()
            && self.services_removed.is_empty()
            && self.models_added == 0
            && self.models_removed == 0
            && self.price_changes_total == 0
    }
}

/// What differs between two catalogues.
pub fn diff(old: &Services, new: &Services) -> Diff {
    let models = |s: &Services| -> BTreeMap<(String, String), Option<f64>> {
        s.all()
            .iter()
            .flat_map(|svc| svc.models.iter().map(move |m| ((svc.id.clone(), m.id.clone()), m.price.map(|p| p.output))))
            .collect()
    };
    let (before, after) = (models(old), models(new));
    let ids = |s: &Services| s.all().iter().map(|x| x.id.clone()).collect::<std::collections::BTreeSet<_>>();
    let (old_ids, new_ids) = (ids(old), ids(new));
    let mut out = Diff {
        services_added: new_ids.difference(&old_ids).cloned().collect(),
        services_removed: old_ids.difference(&new_ids).cloned().collect(),
        ..Diff::default()
    };
    for key in after.keys() {
        match before.get(key) {
            None => out.models_added += 1,
            Some(from) if from != &after[key] => {
                out.price_changes_total += 1;
                if out.price_changes.len() < MAX_PRICE_CHANGES {
                    out.price_changes.push(PriceChange {
                        service: key.0.clone(),
                        model: key.1.clone(),
                        from: *from,
                        to: after[key],
                    });
                }
            }
            Some(_) => {}
        }
    }
    out.models_removed = before.keys().filter(|k| !after.contains_key(*k)).count();
    out
}

/// A catalogue that was downloaded and passed its checks, not yet kept.
#[derive(Debug)]
pub struct Pending {
    bytes: Vec<u8>,
    manifest: Manifest,
    /// The catalogue.
    pub services: Services,
    /// What it changes from the one in use.
    pub diff: Diff,
}

/// Where the updated copy lives, inside the data folder.
pub fn folder(data_dir: &Path) -> PathBuf {
    data_dir.join(FOLDER)
}

impl Services {
    /// The catalogue in use: the copy kept in the data folder when it is intact and not older than the one that ships,
    /// otherwise the one that ships. The second value says why the kept copy was not used, when there is one.
    pub fn load(data_dir: &Path) -> Result<(Services, Option<String>), String> {
        let shipped = Services::shared()?;
        let dir = folder(data_dir);
        let (file, manifest) = (dir.join(FILE), dir.join(MANIFEST));
        if !file.exists() && !manifest.exists() {
            return Ok((shipped.clone(), None));
        }
        let kept = (|| -> Result<Services, String> {
            let bytes = std::fs::read(&file).map_err(|e| format!("cannot read {}: {e}", file.display()))?;
            let text =
                std::fs::read_to_string(&manifest).map_err(|e| format!("cannot read {}: {e}", manifest.display()))?;
            let manifest: Manifest =
                serde_json::from_str(&text).map_err(|e| format!("the manifest is not valid: {e}"))?;
            Services::from_bytes(&bytes, &manifest)
        })();
        match kept {
            Ok(kept) if kept.as_of() >= shipped.as_of() => Ok((kept, None)),
            Ok(_) => Ok((
                shipped.clone(),
                Some("The kept catalogue is older than the one that ships, so the shipped one is used.".into()),
            )),
            Err(why) => {
                Ok((shipped.clone(), Some(format!("The kept catalogue was not used ({why}); the one that ships is."))))
            }
        }
    }

    /// Download the latest catalogue from `source` (a folder address holding `services.json` and its manifest), check it and
    /// say what it changes. Nothing is written. `None` means what is in use is already the newest.
    pub async fn check_for_update(
        data_dir: &Path,
        source: &str,
        cancel: &CancellationToken,
    ) -> Result<Option<Pending>, String> {
        let base = source.trim_end_matches('/');
        validate_base_url(base)?;
        let http = HttpClient::new(
            "catalogue",
            HttpConfig {
                max_body_bytes: MAX_FILE_BYTES,
                request_timeout: Duration::from_secs(60),
                stream_idle_timeout: Duration::from_secs(30),
                ..HttpConfig::default()
            },
        )?;
        let get = |name: &str| {
            let url = validate_base_url(&format!("{base}/{name}"));
            let http = http.clone();
            let cancel = cancel.clone();
            async move { http.get_text(&url?, &[], &cancel).await.map_err(|e| e.to_string()) }
        };
        let manifest_text = get(MANIFEST).await?;
        let manifest: Manifest =
            serde_json::from_str(&manifest_text).map_err(|e| format!("The downloaded manifest is not valid: {e}"))?;
        if manifest.size > MAX_FILE_BYTES {
            return Err("The downloaded catalogue is larger than the limit.".into());
        }
        let (current, _) = Services::load(data_dir)?;
        let current_hash = current_hash(&current_bytes(data_dir)?);
        if manifest.sha256 == current_hash {
            return Ok(None);
        }
        if manifest.as_of.as_str() < current.as_of() {
            return Err(format!(
                "The catalogue on offer is from {}, older than the one in use ({}). It was not taken.",
                manifest.as_of,
                current.as_of()
            ));
        }
        let body = get(FILE).await?;
        let bytes = body.into_bytes();
        let services = Services::from_bytes(&bytes, &manifest)?;
        let diff = diff(&current, &services);
        Ok(Some(Pending { bytes, manifest, services, diff }))
    }
}

/// The bytes of the catalogue in use: the kept copy when it was used, otherwise the one that ships.
fn current_bytes(data_dir: &Path) -> Result<Vec<u8>, String> {
    let (_, why) = Services::load(data_dir)?;
    let kept = folder(data_dir).join(FILE);
    if why.is_none() && kept.exists() {
        return std::fs::read(&kept).map_err(|e| e.to_string());
    }
    Ok(crate::services::embedded_bytes().to_vec())
}

fn current_hash(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

impl Pending {
    /// Keep the catalogue beside the data, replacing an earlier kept copy. The files are written whole, then moved into
    /// place, so a failure in the middle leaves the copy that was there.
    pub fn apply(&self, data_dir: &Path) -> Result<(), String> {
        let dir = folder(data_dir);
        std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
        let manifest = serde_json::to_string_pretty(&self.manifest).map_err(|e| e.to_string())?;
        for (name, content) in [(FILE, self.bytes.as_slice()), (MANIFEST, manifest.as_bytes())] {
            let temporary = dir.join(format!("{name}.tmp"));
            std::fs::write(&temporary, content).map_err(|e| format!("Cannot write {}: {e}", temporary.display()))?;
            std::fs::rename(&temporary, dir.join(name)).map_err(|e| {
                let _ = std::fs::remove_file(&temporary);
                format!("Cannot write {}: {e}", dir.join(name).display())
            })?;
        }
        Ok(())
    }
}
