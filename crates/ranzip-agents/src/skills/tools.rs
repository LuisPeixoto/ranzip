//! The tools a run uses to work with its agent's skills: `skill.load`, `skill.read` and `skill.run`.
//!
//! They see only the skills the run's agent pinned. A script runs only in the sandbox, with the skill mounted read-only; the
//! packages it declares run only once a person approved them (ADR-0064), checked against their pins and unpacked for the run.

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use ranzip_core::{
    Action, AgentBinding, AgentStore, Ecosystem, Permission, SkillPackage, SkillPin, SkillRecord, Tool,
    ToolAnnotations, ToolContext, ToolError, ToolSource, ToolSpec,
};
use ranzip_sandbox::container::{
    ContainerRun, PYTHON_IMAGE, container_arch, container_runtime, image_present, run_container,
};
use ranzip_sandbox::{Language, Limits, Outcome, Run, Sandbox, SandboxError};
use serde_json::{Value, json};

use super::frontmatter::parse_skill_md;
use super::install::{PackageFiles, Unpacked};
use super::library::{SkillError, SkillLibrary};

/// The most bytes of a file `skill.read` returns.
pub const MAX_READ: usize = 256 * 1024;
/// How long a script may run in a container, which takes a moment to start (within the tool's own time limit).
const CONTAINER_TIME: Duration = Duration::from_secs(25);

fn failed(text: impl Into<String>) -> ToolError {
    ToolError::Failed(text.into())
}

/// The three skill tools.
pub fn skill_tools(
    store: Arc<dyn AgentStore>,
    library: Arc<SkillLibrary>,
    packages: Arc<PackageFiles>,
    sandbox: Arc<Sandbox>,
) -> Vec<Arc<dyn Tool>> {
    let shared = Shared { store, library, packages };
    let name = json!({"type": "string", "minLength": 1, "maxLength": 64, "description": "The skill's name, as listed in <available_skills>."});
    let mut load = ToolSpec::new(
        "skill.load",
        "Load a skill",
        "Load one of your skills: its instructions, and the list of files that come with it. Do this when a skill's description fits the task.",
        json!({"type": "object", "properties": {"name": name.clone()}, "required": ["name"], "additionalProperties": false}),
    );
    load.annotations = ToolAnnotations::safe_read();
    load.max_output_bytes = 128 * 1024;
    let mut read = ToolSpec::new(
        "skill.read",
        "Read a file of a skill",
        "Read a text file that comes with one of your skills (a reference, a template). Use a path from the skill's file list.",
        json!({"type": "object", "properties": {
            "name": name.clone(),
            "path": {"type": "string", "minLength": 1, "maxLength": 260, "description": "A path from the skill's file list, such as references/REFERENCE.md."}
        }, "required": ["name", "path"], "additionalProperties": false}),
    );
    read.annotations = ToolAnnotations::safe_read();
    read.max_output_bytes = MAX_READ + 4 * 1024;
    let mut run = ToolSpec::new(
        "skill.run",
        "Run a script of a skill",
        "Run a Python or JavaScript script that comes with one of your skills, in the code sandbox: no network, the skill's own files read-only, the standard library and the packages the skill declares. Give it arguments and standard input if the skill says to.",
        json!({"type": "object", "properties": {
            "name": name,
            "script": {"type": "string", "minLength": 1, "maxLength": 260, "description": "A script from the skill's file list, such as scripts/extract.py."},
            "args": {"type": "array", "items": {"type": "string", "maxLength": 1000}, "maxItems": 20},
            "stdin": {"type": "string", "maxLength": 100000}
        }, "required": ["name", "script"], "additionalProperties": false}),
    );
    run.source = ToolSource::Sandbox;
    run.timeout_ms = 30_000;
    run.max_output_bytes = 128 * 1024;
    run.annotations = ToolAnnotations { read_only: true, destructive: false, idempotent: true, open_world: false };
    vec![
        Arc::new(Load { shared: shared.clone(), spec: load }),
        Arc::new(Read { shared: shared.clone(), spec: read }),
        Arc::new(RunScript { shared, sandbox, spec: run }),
    ]
}

#[derive(Clone)]
struct Shared {
    store: Arc<dyn AgentStore>,
    library: Arc<SkillLibrary>,
    packages: Arc<PackageFiles>,
}

impl Shared {
    /// The pin and the record of a skill the run's agent has. Anything else does not exist for the run.
    async fn find(&self, ctx: &ToolContext, args: &Value) -> Result<(SkillPin, SkillRecord), ToolError> {
        let binding: &AgentBinding =
            ctx.agent.as_ref().ok_or_else(|| failed("Skills belong to an agent, and this run has none."))?;
        let name = args.get("name").and_then(Value::as_str).unwrap_or("");
        let pin = binding.skills.iter().find(|p| p.name == name).ok_or_else(|| {
            let names: Vec<&str> = binding.skills.iter().map(|p| p.name.as_str()).collect();
            failed(format!(
                "{name} is not one of your skills. Yours: {}.",
                if names.is_empty() { "none".into() } else { names.join(", ") }
            ))
        })?;
        let record = self
            .store
            .skill_version(&ctx.tenant, &pin.name, &pin.hash)
            .await
            .map_err(|e| failed(e.to_string()))?
            .ok_or_else(|| {
                failed(format!("The skill {name} is not in the library any more. A person has to import it again."))
            })?;
        self.library.verify(&record).map_err(skill_failure)?;
        Ok((pin.clone(), record))
    }

    /// Refuse a skill with packages a person has not agreed to.
    async fn approved(&self, ctx: &ToolContext, record: &SkillRecord) -> Result<(), ToolError> {
        if record.packages.is_empty() {
            return Ok(());
        }
        let name = &record.name;
        let approval = self.store.skill_approval(&ctx.tenant, &record.hash).await.map_err(|e| failed(e.to_string()))?;
        if approval.is_none() {
            return Err(failed(format!(
                "A person has to approve the packages of the skill {name} before its scripts can use them (Agents, Skills, or `ranzip skill approve {name}`)."
            )));
        }
        Ok(())
    }

    /// Packages, checked and unpacked into a folder of this run's own. None when there are none.
    async fn unpack(&self, packages: Vec<SkillPackage>) -> Result<Option<(tempfile::TempDir, Unpacked)>, ToolError> {
        if packages.is_empty() {
            return Ok(None);
        }
        let files = self.packages.clone();
        tokio::task::spawn_blocking(move || {
            let folder = tempfile::tempdir().map_err(|e| SkillError::Io(e.to_string()))?;
            let unpacked = files.unpack(&packages, folder.path())?;
            Ok::<_, SkillError>((folder, unpacked))
        })
        .await
        .map_err(|e| failed(e.to_string()))?
        .map(Some)
        .map_err(skill_failure)
    }

    fn listed(record: &SkillRecord, path: &str) -> Result<(), ToolError> {
        if record.files.iter().any(|f| f.path == path) {
            Ok(())
        } else {
            Err(failed(format!(
                "The skill {} has no file {path}. Its files: {}.",
                record.name,
                record.files.iter().map(|f| f.path.as_str()).collect::<Vec<_>>().join(", ")
            )))
        }
    }
}

fn skill_failure(error: SkillError) -> ToolError {
    failed(error.to_string())
}

struct Load {
    shared: Shared,
    spec: ToolSpec,
}

#[async_trait]
impl Tool for Load {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (pin, record) = self.shared.find(ctx, &args).await?;
        let bytes = self.shared.library.read(&pin.hash, "SKILL.md", 200 * 1024).map_err(skill_failure)?;
        let text = String::from_utf8(bytes).map_err(|_| failed("SKILL.md is not text."))?;
        let (_, body) = parse_skill_md(&text, None).map_err(failed)?;
        Ok(json!({
            "name": record.name,
            "description": record.description,
            "instructions": body,
            "files": record.files.iter().filter(|f| f.path != "SKILL.md").map(|f| json!({"path": f.path, "bytes": f.size})).collect::<Vec<_>>(),
            "note": "Read other files with skill.read; run scripts with skill.run.",
        }))
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        Some(format!("Load the skill {}", args.get("name")?.as_str()?))
    }
}

struct Read {
    shared: Shared,
    spec: ToolSpec,
}

#[async_trait]
impl Tool for Read {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (pin, record) = self.shared.find(ctx, &args).await?;
        let path = args.get("path").and_then(Value::as_str).unwrap_or("");
        Shared::listed(&record, path)?;
        let bytes = self.shared.library.read(&pin.hash, path, MAX_READ).map_err(skill_failure)?;
        match String::from_utf8(bytes) {
            Ok(text) => Ok(json!({"path": path, "text": text})),
            Err(e) => Err(failed(format!("{path} is not a text file ({} bytes).", e.as_bytes().len()))),
        }
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        Some(format!("Read {} of the skill {}", args.get("path")?.as_str()?, args.get("name")?.as_str()?))
    }
}

struct RunScript {
    shared: Shared,
    sandbox: Arc<Sandbox>,
    spec: ToolSpec,
}

/// The program that runs a skill's script from inside the sandbox: the script's own path, its arguments, and, when the skill has
/// packages, where they are. A JavaScript script that has npm packages is loaded as a module, so it can import them.
fn launcher(language: Language, script: &str, args: &[String], packages: Option<&Unpacked>) -> String {
    let path = format!("/skill/{script}");
    let quoted = serde_json::to_string(&path).unwrap_or_default();
    match language {
        Language::Python => {
            let on_path = if packages.is_some_and(|p| p.python.is_some()) {
                "sys.path.insert(0, '/packages/python')\n"
            } else {
                ""
            };
            format!(
                "import runpy, sys\n{on_path}sys.argv = {}\nrunpy.run_path({quoted}, run_name='__main__')\n",
                serde_json::to_string(&std::iter::once(path.clone()).chain(args.iter().cloned()).collect::<Vec<_>>())
                    .unwrap_or_else(|_| "[]".into()),
            )
        }
        Language::JavaScript => {
            let args = serde_json::to_string(&args).unwrap_or_else(|_| "[]".into());
            if packages.is_some_and(|p| p.node_modules.is_some()) {
                format!(
                    "globalThis.scriptArgs = {args};\nimport({quoted}).catch((error) => {{ console.error(String(error) + (error && error.stack ? '\\n' + error.stack : '')); std.exit(1); }});\n"
                )
            } else {
                format!("globalThis.scriptArgs = {args};\nstd.loadScript({quoted});\n")
            }
        }
    }
}

impl RunScript {
    /// Run a Python script that needs native packages in a container: no network, the skill and its packages read-only.
    #[allow(clippy::too_many_arguments)]
    async fn in_container(
        &self,
        ctx: &ToolContext,
        skill: &str,
        native: &str,
        folder: PathBuf,
        script: &str,
        args: &[String],
        stdin: Option<String>,
        packages: Vec<SkillPackage>,
    ) -> Result<(Outcome, Limits), ToolError> {
        let runtime = container_runtime().ok_or_else(|| {
            failed(format!(
                "{native} has native code, so the skill {skill} runs only in a container. Install Docker or Podman."
            ))
        })?;
        let container = |e: SandboxError| failed(e.to_string());
        let arch = container_arch(&runtime).await.map_err(container)?;
        let packages = for_processor(packages, arch)
            .ok_or_else(|| failed(format!("{skill} has no package built for this computer's processor ({arch}).")))?;
        let unpacked = self.shared.unpack(packages).await?;
        if !image_present(&runtime, PYTHON_IMAGE).await.map_err(container)? {
            return Err(failed(format!(
                "The container image is not here yet. A person can fetch it with `ranzip skill approve {skill}`."
            )));
        }
        let mut mounts = vec![(folder, "/skill".to_string())];
        if let Some(python) = unpacked.as_ref().and_then(|(_, u)| u.python.clone()) {
            mounts.push((python, "/packages/python".into()));
        }
        let mut command = vec!["python".to_string(), format!("/skill/{script}")];
        command.extend(args.iter().cloned());
        let env = [("PYTHONPATH", "/packages/python"), ("PYTHONDONTWRITEBYTECODE", "1"), ("PYTHONUNBUFFERED", "1")]
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .to_vec();
        let limits = Limits { time: CONTAINER_TIME, ..Limits::default() };
        let run = ContainerRun { image: PYTHON_IMAGE.into(), command, mounts, env, stdin };
        let outcome = run_container(&runtime, run, limits, &ctx.cancel).await.map_err(container)?;
        Ok((outcome, limits))
    }
}

/// Of each package, the file for `arch`: any pure one, or the native wheel built for it. None when a native package has no wheel
/// for it.
fn for_processor(packages: Vec<SkillPackage>, arch: &str) -> Option<Vec<SkillPackage>> {
    let names: std::collections::BTreeSet<&str> = packages.iter().map(|p| p.name.as_str()).collect();
    names
        .into_iter()
        .map(|name| {
            packages.iter().filter(|p| p.name == name).find(|p| !p.is_native() || p.file_name().contains(arch)).cloned()
        })
        .collect()
}

#[async_trait]
impl Tool for RunScript {
    fn spec(&self) -> &ToolSpec {
        &self.spec
    }

    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError> {
        let (pin, record) = self.shared.find(ctx, &args).await?;
        let script = args.get("script").and_then(Value::as_str).unwrap_or("");
        Shared::listed(&record, script)?;
        let language = match script.rsplit('.').next() {
            Some("py") if script.starts_with("scripts/") => Language::Python,
            Some("js") if script.starts_with("scripts/") => Language::JavaScript,
            _ => return Err(failed("Only scripts/*.py and scripts/*.js can be run.")),
        };
        let needed = Permission::new(Action::Execute, format!("code:{}", language.as_str()));
        if !ctx.grants.allows(&needed) {
            return Err(failed(format!(
                "This execution has no permission to run {} programs. A person can grant it with `--allow-code {}` (or access `code:{}` on the agent).",
                language.as_str(),
                language.as_str(),
                language.as_str()
            )));
        }
        let folder = self.shared.library.path(&pin.hash).map_err(skill_failure)?;
        self.shared.approved(ctx, &record).await?;
        let extra: Vec<String> = args
            .get("args")
            .and_then(Value::as_array)
            .map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
            .unwrap_or_default();
        let stdin = args.get("stdin").and_then(Value::as_str).map(str::to_string);
        let ecosystem = if language == Language::Python { Ecosystem::Pypi } else { Ecosystem::Npm };
        let wanted: Vec<SkillPackage> = record.packages.iter().filter(|p| p.ecosystem == ecosystem).cloned().collect();
        let native = wanted.iter().find(|p| p.is_native()).cloned();
        if let Some(native) = native {
            // Native code does not run in the sandbox: the script runs in a container instead (ADR-0064).
            let (outcome, limits) =
                self.in_container(ctx, &record.name, &native.name, folder, script, &extra, stdin, wanted).await?;
            return Ok(ranzip_sandbox::tool::result(&outcome, &limits));
        }
        // Kept until the run ends: the packages it reads are the ones just checked.
        let unpacked = self.shared.unpack(wanted).await?;
        let limits = Limits::default();
        let packages = unpacked.as_ref().map(|(_, unpacked)| unpacked);
        let mut mounts = vec![(folder, "/skill".to_string())];
        if let Some(unpacked) = packages {
            let places = [
                (&unpacked.python, "/packages/python"),
                (&unpacked.node_modules, "/packages/node_modules"),
                // Bare names (`import "name"`) resolve at the root, where each package has a module that re-exports it.
                (&unpacked.shims, "/"),
            ];
            mounts.extend(places.into_iter().filter_map(|(dir, at)| dir.clone().map(|dir| (dir, at.to_string()))));
        }
        let outcome = self
            .sandbox
            .run(
                Run {
                    language,
                    code: launcher(language, script, &extra, packages),
                    stdin,
                    workspace: None,
                    mounts,
                },
                limits,
                &ctx.cancel,
            )
            .await
            .map_err(|e| match e {
                SandboxError::PythonMissing => failed("Python is not installed on this computer. A person can install it once with `ranzip sandbox install python`."),
                other => failed(other.to_string()),
            })?;
        let mut out = ranzip_sandbox::tool::result(&outcome, &limits);
        if language == Language::Python && outcome.exit_code != 0 && outcome.stderr.contains("ModuleNotFoundError") {
            out["hint"] = json!(
                "The sandbox has only Python's standard library, and no network, so a script that imports another package cannot run here."
            );
        }
        Ok(out)
    }

    fn describe_call(&self, args: &Value) -> Option<String> {
        Some(format!("Run {} of the skill {}", args.get("script")?.as_str()?, args.get("name")?.as_str()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_processor_gets_its_own_wheel_and_one_with_none_is_refused() {
        let package = |name: &str, file: &str| SkillPackage {
            ecosystem: Ecosystem::Pypi,
            name: name.into(),
            version: "1".into(),
            size: 1,
            sha256: String::new(),
            url: format!("https://files.pythonhosted.org/{file}"),
        };
        let pure = package("pure", "pure-1-py3-none-any.whl");
        let intel = package("n", "n-1-cp312-cp312-manylinux_2_28_x86_64.whl");
        let arm = package("n", "n-1-cp312-cp312-manylinux_2_28_aarch64.whl");
        let all = vec![pure.clone(), intel.clone(), arm.clone()];
        assert_eq!(for_processor(all.clone(), "x86_64"), Some(vec![intel, pure.clone()]));
        assert_eq!(for_processor(all, "aarch64"), Some(vec![arm.clone(), pure.clone()]));
        assert_eq!(for_processor(vec![pure, arm], "x86_64"), None);
    }
}
