//! The files of a skill's packages (ADR-0064): fetched from their pinned address into `<home>/packages/<sha256>`, checked each
//! time they are used, and unpacked into a fresh folder for each run, so nothing a run reads can have changed since it was
//! checked. Only plain files are unpacked, inside the folder they are unpacked into, up to fixed limits.

use std::collections::HashSet;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use ranzip_core::{Ecosystem, SkillPackage};
use ranzip_net::pinned::{self, Fetch, Size};
use serde_json::Value;
use url::Url;

use super::library::{SkillError, check_path};
use super::lock::FILE_HOSTS;

/// The most bytes all the packages of one run may unpack to.
pub const MAX_UNPACKED_BYTES: u64 = 200 * 1024 * 1024;
/// The most files they may unpack to.
pub const MAX_UNPACKED_FILES: usize = 10_000;
/// The most bytes of one unpacked file.
pub const MAX_UNPACKED_FILE: u64 = 40 * 1024 * 1024;

fn invalid(what: impl Into<String>) -> SkillError {
    SkillError::Invalid(what.into())
}

fn io(error: impl std::fmt::Display) -> SkillError {
    SkillError::Io(error.to_string())
}

/// Where package files are kept, and which hosts they may come from.
#[derive(Clone, Debug)]
pub struct PackageFiles {
    root: PathBuf,
    hosts: Vec<String>,
}

/// The folders a run's packages were unpacked into.
#[derive(Debug)]
pub struct Unpacked {
    /// Python modules, to put on the path.
    pub python: Option<PathBuf>,
    /// npm packages, each in its folder.
    pub node_modules: Option<PathBuf>,
    /// One module per npm package, named as it is imported.
    pub shims: Option<PathBuf>,
}

impl PackageFiles {
    /// Files kept under `root`, fetched from the registries' file hosts.
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into(), hosts: FILE_HOSTS.iter().map(|h| h.to_string()).collect() }
    }

    /// Also accept files from `host`, such as a loopback server in a test.
    pub fn trusting(mut self, host: &str) -> Self {
        self.hosts.push(host.to_string());
        self
    }

    /// Where the file of a package is kept.
    pub fn path(&self, package: &SkillPackage) -> PathBuf {
        self.root.join(&package.sha256)
    }

    /// Whether every package file is here and still what was pinned.
    pub fn present(&self, packages: &[SkillPackage]) -> bool {
        packages.iter().all(|p| pinned::matches(&self.path(p), &p.sha256, p.size))
    }

    fn allows(hosts: &[String], url: &Url) -> bool {
        let host = url.host_str().unwrap_or_default();
        let loopback = matches!(host, "127.0.0.1" | "localhost" | "[::1]");
        hosts.iter().any(|h| h == host) && (url.scheme() == "https" || loopback)
    }

    /// Fetch the files that are not here yet. Each is kept only when it is exactly what was pinned.
    pub async fn fetch(&self, packages: &[SkillPackage]) -> Result<(), SkillError> {
        for package in packages {
            if pinned::matches(&self.path(package), &package.sha256, package.size) {
                continue;
            }
            let said = format!("{} {}", package.name, package.version);
            let url = Url::parse(&package.url).map_err(|_| invalid(format!("The address of {said} is not valid.")))?;
            if !Self::allows(&self.hosts, &url) {
                return Err(invalid(format!(
                    "{said} is not fetched: files come only from {}.",
                    FILE_HOSTS.join(" and ")
                )));
            }
            let hosts = self.hosts.clone();
            let want = Fetch {
                url: &package.url,
                sha256: &package.sha256,
                size: Size::Exact(package.size),
                follow: Arc::new(move |u| Self::allows(&hosts, u)),
                timeout: Duration::from_secs(600),
            };
            pinned::fetch(&want, &self.path(package), &|_| {})
                .await
                .map_err(|e| invalid(format!("{said} could not be downloaded: {e}.")))?;
        }
        Ok(())
    }

    /// Delete the files no kept skill names. Returns how many were removed.
    pub fn gc(&self, keep: &HashSet<String>) -> Result<usize, SkillError> {
        let Ok(entries) = std::fs::read_dir(&self.root) else { return Ok(0) };
        let mut removed = 0;
        for entry in entries.flatten() {
            let name = entry.file_name().to_string_lossy().into_owned();
            if !keep.contains(&name) && entry.path().is_file() {
                std::fs::remove_file(entry.path()).map_err(io)?;
                removed += 1;
            }
        }
        Ok(removed)
    }

    /// Check every file against its pin and unpack it into `dest`.
    pub fn unpack(&self, packages: &[SkillPackage], dest: &Path) -> Result<Unpacked, SkillError> {
        let mut budget = Budget::default();
        let mut out = Unpacked { python: None, node_modules: None, shims: None };
        let mut done = HashSet::new();
        for package in packages {
            if !done.insert((package.ecosystem.as_str(), package.name.clone())) {
                continue;
            }
            let path = self.path(package);
            if !pinned::matches(&path, &package.sha256, package.size) {
                return Err(invalid(format!(
                    "The file of {} {} is not here or has changed. Approve the skill again to fetch it.",
                    package.name, package.version
                )));
            }
            match package.ecosystem {
                Ecosystem::Pypi => {
                    let target = out.python.get_or_insert_with(|| dest.join("python")).clone();
                    unzip(&path, &target, &mut budget)?;
                }
                Ecosystem::Npm => {
                    let modules = out.node_modules.get_or_insert_with(|| dest.join("node_modules")).clone();
                    let shims = out.shims.get_or_insert_with(|| dest.join("shims")).clone();
                    let folder = modules.join(&package.name);
                    untar(&path, &folder, &mut budget)?;
                    shim(&package.name, &folder, &shims)?;
                }
            }
        }
        Ok(out)
    }
}

#[derive(Default)]
struct Budget {
    files: usize,
    bytes: u64,
}

impl Budget {
    /// Write one file, bounded whatever the archive says its size is.
    fn write(&mut self, source: &mut dyn Read, dest: &Path, name: &str) -> Result<(), SkillError> {
        self.files += 1;
        if self.files > MAX_UNPACKED_FILES {
            return Err(invalid("The packages unpack to too many files."));
        }
        if let Some(parent) = dest.parent() {
            std::fs::create_dir_all(parent).map_err(io)?;
        }
        let mut file = std::fs::File::create(dest).map_err(io)?;
        let mut written = 0u64;
        let mut buffer = vec![0u8; 64 * 1024];
        loop {
            let n = source.read(&mut buffer).map_err(|e| invalid(format!("“{name}” could not be unpacked: {e}")))?;
            if n == 0 {
                return Ok(());
            }
            written += n as u64;
            self.bytes += n as u64;
            if written > MAX_UNPACKED_FILE || self.bytes > MAX_UNPACKED_BYTES {
                return Err(invalid("The packages unpack to more than they may."));
            }
            file.write_all(&buffer[..n]).map_err(io)?;
        }
    }
}

fn unzip(archive: &Path, dest: &Path, budget: &mut Budget) -> Result<(), SkillError> {
    let file = std::fs::File::open(archive).map_err(io)?;
    let mut zip = zip::ZipArchive::new(std::io::BufReader::new(file))
        .map_err(|e| invalid(format!("A wheel is not a readable zip file: {e}")))?;
    for index in 0..zip.len() {
        let mut entry = zip.by_index(index).map_err(|e| invalid(format!("A wheel is damaged: {e}")))?;
        let Some(enclosed) = entry.enclosed_name() else {
            return Err(invalid("A wheel has an entry with an unsafe path."));
        };
        let rel =
            enclosed.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect::<Vec<_>>().join("/");
        if entry.is_dir() || rel.is_empty() {
            continue;
        }
        if entry.unix_mode().is_some_and(|mode| mode & 0o170000 == 0o120000) {
            return Err(invalid(format!("“{rel}” is a link inside a wheel. Links are not followed.")));
        }
        check_path(&rel)?;
        budget.write(&mut entry, &dest.join(&rel), &rel)?;
    }
    Ok(())
}

fn untar(archive: &Path, dest: &Path, budget: &mut Budget) -> Result<(), SkillError> {
    let file = std::fs::File::open(archive).map_err(io)?;
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(std::io::BufReader::new(file)));
    let entries = tar.entries().map_err(|e| invalid(format!("A tarball is damaged: {e}")))?;
    for entry in entries {
        let mut entry = entry.map_err(|e| invalid(format!("A tarball is damaged: {e}")))?;
        let kind = entry.header().entry_type();
        if kind.is_dir() || matches!(kind, tar::EntryType::XGlobalHeader | tar::EntryType::XHeader) {
            continue;
        }
        let path = entry.path().map_err(|e| invalid(format!("A tarball has an unreadable path: {e}")))?;
        let path = path.to_string_lossy().replace('\\', "/");
        if !kind.is_file() {
            return Err(invalid(format!("“{path}” in a tarball is not a plain file. Links are not followed.")));
        }
        // npm puts everything under one folder, usually `package/`.
        let Some((_, rel)) = path.split_once('/') else { continue };
        check_path(rel)?;
        budget.write(&mut entry, &dest.join(rel), rel)?;
    }
    Ok(())
}

/// Where a package's module is, from its `package.json`. Only ES modules can be imported in the sandbox.
fn entry_point(manifest: &Value) -> Option<String> {
    fn pick(value: &Value, depth: u8) -> Option<String> {
        match value {
            Value::String(path) => Some(path.clone()),
            Value::Array(options) => options.iter().find_map(|v| pick(v, depth)),
            Value::Object(map) if depth < 6 => {
                if let Some(root) = map.get(".") {
                    return pick(root, depth + 1);
                }
                ["import", "browser", "default"].iter().find_map(|key| map.get(*key).and_then(|v| pick(v, depth + 1)))
            }
            _ => None,
        }
    }
    if let Some(exports) = manifest.get("exports") {
        return pick(exports, 0);
    }
    if let Some(module) = manifest.get("module").and_then(Value::as_str) {
        return Some(module.to_string());
    }
    let main = manifest.get("main").and_then(Value::as_str).unwrap_or("index.js");
    let esm = manifest.get("type").and_then(Value::as_str) == Some("module") || main.ends_with(".mjs");
    esm.then(|| main.to_string())
}

/// Write the module that `import "name"` loads: a re-export of the package's own entry.
fn shim(name: &str, folder: &Path, shims: &Path) -> Result<(), SkillError> {
    let manifest = std::fs::read(folder.join("package.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .ok_or_else(|| invalid(format!("{name} has no readable package.json.")))?;
    let entry = entry_point(&manifest)
        .map(|e| e.trim_start_matches("./").to_string())
        .ok_or_else(|| invalid(format!("{name} is not an ES module, so it cannot be imported in the sandbox.")))?;
    check_path(&entry)?;
    if !folder.join(&entry).is_file() {
        return Err(invalid(format!("{name} names an entry it does not hold: {entry}.")));
    }
    let target = serde_json::to_string(&format!("/packages/node_modules/{name}/{entry}")).unwrap_or_default();
    let path = shims.join(name);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(io)?;
    }
    std::fs::write(
        path,
        format!("export * from {target};\nimport * as all from {target};\nexport default all.default;\n"),
    )
    .map_err(io)
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn the_entry_of_a_package_is_its_es_module() {
        let cases = [
            (json!({"exports": "./index.js"}), Some("./index.js")),
            (json!({"exports": {".": {"import": "./esm.js", "require": "./cjs.js"}}}), Some("./esm.js")),
            (json!({"exports": {"default": {"default": "./d.js"}}}), Some("./d.js")),
            (json!({"module": "m.js", "main": "c.js"}), Some("m.js")),
            (json!({"type": "module", "main": "x.js"}), Some("x.js")),
            (json!({"main": "x.mjs"}), Some("x.mjs")),
            (json!({"main": "x.js"}), None),
            (json!({"exports": {"require": "./c.js"}}), None),
        ];
        for (manifest, expected) in cases {
            assert_eq!(entry_point(&manifest).as_deref(), expected, "{manifest}");
        }
    }
}
