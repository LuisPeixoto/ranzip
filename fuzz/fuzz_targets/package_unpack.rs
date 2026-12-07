//! A skill's package file, as bytes from a registry: unpacking a wheel or an npm tarball must not panic, and nothing may be
//! written outside the run's own folder.
#![no_main]
use libfuzzer_sys::fuzz_target;
use sha2::{Digest, Sha256};
use ranzip_agents::skills::install::PackageFiles;
use ranzip_core::{Ecosystem, SkillPackage};

fuzz_target!(|data: &[u8]| {
    let Some((first, bytes)) = data.split_first() else { return };
    let (ecosystem, file) =
        if first % 2 == 0 { (Ecosystem::Pypi, "x-1-py3-none-any.whl") } else { (Ecosystem::Npm, "x-1.tgz") };
    let sha256: String = Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let package = SkillPackage {
        ecosystem,
        name: "x".into(),
        version: "1".into(),
        size: bytes.len() as u64,
        sha256,
        url: format!("https://files.pythonhosted.org/{file}"),
    };
    let home = tempfile::tempdir().unwrap();
    let files = PackageFiles::new(home.path().join("packages"));
    std::fs::create_dir_all(home.path().join("packages")).unwrap();
    std::fs::write(files.path(&package), bytes).unwrap();
    let run = home.path().join("run");
    std::fs::create_dir_all(&run).unwrap();
    let _ = files.unpack(&[package], &run);
    let mut top: Vec<_> = std::fs::read_dir(home.path()).unwrap().map(|e| e.unwrap().file_name()).collect();
    top.sort();
    assert_eq!(top, ["packages", "run"], "something was written beside the run's folder");
});
