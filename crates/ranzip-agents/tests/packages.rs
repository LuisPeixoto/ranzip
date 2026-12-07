//! Package files are unpacked only inside their folder, only as plain files, and only up to the limits; and they are fetched only
//! from the registries' hosts.

use std::io::Write;

use ranzip_agents::skills::install::{MAX_UNPACKED_FILE, PackageFiles};
use ranzip_core::{Ecosystem, SkillPackage};
use sha2::{Digest, Sha256};

fn hex(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn package(ecosystem: Ecosystem, name: &str, bytes: &[u8]) -> SkillPackage {
    let file = if ecosystem == Ecosystem::Pypi { "x-1-py3-none-any.whl" } else { "x-1.tgz" };
    SkillPackage {
        ecosystem,
        name: name.into(),
        version: "1".into(),
        size: bytes.len() as u64,
        sha256: hex(bytes),
        url: format!("https://files.pythonhosted.org/{file}"),
    }
}

/// Unpack `bytes` as the only package of a run; its error, which must not leave anything outside the run's folder.
fn refused(ecosystem: Ecosystem, bytes: Vec<u8>) -> String {
    let home = tempfile::tempdir().unwrap();
    let files = PackageFiles::new(home.path().join("packages"));
    let package = package(ecosystem, "x", &bytes);
    std::fs::create_dir_all(home.path().join("packages")).unwrap();
    std::fs::write(files.path(&package), &bytes).unwrap();
    let run = home.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    let error = files.unpack(&[package], &run).unwrap_err().to_string();
    assert!(!home.path().join("escaped").exists() && !run.join("escaped").exists(), "{error}");
    error
}

fn wheel(entries: &[(&str, &[u8])]) -> Vec<u8> {
    let mut zip = zip::ZipWriter::new(std::io::Cursor::new(Vec::new()));
    let options = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        zip.start_file(*name, options).unwrap();
        zip.write_all(bytes).unwrap();
    }
    zip.finish().unwrap().into_inner()
}

fn tgz(build: impl FnOnce(&mut tar::Builder<flate2::write::GzEncoder<Vec<u8>>>)) -> Vec<u8> {
    let mut tar = tar::Builder::new(flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default()));
    build(&mut tar);
    tar.into_inner().unwrap().finish().unwrap()
}

/// A tar entry whose name is written as it is, however unsafe (the builder would refuse it).
fn raw_entry(tar: &mut tar::Builder<flate2::write::GzEncoder<Vec<u8>>>, name: &str) {
    let mut header = tar::Header::new_gnu();
    header.as_old_mut().name[..name.len()].copy_from_slice(name.as_bytes());
    header.set_size(1);
    header.set_mode(0o644);
    header.set_cksum();
    tar.append(&header, &b"x"[..]).unwrap();
}

#[test]
fn nothing_is_unpacked_outside_its_folder() {
    let error = refused(Ecosystem::Pypi, wheel(&[("../../escaped", b"x")]));
    assert!(error.contains("unsafe path"), "{error}");
    let error = refused(Ecosystem::Npm, tgz(|t| raw_entry(t, "package/../../escaped")));
    assert!(error.contains("not allowed"), "{error}");
}

#[test]
fn links_are_not_followed() {
    let error = refused(
        Ecosystem::Npm,
        tgz(|t| {
            let mut header = tar::Header::new_gnu();
            header.set_entry_type(tar::EntryType::Symlink);
            header.set_size(0);
            t.append_link(&mut header, "package/link", "/etc/passwd").unwrap();
        }),
    );
    assert!(error.contains("not a plain file"), "{error}");
}

#[test]
fn a_file_larger_than_it_may_be_stops_the_unpacking() {
    let big = vec![0u8; MAX_UNPACKED_FILE as usize + 1];
    let error = refused(Ecosystem::Pypi, wheel(&[("big.bin", &big)]));
    assert!(error.contains("more than they may"), "{error}");
}

#[test]
fn a_package_that_is_not_an_es_module_is_not_importable() {
    let manifest = b"{\"name\":\"x\",\"main\":\"index.js\"}";
    let error = refused(
        Ecosystem::Npm,
        tgz(|t| {
            let mut header = tar::Header::new_gnu();
            header.set_size(manifest.len() as u64);
            header.set_mode(0o644);
            header.set_cksum();
            t.append_data(&mut header, "package/package.json", &manifest[..]).unwrap();
        }),
    );
    assert!(error.contains("not an ES module"), "{error}");
}

#[tokio::test]
async fn files_are_fetched_only_from_the_registries() {
    let home = tempfile::tempdir().unwrap();
    let files = PackageFiles::new(home.path());
    for url in ["https://evil.example.com/x-1.tgz", "http://registry.npmjs.org/x/-/x-1.tgz"] {
        let mut wanted = package(Ecosystem::Npm, "x", b"x");
        wanted.url = url.into();
        let error = files.fetch(&[wanted]).await.unwrap_err().to_string();
        assert!(error.contains("files come only from"), "{url}: {error}");
    }
}
