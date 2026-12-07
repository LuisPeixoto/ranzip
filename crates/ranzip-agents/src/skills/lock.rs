//! Locking a skill's dependencies (ADR-0064): ask the registry about each exact version, pin its file, size and SHA-256, and refuse
//! anything the packages need that the skill does not list.
//!
//! Python packages come as wheels: one for any computer when there is one, else the Linux wheels for the two kinds of processor a
//! container runs on. npm packages come as their tarball, checked against the registry's own SHA-512, and one that runs scripts
//! when it is installed is refused. Nothing is built from source, and nothing is run while locking.

use std::collections::BTreeSet;
use std::sync::Arc;

use base64::Engine;
use ranzip_core::Ecosystem;
use ranzip_net::pinned::{self, Follow};
use serde_json::Value;
use sha2::{Digest, Sha256, Sha512};

use super::packages::{MAX_PACKAGE_BYTES, Requirement, check_list, normal_pypi, parse_requirement};

/// The most a registry's description of one version may be.
const MAX_METADATA: u64 = 4 * 1024 * 1024;

/// Where packages are looked up and fetched from.
#[derive(Clone, Debug)]
pub struct Registries {
    /// The Python Package Index.
    pub pypi: String,
    /// The npm registry.
    pub npm: String,
}

impl Default for Registries {
    fn default() -> Self {
        Self { pypi: "https://pypi.org".into(), npm: "https://registry.npmjs.org".into() }
    }
}

/// The only hosts a package file may be on.
pub const FILE_HOSTS: [&str; 2] = ["files.pythonhosted.org", "registry.npmjs.org"];

/// Follow redirects only to the registries and their file hosts, over https.
pub fn follow_registries() -> Follow {
    Arc::new(|url| {
        url.scheme() == "https" && url.host_str().is_some_and(|host| host == "pypi.org" || FILE_HOSTS.contains(&host))
    })
}

fn describe(error: pinned::PinError) -> String {
    error.to_string()
}

async fn metadata(url: &str) -> Result<Value, String> {
    let body = pinned::download(url, follow_registries(), MAX_METADATA).await.map_err(describe)?;
    serde_json::from_slice(&body).map_err(|_| "the registry's answer is not what was expected".to_string())
}

fn pinned_line(r: &Requirement, size: u64, sha256: &str, url: &str) -> Result<Requirement, String> {
    let locked = Requirement { pin: Some((size, sha256.to_string(), url.to_string())), ..r.clone() };
    // Held to the same rules as a line a person wrote, and to the hosts files may come from.
    let locked = parse_requirement(&locked.line())?;
    let host = url.strip_prefix("https://").and_then(|rest| rest.split('/').next()).unwrap_or_default();
    if !FILE_HOSTS.contains(&host) {
        return Err(format!("{} is served from {host}, which is not a place files are fetched from.", r.name));
    }
    Ok(locked)
}

/// What a package needs: names, as the registry writes them.
struct Locked {
    lines: Vec<Requirement>,
    needs: Vec<String>,
}

// ---------------------------------------------------------------------------------------------------------------------
// Python

fn wheel_tags(file: &str) -> Option<(&str, &str, &str)> {
    let stem = file.strip_suffix(".whl")?;
    let mut parts = stem.rsplitn(4, '-');
    let platform = parts.next()?;
    let abi = parts.next()?;
    let python = parts.next()?;
    Some((python, abi, platform))
}

/// Whether a wheel runs on CPython 3.12.
fn runs_on_312(python: &str, abi: &str) -> bool {
    let minor = |tag: &str| tag.strip_prefix("cp3").and_then(|m| m.parse::<u32>().ok());
    python.split('.').any(|tag| {
        (tag == "cp312" && abi.split('.').any(|a| matches!(a, "cp312" | "abi3" | "none")))
            || (abi == "abi3" && minor(tag).is_some_and(|m| m <= 12))
            || (abi == "none" && matches!(tag, "py3" | "py312"))
    })
}

fn file_of(url: &Value) -> Option<(&str, &str, u64, &str)> {
    let file = url["filename"].as_str()?;
    let address = url["url"].as_str()?;
    let size = url["size"].as_u64()?;
    let sha = url["digests"]["sha256"].as_str()?;
    (url["packagetype"] == "bdist_wheel" && url["yanked"] != Value::Bool(true)).then_some((file, address, size, sha))
}

async fn lock_pypi(r: &Requirement, registries: &Registries) -> Result<Locked, String> {
    let info = metadata(&format!("{}/pypi/{}/{}/json", registries.pypi, r.name, r.version))
        .await
        .map_err(|e| format!("{} {} could not be looked up on the Python Package Index: {e}.", r.name, r.version))?;
    let files: Vec<_> =
        info["urls"].as_array().map(|urls| urls.iter().filter_map(file_of).collect()).unwrap_or_default();
    let pure = files.iter().find(|(file, ..)| {
        wheel_tags(file).is_some_and(|(python, abi, platform)| {
            platform == "any" && abi == "none" && python.split('.').any(|p| p == "py3" || p == "py312")
        })
    });
    let chosen: Vec<_> = match pure {
        Some(wheel) => vec![*wheel],
        None => ["x86_64", "aarch64"]
            .iter()
            .filter_map(|arch| {
                files
                    .iter()
                    .find(|(file, ..)| {
                        wheel_tags(file).is_some_and(|(python, abi, platform)| {
                            runs_on_312(python, abi)
                                && platform.split('.').any(|p| p.starts_with("manylinux") && p.ends_with(arch))
                        })
                    })
                    .copied()
            })
            .collect(),
    };
    if chosen.is_empty() {
        return Err(format!(
            "{} {} has no wheel for Python 3.12 that can be used. Packages built from source are not run.",
            r.name, r.version
        ));
    }
    let native = pure.is_none();
    let lines =
        chosen.into_iter().map(|(_, url, size, sha)| pinned_line(r, size, sha, url)).collect::<Result<Vec<_>, _>>()?;
    let needs = info["info"]["requires_dist"]
        .as_array()
        .map(|all| {
            all.iter()
                .filter_map(Value::as_str)
                .filter(|spec| needed(spec, native))
                .filter_map(requirement_name)
                .collect()
        })
        .unwrap_or_default();
    Ok(Locked { lines, needs })
}

/// The package a requirement string names (`foo[bar] (>=1) ; marker` names `foo`).
fn requirement_name(spec: &str) -> Option<String> {
    let name: String =
        spec.trim().chars().take_while(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.')).collect();
    (!name.is_empty()).then_some(name)
}

/// Whether a requirement applies where the package would run: in a container, or (for a pure package) in the WebAssembly
/// sandbox too. A marker that cannot be understood applies, so nothing needed is left out.
fn needed(spec: &str, native: bool) -> bool {
    let Some((_, marker)) = spec.split_once(';') else { return true };
    let environments: &[Environment] =
        if native { &[Environment::LINUX] } else { &[Environment::LINUX, Environment::WASI] };
    environments.iter().any(|env| marker_holds(marker, env).unwrap_or(true))
}

struct Environment {
    sys_platform: &'static str,
    platform_system: &'static str,
    platform_machine: &'static str,
    os_name: &'static str,
}

impl Environment {
    const LINUX: Environment =
        Environment { sys_platform: "linux", platform_system: "Linux", platform_machine: "x86_64", os_name: "posix" };
    const WASI: Environment =
        Environment { sys_platform: "wasi", platform_system: "wasi", platform_machine: "wasm32", os_name: "posix" };

    fn value(&self, name: &str) -> Option<&'static str> {
        Some(match name {
            "python_version" => "3.12",
            "python_full_version" => "3.12.0",
            "sys_platform" => self.sys_platform,
            "platform_system" => self.platform_system,
            "platform_machine" => self.platform_machine,
            "os_name" => self.os_name,
            "implementation_name" => "cpython",
            "platform_python_implementation" => "CPython",
            "platform_release" | "platform_version" => "",
            "extra" => "",
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Op(String),
    Open,
    Close,
}

fn tokens(marker: &str) -> Option<Vec<Token>> {
    let mut out = Vec::new();
    let mut chars = marker.chars().peekable();
    while let Some(&c) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
        } else if c == '(' || c == ')' {
            chars.next();
            out.push(if c == '(' { Token::Open } else { Token::Close });
        } else if c == '"' || c == '\'' {
            chars.next();
            let mut text = String::new();
            loop {
                match chars.next()? {
                    d if d == c => break,
                    d => text.push(d),
                }
            }
            out.push(Token::Text(text));
        } else if "=!<>~".contains(c) {
            let mut op = String::new();
            while chars.peek().is_some_and(|c| "=!<>~".contains(*c)) {
                op.push(chars.next()?);
            }
            out.push(Token::Op(op));
        } else if c.is_ascii_alphabetic() || c == '_' {
            let mut word = String::new();
            while chars.peek().is_some_and(|c| c.is_ascii_alphanumeric() || *c == '_' || *c == '.') {
                word.push(chars.next()?);
            }
            out.push(Token::Word(word));
        } else {
            return None;
        }
    }
    Some(out)
}

/// Evaluate a PEP 508 marker in an environment, or `None` when it cannot be understood.
fn marker_holds(marker: &str, env: &Environment) -> Option<bool> {
    let tokens = tokens(marker)?;
    let mut at = 0;
    let value = any(&tokens, &mut at, env, 0)?;
    (at == tokens.len()).then_some(value)
}

fn any(tokens: &[Token], at: &mut usize, env: &Environment, depth: u8) -> Option<bool> {
    let mut value = all(tokens, at, env, depth)?;
    while tokens.get(*at) == Some(&Token::Word("or".into())) {
        *at += 1;
        value |= all(tokens, at, env, depth)?;
    }
    Some(value)
}

fn all(tokens: &[Token], at: &mut usize, env: &Environment, depth: u8) -> Option<bool> {
    let mut value = one(tokens, at, env, depth)?;
    while tokens.get(*at) == Some(&Token::Word("and".into())) {
        *at += 1;
        value &= one(tokens, at, env, depth)?;
    }
    Some(value)
}

fn one(tokens: &[Token], at: &mut usize, env: &Environment, depth: u8) -> Option<bool> {
    if depth > 8 {
        return None;
    }
    if tokens.get(*at) == Some(&Token::Open) {
        *at += 1;
        let value = any(tokens, at, env, depth + 1)?;
        if tokens.get(*at) != Some(&Token::Close) {
            return None;
        }
        *at += 1;
        return Some(value);
    }
    let operand = |token: &Token| match token {
        Token::Text(text) => Some(text.clone()),
        Token::Word(name) => env.value(name).map(str::to_string),
        _ => None,
    };
    let left = operand(tokens.get(*at)?)?;
    *at += 1;
    let op = match tokens.get(*at)? {
        Token::Op(op) => op.clone(),
        Token::Word(w) if w == "in" => "in".into(),
        Token::Word(w) if w == "not" && tokens.get(*at + 1) == Some(&Token::Word("in".into())) => {
            *at += 1;
            "not in".into()
        }
        _ => return None,
    };
    *at += 1;
    let right = operand(tokens.get(*at)?)?;
    *at += 1;
    compare(&left, &op, &right)
}

fn compare(left: &str, op: &str, right: &str) -> Option<bool> {
    let numbers = |s: &str| s.split('.').map(|p| p.parse::<u64>().ok()).collect::<Option<Vec<_>>>();
    if op == "in" {
        return Some(right.contains(left));
    }
    if op == "not in" {
        return Some(!right.contains(left));
    }
    if let (Some(mut a), Some(mut b)) = (numbers(left), numbers(right)) {
        let width = a.len().max(b.len());
        a.resize(width, 0);
        b.resize(width, 0);
        return match op {
            "==" | "===" => Some(a == b),
            "!=" => Some(a != b),
            "<" => Some(a < b),
            "<=" => Some(a <= b),
            ">" => Some(a > b),
            ">=" => Some(a >= b),
            _ => None,
        };
    }
    match op {
        "==" | "===" => Some(left == right),
        "!=" => Some(left != right),
        _ => None,
    }
}

// ---------------------------------------------------------------------------------------------------------------------
// npm

async fn lock_npm(r: &Requirement, registries: &Registries) -> Result<Locked, String> {
    let said = format!("{} {}", r.name, r.version);
    let path = r.name.replace('/', "%2F");
    let info = metadata(&format!("{}/{path}/{}", registries.npm, r.version))
        .await
        .map_err(|e| format!("{said} could not be looked up on the npm registry: {e}."))?;
    let runs_on_install = info["gypfile"] == Value::Bool(true)
        || ["preinstall", "install", "postinstall"].iter().any(|s| info["scripts"][s].is_string());
    if runs_on_install {
        return Err(format!("{said} runs a script when it is installed, so it is not used."));
    }
    let tarball = info["dist"]["tarball"].as_str().ok_or_else(|| format!("{said} has no tarball."))?;
    let integrity = info["dist"]["integrity"]
        .as_str()
        .and_then(|i| i.split_whitespace().find_map(|part| part.strip_prefix("sha512-")))
        .ok_or_else(|| format!("{said} has no SHA-512 to check its tarball against."))?;
    // Asked of the registry that described it; pinned by the address it gave.
    let rest = tarball
        .strip_prefix("https://registry.npmjs.org/")
        .ok_or_else(|| format!("{said} is served from a place files are not fetched from."))?;
    let bytes = pinned::download(&format!("{}/{rest}", registries.npm), follow_registries(), MAX_PACKAGE_BYTES)
        .await
        .map_err(|e| format!("{said} could not be downloaded: {e}."))?;
    let expected = base64::engine::general_purpose::STANDARD.decode(integrity).ok();
    if expected.as_deref() != Some(Sha512::digest(&bytes).as_slice()) {
        return Err(format!("The tarball of {said} does not match the registry's SHA-512."));
    }
    let sha256: String = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
    let line = pinned_line(r, bytes.len() as u64, &sha256, tarball)?;
    let names = |value: &Value| value.as_object().map(|m| m.keys().cloned().collect::<Vec<_>>()).unwrap_or_default();
    let mut needs = names(&info["dependencies"]);
    needs.extend(
        names(&info["peerDependencies"])
            .into_iter()
            .filter(|name| info["peerDependenciesMeta"][name]["optional"] != Value::Bool(true)),
    );
    Ok(Locked { lines: vec![line], needs })
}

// ---------------------------------------------------------------------------------------------------------------------
// The whole list

/// Pin every requirement and check that what each needs is listed too. Lines already pinned are looked up again, so a lock is
/// the same however often it is made.
pub async fn lock(requirements: &[Requirement], registries: &Registries) -> Result<Vec<Requirement>, String> {
    let mut wanted: Vec<Requirement> = Vec::new();
    for r in requirements {
        if !wanted.iter().any(|w| w.ecosystem == r.ecosystem && w.name == r.name) {
            wanted.push(Requirement { pin: None, ..r.clone() });
        }
    }
    let key = |ecosystem: Ecosystem, name: &str| match ecosystem {
        Ecosystem::Pypi => (ecosystem.as_str(), normal_pypi(name)),
        Ecosystem::Npm => (ecosystem.as_str(), name.to_string()),
    };
    let listed: BTreeSet<_> = wanted.iter().map(|r| key(r.ecosystem, &r.name)).collect();
    let mut lines = Vec::new();
    let mut missing = Vec::new();
    for r in &wanted {
        let locked = match r.ecosystem {
            Ecosystem::Pypi => lock_pypi(r, registries).await?,
            Ecosystem::Npm => lock_npm(r, registries).await?,
        };
        lines.extend(locked.lines);
        for name in locked.needs {
            if !listed.contains(&key(r.ecosystem, &name)) {
                missing.push(format!("{} needs {name} (add `{} {name}==VERSION`)", r.name, r.ecosystem.as_str()));
            }
        }
    }
    if !missing.is_empty() {
        missing.dedup();
        return Err(format!(
            "Every package a dependency needs must be listed too: {}. Then lock again.",
            missing.join("; ")
        ));
    }
    check_list(&lines)?;
    Ok(lines)
}

/// `SKILL.md` with its `dependencies` list replaced by `requirements`, everything else untouched.
pub fn rewrite(skill_md: &str, requirements: &[Requirement]) -> Result<String, String> {
    let newline = if skill_md.contains("\r\n") { "\r\n" } else { "\n" };
    let lines: Vec<&str> = skill_md.lines().collect();
    let open = lines.iter().position(|l| l.trim_end() == "---").filter(|&i| i == 0);
    let close = lines.iter().skip(1).position(|l| l.trim_end() == "---").map(|i| i + 1);
    let (Some(_), Some(close)) = (open, close) else { return Err("SKILL.md has no frontmatter.".into()) };
    let mut front: Vec<String> = Vec::new();
    let mut inside = false;
    for line in &lines[1..close] {
        if line.starts_with("dependencies:") {
            inside = true;
            continue;
        }
        if inside && (line.starts_with([' ', '\t', '-']) || line.trim().is_empty()) {
            continue;
        }
        inside = false;
        front.push((*line).to_string());
    }
    if !requirements.is_empty() {
        front.push("dependencies:".into());
        front.extend(requirements.iter().map(|r| format!("  - {}", r.line())));
    }
    let mut out = vec!["---".to_string()];
    out.extend(front);
    out.extend(lines[close..].iter().map(|l| l.to_string()));
    let mut text = out.join(newline);
    if skill_md.ends_with('\n') {
        text.push_str(newline);
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markers_decide_what_a_package_needs_here() {
        assert!(needed("typing-extensions", false));
        assert!(!needed("pytest; extra == \"test\"", false));
        assert!(!needed("tomli>=2; python_version < \"3.11\"", false));
        assert!(needed("colorama; sys_platform == 'linux' and python_version >= '3.8'", false));
        assert!(
            needed("wasm-only; sys_platform == 'wasi'", false) && !needed("wasm-only; sys_platform == 'wasi'", true)
        );
        assert!(!needed("pywin32; platform_system == \"Windows\"", false));
        assert!(!needed("x; (python_version < '3' or os_name == 'nt') and extra == 'a'", false));
        assert!(needed("x; some_new_marker == '1'", false), "what cannot be understood is needed");
    }

    #[test]
    fn rewriting_replaces_only_the_dependencies() {
        let md = "---\nname: a\ndependencies:\n  - pypi x==1\n  - pypi y==2\nlicense: MIT\n---\n\n# Steps\n";
        let new = parse_requirement("pypi z==3").unwrap();
        assert_eq!(
            rewrite(md, std::slice::from_ref(&new)).unwrap(),
            "---\nname: a\nlicense: MIT\ndependencies:\n  - pypi z==3\n---\n\n# Steps\n"
        );
        assert_eq!(rewrite(md, &[]).unwrap(), "---\nname: a\nlicense: MIT\n---\n\n# Steps\n");
        assert!(rewrite("# no frontmatter\n", &[]).is_err());
    }

    #[test]
    fn wheel_tags_tell_where_a_wheel_runs() {
        assert_eq!(
            wheel_tags("pillow-11.0.0-cp312-cp312-manylinux_2_28_x86_64.whl"),
            Some(("cp312", "cp312", "manylinux_2_28_x86_64"))
        );
        assert!(runs_on_312("cp312", "cp312") && runs_on_312("cp38", "abi3") && runs_on_312("py3", "none"));
        assert!(!runs_on_312("cp311", "cp311") && !runs_on_312("cp313", "abi3"));
    }
}
