//! The packages a skill declares (ADR-0064): one line each in the `dependencies` list of `SKILL.md`.
//!
//! ```yaml
//! dependencies:
//!   - pypi pypdf==5.1.0 304123 3f9a… https://files.pythonhosted.org/packages/…/pypdf-5.1.0-py3-none-any.whl
//!   - npm nanoid==5.0.9 12000 c4d1… https://registry.npmjs.org/nanoid/-/nanoid-5.0.9.tgz
//! ```
//!
//! A line without the size, hash and address is a requirement still to be locked (`ranzip skill lock`). Everything is checked
//! strictly: what is written here decides what is fetched and run.

use ranzip_core::{Ecosystem, SkillPackage};

/// The most packages one skill may declare.
pub const MAX_PACKAGES: usize = 30;
/// The most bytes of one package file.
pub const MAX_PACKAGE_BYTES: u64 = 50 * 1024 * 1024;
/// Names a JavaScript package may not have: they are the sandbox's own folders and the engine's built-in modules.
const RESERVED_NPM: [&str; 8] = ["work", "skill", "workspace", "packages", "tmp", "std", "os", "bjson"];

/// One line of `dependencies`: a package, and its pin once locked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Requirement {
    /// Where it comes from.
    pub ecosystem: Ecosystem,
    /// Its name.
    pub name: String,
    /// The exact version.
    pub version: String,
    /// The size, SHA-256 and address of its file, once locked.
    pub pin: Option<(u64, String, String)>,
}

impl Requirement {
    /// The line as `SKILL.md` writes it.
    pub fn line(&self) -> String {
        let mut out = format!("{} {}=={}", self.ecosystem.as_str(), self.name, self.version);
        if let Some((size, sha256, url)) = &self.pin {
            out.push_str(&format!(" {size} {sha256} {url}"));
        }
        out
    }

    /// The pinned package, when it is locked.
    pub fn package(&self) -> Option<SkillPackage> {
        self.pin.as_ref().map(|(size, sha256, url)| SkillPackage {
            ecosystem: self.ecosystem,
            name: self.name.clone(),
            version: self.version.clone(),
            size: *size,
            sha256: sha256.clone(),
            url: url.clone(),
        })
    }
}

/// A Python package's name as registries compare it: lowercase, with runs of `-`, `_` and `.` as one `-`.
pub fn normal_pypi(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut dash = false;
    for c in name.chars() {
        if matches!(c, '-' | '_' | '.') {
            dash = true;
            continue;
        }
        if dash && !out.is_empty() {
            out.push('-');
        }
        dash = false;
        out.push(c.to_ascii_lowercase());
    }
    out
}

fn valid_name(ecosystem: Ecosystem, name: &str) -> bool {
    match ecosystem {
        Ecosystem::Pypi => {
            let ok = |c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-');
            (1..=100).contains(&name.len())
                && name.chars().all(ok)
                && name.starts_with(|c: char| c.is_ascii_alphanumeric())
                && name.ends_with(|c: char| c.is_ascii_alphanumeric())
        }
        Ecosystem::Npm => {
            let part = |p: &str| {
                !p.is_empty()
                    && !p.starts_with(['.', '_'])
                    && p.chars()
                        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '.' | '_' | '~'))
            };
            let shape = match name.strip_prefix('@') {
                Some(scoped) => scoped.split_once('/').is_some_and(|(scope, rest)| part(scope) && part(rest)),
                None => part(name),
            };
            shape && name.len() <= 214 && !RESERVED_NPM.contains(&name)
        }
    }
}

fn valid_version(version: &str) -> bool {
    (1..=60).contains(&version.len())
        && version.starts_with(|c: char| c.is_ascii_digit())
        && version.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '+' | '!' | '-'))
}

/// Read one line of `dependencies`.
pub fn parse_requirement(line: &str) -> Result<Requirement, String> {
    let bad = |why: &str| Err(format!("The dependency “{line}” is not valid: {why}."));
    let words: Vec<&str> = line.split_whitespace().collect();
    let (ecosystem, spec) = match words.first().copied() {
        Some("pypi") => (Ecosystem::Pypi, words.get(1)),
        Some("npm") => (Ecosystem::Npm, words.get(1)),
        _ => return bad("it starts with `pypi` or `npm`"),
    };
    let Some((name, version)) = spec.and_then(|s| s.split_once("==")) else {
        return bad("write name==version");
    };
    if !valid_name(ecosystem, name) {
        return bad("the name is not a package name that can be used here");
    }
    if !valid_version(version) {
        return bad("the version must be exact, such as 1.2.3");
    }
    let pin = match words.len() {
        2 => None,
        5 => {
            let Ok(size) = words[2].parse::<u64>() else { return bad("the size is a number of bytes") };
            if size == 0 || size > MAX_PACKAGE_BYTES {
                return bad("a package file is at most 50 MB");
            }
            let sha256 = words[3];
            if sha256.len() != 64 || !sha256.chars().all(|c| c.is_ascii_digit() || ('a'..='f').contains(&c)) {
                return bad("the SHA-256 is 64 lowercase hex digits");
            }
            let url = words[4];
            if url.len() > 500 || !url.starts_with("https://") || url.contains(['?', '#', '@', '\\']) {
                return bad("the address is a plain https address");
            }
            let file = url.rsplit('/').next().unwrap_or_default();
            let suffix = if ecosystem == Ecosystem::Pypi { ".whl" } else { ".tgz" };
            if !file.ends_with(suffix) || file.len() > 200 || file.contains("..") {
                return bad("the address ends in the package's wheel or tarball");
            }
            Some((size, sha256.to_string(), url.to_string()))
        }
        _ => return bad("after name==version come the size, the SHA-256 and the address, or nothing"),
    };
    Ok(Requirement { ecosystem, name: name.to_string(), version: version.to_string(), pin })
}

/// Check a whole list: no more than the limit, and one entry per package (a Python package with native code may have one wheel
/// per kind of computer).
pub fn check_list(requirements: &[Requirement]) -> Result<(), String> {
    if requirements.len() > MAX_PACKAGES * 2 {
        return Err(format!("A skill declares at most {MAX_PACKAGES} packages."));
    }
    let key = |r: &Requirement| match r.ecosystem {
        Ecosystem::Pypi => (r.ecosystem, normal_pypi(&r.name)),
        Ecosystem::Npm => (r.ecosystem, r.name.clone()),
    };
    let mut seen: std::collections::HashMap<_, Vec<&Requirement>> = Default::default();
    for requirement in requirements {
        seen.entry(key(requirement)).or_default().push(requirement);
    }
    if seen.len() > MAX_PACKAGES {
        return Err(format!("A skill declares at most {MAX_PACKAGES} packages."));
    }
    for entries in seen.values() {
        let native = |r: &&Requirement| r.package().is_some_and(|p| p.is_native());
        let files: std::collections::HashSet<_> = entries.iter().map(|r| r.pin.as_ref().map(|p| p.2.clone())).collect();
        let one_version = entries.iter().all(|r| r.version == entries[0].version);
        if entries.len() > 1 && !(entries.iter().all(native) && files.len() == entries.len() && one_version) {
            return Err(format!("The package {} is declared twice.", entries[0].name));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

    fn locked(eco: &str, spec: &str, url: &str) -> String {
        format!("{eco} {spec} 100 {SHA} {url}")
    }

    #[test]
    fn a_locked_and_an_unlocked_line_read_back_as_written() {
        let line = locked("pypi", "pypdf==5.1.0", "https://files.pythonhosted.org/p/pypdf-5.1.0-py3-none-any.whl");
        let read = parse_requirement(&line).unwrap();
        assert_eq!((read.name.as_str(), read.version.as_str()), ("pypdf", "5.1.0"));
        assert_eq!(read.line(), line);
        assert!(!read.package().unwrap().is_native());
        let open = parse_requirement("npm @sindresorhus/is==7.0.0").unwrap();
        assert!(open.pin.is_none() && open.package().is_none());
        assert_eq!(open.line(), "npm @sindresorhus/is==7.0.0");
    }

    #[test]
    fn a_wheel_for_one_system_is_native() {
        let url = "https://files.pythonhosted.org/p/pillow-11.0.0-cp312-cp312-manylinux_2_28_x86_64.whl";
        assert!(parse_requirement(&locked("pypi", "pillow==11.0.0", url)).unwrap().package().unwrap().is_native());
    }

    #[test]
    fn anything_unclear_or_dangerous_is_refused() {
        let good = "https://files.pythonhosted.org/p/a-1-py3-none-any.whl";
        for line in [
            "gem rails==1.0".to_string(),
            "pypi a>=1.0".to_string(),
            "pypi a==latest".to_string(),
            "pypi ../a==1.0".to_string(),
            "npm Upper==1.0".to_string(),
            "npm work==1.0".to_string(),
            "npm @scope==1.0".to_string(),
            format!("pypi a==1.0 100 {SHA}"),
            format!("pypi a==1.0 0 {SHA} {good}"),
            format!("pypi a==1.0 999999999 {SHA} {good}"),
            format!("pypi a==1.0 100 {} {good}", SHA.to_uppercase()),
            format!("pypi a==1.0 100 {SHA} http://files.pythonhosted.org/a-1-py3-none-any.whl"),
            format!("pypi a==1.0 100 {SHA} https://user@files.pythonhosted.org/a-1-py3-none-any.whl"),
            format!("pypi a==1.0 100 {SHA} https://files.pythonhosted.org/a-1.tar.gz"),
            format!("npm a==1.0 100 {SHA} {good}"),
        ] {
            assert!(parse_requirement(&line).is_err(), "{line}");
        }
    }

    #[test]
    fn a_package_is_declared_once_except_native_wheels_for_two_computers() {
        let wheel = |arch: &str| {
            let url = format!("https://files.pythonhosted.org/p/x-1-cp312-cp312-manylinux_2_28_{arch}.whl");
            parse_requirement(&locked("pypi", "x==1", &url)).unwrap()
        };
        check_list(&[wheel("x86_64"), wheel("aarch64")]).unwrap();
        assert!(check_list(&[wheel("x86_64"), wheel("x86_64")]).is_err());
        let pure = parse_requirement("pypi Py_PDF==5.1.0").unwrap();
        assert!(check_list(&[pure.clone(), parse_requirement("pypi py-pdf==5.1.0").unwrap()]).is_err());
    }
}
