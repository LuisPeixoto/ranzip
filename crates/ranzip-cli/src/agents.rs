//! `ranzip agent`, `ranzip skill` and `ranzip eval`: what a person does with agents from the terminal (ADR-0024 to ADR-0028).

use std::io::{IsTerminal, Read};
use std::path::Path;
use std::sync::Arc;

use ranzip_agents::diff::Change as Line;
use ranzip_agents::draft::Dropped;
use ranzip_agents::evals::{Change, EvalOptions, Evaluator, compare};
use ranzip_agents::skills::lock;
use ranzip_agents::skills::packages::Requirement;
use ranzip_agents::skills::parse_skill_md;
use ranzip_agents::{AgentCard, format};
use ranzip_core::{
    AgentPermissions, AgentSlug, AgentSpec, AgentStore, EvalCase, EvalRun, EvalRunId, ExecutionEngine, ModelGateway,
    PermissionLevel, TenantId, Timestamp,
};
use ranzip_core::{Clock, Learning, LearningMode, LearningRun, MemoryStore, SystemClock};
use ranzip_hub::Hub;
use ranzip_hub::agents::{AgentPlaces, AgentUses, DeleteAgent, Imported};
use ranzip_store::{SqliteMemoryStore, SqliteOrgStore, SqliteRetention, SqliteWorkflowStore, database_path};
use serde_json::json;
use tokio_util::sync::CancellationToken;

use crate::app::{CliError, builtin_registry, load_config, open_engine, open_router, secrets};
use crate::cli::{
    AgentAddArgs, AgentArchiveArgs, AgentAvatarArgs, AgentCommand, AgentCreateArgs, AgentDiffArgs, AgentDraftArgs,
    AgentExportArgs, AgentImportArgs, AgentLearningArgs, AgentListArgs, AgentPermissionsArgs, AgentRemoveArgs,
    AgentRollbackArgs, AgentShowArgs, AgentSlugArg, EvalAddArgs, EvalCollectArgs, EvalCommand, EvalCompareArgs,
    EvalRemoveArgs, EvalRunArg, EvalRunArgs, EvalRunDeleteArgs, EvalSuiteArgs, LearningArg, ModelArgs,
    SkillApproveArgs, SkillCommand, SkillImportArgs, SkillLockArgs, SkillNameArg, TeamAddArgs, TeamCommand,
    TeamCreateArgs, TeamNameArg,
};
use crate::follow::{Exit, Printer};
use crate::integrations::ask_yes;
use crate::render::shorten;

/// The hub without an engine: no data-folder lock, so these commands work while the desktop app is open.
pub fn open_hub(home: &Path, tenant: &TenantId) -> Result<Hub, CliError> {
    let registry = builtin_registry(home)?;
    Ok(Hub::open(home, tenant.clone(), secrets(home, &load_config(home)?)?, registry)?)
}

fn print_json(value: &impl serde::Serialize) -> Result<(), CliError> {
    println!("{}", serde_json::to_string(value)?);
    Ok(())
}

fn short(hash: &str) -> &str {
    &hash[..hash.len().min(8)]
}

fn when(at: Timestamp) -> String {
    at.to_rfc3339().chars().take(19).collect::<String>().replace('T', " ")
}

fn tenant_of(hub: &Hub) -> TenantId {
    hub.tenant().clone()
}

// ---------------------------------------------------------------------------------------------------------------------
// ranzip agent

pub async fn agent(home: &Path, tenant: &TenantId, printer: Printer, command: AgentCommand) -> Result<Exit, CliError> {
    let command = match command {
        AgentCommand::Remove(args) => return remove(home, tenant, printer, args).await,
        other => other,
    };
    let hub = open_hub(home, tenant)?;
    match command {
        AgentCommand::Draft(args) => draft(home, &hub, printer, args).await,
        AgentCommand::List(args) => list(&hub, printer, args).await,
        AgentCommand::Show(args) => show(&hub, printer, args).await,
        AgentCommand::Create(args) => create(&hub, printer, args).await,
        AgentCommand::Duplicate(args) => {
            let copy = hub.duplicate_agent(&args.agent, &args.new, args.name.as_deref()).await?;
            report(printer, "Copied as", &copy)?;
            Ok(Exit::Done)
        }
        AgentCommand::Edit(arg) => edit(&hub, printer, arg).await,
        AgentCommand::Import(args) => import(&hub, printer, args).await,
        AgentCommand::Export(args) => export(&hub, args).await,
        AgentCommand::Versions(arg) => versions(&hub, printer, arg).await,
        AgentCommand::Diff(args) => diff(&hub, printer, args).await,
        AgentCommand::Rollback(args) => rollback(&hub, printer, args).await,
        AgentCommand::Archive(args) => archive(&hub, printer, args).await,
        AgentCommand::Remove(_) => unreachable!("handled above"),
        AgentCommand::Permissions(args) => permissions(&hub, printer, args).await,
        AgentCommand::Learning(args) => learning(home, tenant, &hub, printer, args).await,
        AgentCommand::Avatar(args) => avatar(&hub, printer, args).await,
        AgentCommand::Add(args) => add(&hub, printer, args).await,
        AgentCommand::Templates => templates(&hub, printer).await,
    }
}

async fn list(hub: &Hub, printer: Printer, args: AgentListArgs) -> Result<Exit, CliError> {
    let cards: Vec<AgentCard> = hub.agent_cards(args.all).await?;
    if printer.json {
        print_json(&cards)?;
    } else if cards.is_empty() {
        eprintln!(
            "No agents yet. `ranzip agent templates` lists ready-made ones; `ranzip agent add --template NAME` adds one."
        );
    } else {
        for c in &cards {
            let archived = if c.archived { "  (archived)" } else { "" };
            println!(
                "{:<20} v{:<3} {:<14} {}{archived}",
                c.slug,
                c.version,
                shorten(&c.default_model, 14),
                shorten(&c.description, 60)
            );
        }
    }
    Ok(Exit::Done)
}

fn describe(spec: &AgentSpec, version: u32, hash: &str) {
    println!("Agent        {} {}  (v{version}, {})", spec.avatar.emoji, spec.slug, short(hash));
    println!("Name         {}", spec.name);
    println!("About        {}", spec.description);
    println!(
        "Model        {}{}",
        spec.models.default,
        if spec.models.allowed.is_empty() {
            String::new()
        } else {
            format!("  (allowed: {})", spec.models.allowed.join(", "))
        }
    );
    let list = |label: &str, items: &[String]| {
        if !items.is_empty() {
            println!("{label:<12} {}", items.join(", "));
        }
    };
    list("Tools", &spec.tools);
    list("Access", &spec.access);
    if let Some(hash) = &spec.avatar.image {
        println!("Picture      {}", short(hash));
    }
    describe_permissions(spec.permissions.as_ref());
    let skills: Vec<String> = spec.skills.iter().map(|s| format!("{}@{}", s.name, short(&s.hash))).collect();
    list("Skills", &skills);
    println!("Own memory   {}", if spec.agent_memory { "yes" } else { "no" });
    println!("\n{}", spec.instructions);
}

fn describe_permissions(permissions: Option<&AgentPermissions>) {
    let Some(permissions) = permissions else {
        println!("Permissions  Careful (none set)");
        return;
    };
    println!("Permissions  {}", permissions.level.label());
    for (label, tools) in [
        ("Always asks", &permissions.always_ask),
        ("Always runs", &permissions.always_allow),
        ("Turned off", &permissions.never),
    ] {
        if !tools.is_empty() {
            println!("{label:<12} {}", tools.join(", "));
        }
    }
}

async fn permissions(hub: &Hub, printer: Printer, args: AgentPermissionsArgs) -> Result<Exit, CliError> {
    let (_, version) = hub.agent(&args.agent).await?;
    let mut spec = version.spec;
    let changes = args.reset
        || args.level.is_some()
        || [&args.always_ask, &args.always_allow, &args.never, &args.forget].iter().any(|l| !l.is_empty());
    if !changes {
        if printer.json {
            print_json(&json!({"agent": args.agent, "permissions": spec.permissions}))?;
        } else {
            describe_permissions(spec.permissions.as_ref());
        }
        return Ok(Exit::Done);
    }
    spec.permissions = if args.reset {
        None
    } else {
        let mut next = spec.permissions.unwrap_or_default();
        next.level = args.level.unwrap_or(next.level);
        // A tool is in one list: naming it in one takes it out of the others.
        let named: Vec<&String> =
            args.always_ask.iter().chain(&args.always_allow).chain(&args.never).chain(&args.forget).collect();
        for list in [&mut next.always_ask, &mut next.always_allow, &mut next.never] {
            list.retain(|tool| !named.contains(&tool));
        }
        next.always_ask.extend(args.always_ask);
        next.always_allow.extend(args.always_allow);
        next.never.extend(args.never);
        Some(next)
    };
    let saved = hub.save_spec(spec, Some("permissions".into())).await?;
    report(printer, "Made", &saved)?;
    Ok(Exit::Done)
}

const LEARNING_DAYS: i64 = 30;

fn learning_line(spec: &AgentSpec) -> String {
    match (&spec.learning, spec.agent_memory) {
        (_, false) => "off: it has no memory of its own".to_string(),
        (None, _) => "off".to_string(),
        (Some(learning), _) => {
            let model = learning.model.as_deref().unwrap_or("the model of each run");
            format!("{}, with {model}", learning.mode.as_str())
        }
    }
}

async fn learning(
    home: &Path,
    tenant: &TenantId,
    hub: &Hub,
    printer: Printer,
    args: AgentLearningArgs,
) -> Result<Exit, CliError> {
    let (agent, version) = hub.agent(&args.agent).await?;
    let mut spec = version.spec;
    if args.mode.is_none() && args.model.is_none() && !args.run_model {
        let store = SqliteMemoryStore::open(&database_path(home))?;
        let since = Timestamp(SystemClock.now().millis() - LEARNING_DAYS * 86_400_000);
        let runs = store.learning_runs(tenant, Some(agent.id), since).await?;
        let total = |pick: fn(&LearningRun) -> u32| runs.iter().map(|r| u64::from(pick(r))).sum::<u64>();
        let cost: u64 = runs.iter().map(|r| r.cost_micros).sum();
        if printer.json {
            print_json(&json!({"agent": args.agent, "learning": spec.learning, "agent_memory": spec.agent_memory,
                "runs": runs}))?;
        } else {
            println!("Learning     {}", learning_line(&spec));
            println!(
                "Last {LEARNING_DAYS} days {} run(s): {} added, {} corrected, {} confirmed again, {} held for you, {}",
                runs.len(),
                total(|r| r.added),
                total(|r| r.corrected),
                total(|r| r.reinforced),
                total(|r| r.waiting),
                money(cost)
            );
            if let Some(failed) = runs.iter().find(|r| r.error.is_some()) {
                println!("Last problem {}", failed.error.as_deref().unwrap_or_default());
            }
        }
        return Ok(Exit::Done);
    }
    match args.mode {
        Some(LearningArg::Off) => {
            if args.model.is_some() {
                return Err(CliError("An agent that learns nothing needs no model for it.".into()));
            }
            spec.learning = None;
        }
        Some(mode) => {
            let mode = if mode == LearningArg::Suggest { LearningMode::Suggest } else { LearningMode::Automatic };
            let model = spec.learning.take().and_then(|l| l.model);
            spec.learning = Some(Learning { mode, model });
        }
        None => {}
    }
    if args.model.is_some() || args.run_model {
        let Some(learning) = spec.learning.as_mut() else {
            return Err(CliError(format!("{} does not learn. Add --mode automatic or --mode suggest.", args.agent)));
        };
        learning.model = args.model;
    }
    if spec.learning.is_some() && !spec.agent_memory {
        return Err(CliError(format!(
            "{} has no memory of its own, so it cannot learn. Turn `agent_memory` on with `ranzip agent edit {}`.",
            args.agent, args.agent
        )));
    }
    let saved = hub.save_spec(spec, Some("learning".into())).await?;
    report(printer, "Made", &saved)?;
    Ok(Exit::Done)
}

async fn show(hub: &Hub, printer: Printer, args: AgentShowArgs) -> Result<Exit, CliError> {
    let (agent, version) = hub.agent_version(&args.agent, args.version).await?;
    if printer.json {
        print_json(&json!({"agent": agent, "version": version}))?;
    } else {
        describe(&version.spec, version.version, &version.hash);
    }
    Ok(Exit::Done)
}

fn report(printer: Printer, what: &str, imported: &Imported) -> Result<(), CliError> {
    if printer.json {
        return print_json(&json!({
            "agent": imported.agent.slug.as_str(), "version": imported.version.version,
            "created": imported.created, "changed": imported.changed
        }));
    }
    let slug = imported.agent.slug.as_str();
    if imported.created {
        eprintln!("{what} {slug} (v{}).", imported.version.version);
    } else if imported.changed {
        eprintln!("{slug} is now at v{}.", imported.version.version);
    } else {
        eprintln!("{slug} is unchanged (v{}).", imported.version.version);
    }
    Ok(())
}

async fn create(hub: &Hub, printer: Printer, args: AgentCreateArgs) -> Result<Exit, CliError> {
    if hub.agent(&args.agent).await.is_ok() {
        return Err(CliError(format!(
            "There is already an agent called {}. `ranzip agent edit {}` changes it.",
            args.agent, args.agent
        )));
    }
    let imported = if let Some(file) = &args.from_file {
        let text = read_agent_file(file)?;
        // The name is new (checked above), so there is nothing the file could widen.
        hub.import_agent(&text, Some(&args.agent), Some("created from a file".into()), false).await?
    } else {
        let instructions = args
            .instructions
            .clone()
            .ok_or_else(|| CliError("Give --instructions \"…\" or --from-file FILE.md.".into()))?;
        let slug = ranzip_core::AgentSlug::new(&args.agent).map_err(CliError)?;
        let mut spec =
            AgentSpec::new(slug, args.name.clone().unwrap_or_else(|| args.agent.clone()), args.model.clone());
        spec.description = args.description.clone().unwrap_or_default();
        spec.instructions = instructions;
        spec.tools = args.tools.clone();
        spec.access = args.access.clone();
        spec.permissions = Some(AgentPermissions::new(args.level.unwrap_or(PermissionLevel::ReadFreely)));
        spec.learning = match args.learning {
            Some(LearningArg::Off) => None,
            Some(LearningArg::Suggest) => Some(Learning { mode: LearningMode::Suggest, model: None }),
            Some(LearningArg::Automatic) | None => Some(Learning::automatic()),
        };
        for name in &args.skills {
            let record = hub.skill(name).await?;
            spec.skills.push(ranzip_core::SkillPin { name: record.name, hash: record.hash });
        }
        hub.create_agent(spec, Some("created".into())).await?
    };
    report(printer, "Made", &imported)?;
    Ok(Exit::Done)
}

/// A draft goes to standard output as an agent file, so that it can be read, changed and then kept with `agent create`.
async fn draft(home: &Path, hub: &Hub, printer: Printer, args: AgentDraftArgs) -> Result<Exit, CliError> {
    let router = open_router(home, &args.models)?;
    let model = args.models.model.as_ref().map_or_else(|| "default".to_string(), |choice| choice.label());
    let made = hub.draft_agent(&args.description, &model, router.as_ref(), &CancellationToken::new()).await?;
    let file = format::render(&made.spec, None);
    if printer.json {
        print_json(&json!({"slug": made.spec.slug, "file": file, "dropped": made.dropped, "needs": made.needs,
            "model": made.model, "cost_micros": made.cost_micros}))?;
        return Ok(Exit::Done);
    }
    print!("{file}");
    eprintln!("\nDrafted by {} for {}. Nothing was saved.", made.model, money(made.cost_micros));
    for left in &made.dropped {
        match left {
            Dropped::Server(name) => eprintln!("Left out: the server {name}, which is not here or is turned off."),
            Dropped::Site(host) => eprintln!("Left out: {host}, which your description does not name."),
            Dropped::Level(level) => eprintln!("Left out: the level {level}; a draft is never trusted."),
        }
    }
    for need in &made.needs {
        eprintln!("The model says it also needs: {need}");
    }
    eprintln!(
        "Save the file above, read it, and keep it with `ranzip agent create {} --from-file FILE.md`.",
        made.spec.slug
    );
    Ok(Exit::Done)
}

fn editor_command() -> Result<String, CliError> {
    ["VISUAL", "EDITOR"]
        .iter()
        .filter_map(|k| std::env::var(k).ok())
        .find(|v| !v.trim().is_empty())
        .ok_or_else(|| CliError("Set $VISUAL or $EDITOR to the editor you want, for example `EDITOR=nano`.".into()))
}

async fn edit(hub: &Hub, printer: Printer, arg: AgentSlugArg) -> Result<Exit, CliError> {
    let editor = editor_command()?;
    let original = hub.agent_text(&arg.agent, None).await?;
    let dir = tempfile::tempdir().map_err(|e| CliError(e.to_string()))?;
    let path = dir.path().join(format!("{}.md", arg.agent));
    std::fs::write(&path, &original).map_err(|e| CliError(e.to_string()))?;
    let status = if cfg!(windows) {
        std::process::Command::new("cmd").arg("/C").arg(format!("{editor} \"{}\"", path.display())).status()
    } else {
        std::process::Command::new("sh").arg("-c").arg(format!("{editor} \"$1\"")).arg("sh").arg(&path).status()
    }
    .map_err(|e| CliError(format!("The editor could not be started: {e}")))?;
    if !status.success() {
        return Err(CliError("The editor did not finish normally, so nothing was saved.".into()));
    }
    let edited = std::fs::read_to_string(&path).map_err(|e| CliError(e.to_string()))?;
    // The person wrote this change in their own editor.
    let imported = hub.import_agent(&edited, Some(&arg.agent), Some("edited".into()), true).await?;
    report(printer, "Made", &imported)?;
    Ok(Exit::Done)
}

async fn avatar(hub: &Hub, printer: Printer, args: AgentAvatarArgs) -> Result<Exit, CliError> {
    let (_, version) = hub.agent(&args.agent).await?;
    let mut spec = version.spec;
    if args.image.is_none() && !args.no_image && args.emoji.is_none() && args.color.is_none() {
        if printer.json {
            print_json(&json!({"agent": args.agent, "avatar": spec.avatar}))?;
        } else {
            println!("Emoji        {}", spec.avatar.emoji);
            println!("Colour       {}", spec.avatar.color);
            match &spec.avatar.image {
                Some(hash) => match hub.picture(hash).await? {
                    Some(picture) => {
                        let (width, height) = picture.size();
                        println!(
                            "Picture      {} {width}×{height}, {} KB ({})",
                            picture.kind().mime(),
                            picture.bytes().len().div_ceil(1024),
                            short(hash)
                        );
                    }
                    None => println!("Picture      missing ({})", short(hash)),
                },
                None => println!("Picture      none"),
            }
        }
        return Ok(Exit::Done);
    }
    if let Some(path) = &args.image {
        spec.avatar.image = Some(hub.put_picture(read_picture(path)?).await?);
    }
    if args.no_image {
        spec.avatar.image = None;
    }
    if let Some(emoji) = args.emoji {
        spec.avatar.emoji = emoji;
    }
    if let Some(color) = args.color {
        spec.avatar.color = color;
    }
    let saved = hub.save_spec(spec, Some("new avatar".into())).await?;
    report(printer, "Made", &saved)?;
    Ok(Exit::Done)
}

/// A picture file, reading no more of it than a picture can be.
fn read_picture(path: &std::path::Path) -> Result<Vec<u8>, CliError> {
    let cannot = |e: std::io::Error| CliError(format!("{} cannot be read: {e}", path.display()));
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .map_err(cannot)?
        .take(ranzip_core::MAX_PICTURE_BYTES as u64 + 1)
        .read_to_end(&mut bytes)
        .map_err(cannot)?;
    Ok(bytes)
}

/// An agent file's text, reading no more of it than an agent file can be.
fn read_agent_file(path: &std::path::Path) -> Result<String, CliError> {
    let cannot = |e: std::io::Error| CliError(format!("{} cannot be read: {e}", path.display()));
    let mut text = String::new();
    std::fs::File::open(path)
        .map_err(cannot)?
        .take(format::MAX_AGENT_FILE as u64 + 1)
        .read_to_string(&mut text)
        .map_err(cannot)?;
    if text.len() > format::MAX_AGENT_FILE {
        return Err(CliError(format::too_large()));
    }
    Ok(text)
}

async fn import(hub: &Hub, printer: Printer, args: AgentImportArgs) -> Result<Exit, CliError> {
    let text = read_agent_file(&args.file)?;
    if let Some(dir) = &args.skills {
        let parsed = format::parse(&text).map_err(CliError)?;
        for skill in &parsed.skills {
            // The name comes from the file: it must be a skill's name before it names a folder.
            if !ranzip_core::valid_skill_name(&skill.name) {
                return Err(CliError(format!("“{}” is not a skill's name.", skill.name)));
            }
            let folder = dir.join(&skill.name);
            if folder.is_dir() {
                let record = hub.import_skill(&folder).await?;
                eprintln!("Skill {} imported ({}).", record.name, short(&record.hash));
            }
        }
    }
    let imported = hub
        .import_agent(&text, args.rename.as_deref(), args.note.clone(), args.accept_wider)
        .await
        .map_err(|e| match ranzip_core::Coded::reason(&e).code {
            "agent.widens_access" => CliError(format!("{e} Run it again with --accept-wider to accept that.")),
            _ => e.into(),
        })?;
    report(printer, "Imported", &imported)?;
    Ok(Exit::Done)
}

async fn export(hub: &Hub, args: AgentExportArgs) -> Result<Exit, CliError> {
    let text = hub.export_agent(&args.agent, args.version).await?;
    match &args.output {
        Some(path) => {
            std::fs::write(path, &text).map_err(|e| CliError(format!("{} cannot be written: {e}", path.display())))?;
            eprintln!("Wrote {}.", path.display());
        }
        None => print!("{text}"),
    }
    if let Some(dir) = &args.with_skills {
        let written = hub.export_skills(&args.agent, args.version, dir).await?;
        eprintln!(
            "Skills written to {}: {}.",
            dir.display(),
            if written.is_empty() { "none".into() } else { written.join(", ") }
        );
    }
    Ok(Exit::Done)
}

async fn versions(hub: &Hub, printer: Printer, arg: AgentSlugArg) -> Result<Exit, CliError> {
    let (agent, _) = hub.agent(&arg.agent).await?;
    let versions = hub.agents.versions(&tenant_of(hub), agent.id).await?;
    if printer.json {
        print_json(&versions)?;
    } else {
        for v in &versions {
            let current = if v.version == agent.current_version { "  ← current" } else { "" };
            println!(
                "v{:<3} {}  {}  {}{current}",
                v.version,
                short(&v.hash),
                when(v.created_at),
                v.note.as_deref().unwrap_or("")
            );
        }
    }
    Ok(Exit::Done)
}

async fn diff(hub: &Hub, printer: Printer, args: AgentDiffArgs) -> Result<Exit, CliError> {
    let lines = hub.diff_agent(&args.agent, args.from, args.to).await?;
    if printer.json {
        let rows: Vec<_> = lines
            .iter()
            .map(|l| {
                let change = match l.kind {
                    Line::Same => "same",
                    Line::Added => "added",
                    Line::Removed => "removed",
                };
                json!({"change": change, "text": l.text})
            })
            .collect();
        print_json(&rows)?;
        return Ok(Exit::Done);
    }
    if lines.iter().all(|l| l.kind == Line::Same) {
        eprintln!("v{} and v{} are the same.", args.from, args.to);
    }
    for l in lines.iter().filter(|l| l.kind != Line::Same) {
        println!("{} {}", if l.kind == Line::Added { '+' } else { '-' }, l.text);
    }
    Ok(Exit::Done)
}

async fn rollback(hub: &Hub, printer: Printer, args: AgentRollbackArgs) -> Result<Exit, CliError> {
    let version = hub.rollback_agent(&args.agent, args.version).await?;
    if printer.json {
        print_json(&json!({"agent": args.agent, "version": version.version}))?;
    } else {
        eprintln!("{} is now at v{}, a copy of v{}.", args.agent, version.version, args.version);
    }
    Ok(Exit::Done)
}

async fn archive(hub: &Hub, printer: Printer, args: AgentArchiveArgs) -> Result<Exit, CliError> {
    let agent = hub.archive_agent(&args.agent, !args.undo).await?;
    if printer.json {
        print_json(&json!({"agent": args.agent, "archived": agent.archived}))?;
    } else {
        eprintln!("{} is {}.", args.agent, if agent.archived { "archived" } else { "shown again" });
    }
    Ok(Exit::Done)
}

async fn remove(home: &Path, tenant: &TenantId, printer: Printer, args: AgentRemoveArgs) -> Result<Exit, CliError> {
    let database = database_path(home);
    let retention = SqliteRetention::open(&database)?;
    let memory = SqliteMemoryStore::open(&database)?;
    let uses = {
        let workflows = SqliteWorkflowStore::open(&database)?;
        let org = SqliteOrgStore::open(&database)?;
        let places = AgentPlaces { workflows: &workflows, org: &org, memory: &memory, retention: &retention };
        open_hub(home, tenant)?.agent_uses(&args.agent, places).await?
    };
    let agent = &args.agent;
    if !uses.reports.is_empty() {
        return Err(CliError(format!(
            "{agent} cannot go yet: {} answer to it. Move them to somebody else first (`ranzip worker edit`).",
            uses.reports.join(", ")
        )));
    }
    if let Some(department) = &uses.leads {
        return Err(CliError(format!("{agent} cannot go yet: it leads {department}. Choose another lead first.")));
    }
    if !args.yes {
        return Err(CliError(format!(
            "This deletes {agent} with all its versions and evaluation cases, and cannot be undone.{} Add --yes to do it (or `ranzip agent archive {agent}` to only hide it).",
            described(&uses, &args)
        )));
    }
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let result = async {
        if uses.worker {
            let by = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "cli".into());
            app.workforce.fire(&AgentSlug::new(agent).map_err(CliError)?, &by).await?;
        }
        if args.conversations {
            // Tasks and reports read what their runs answered before the answers go.
            app.projects.reconcile().await?;
            app.workforce.reconcile().await?;
        }
        let options = DeleteAgent { conversations: args.conversations, memory: args.memory };
        Ok::<_, CliError>(app.hub.delete_agent(agent, options, &app.engine, &retention, &memory).await?)
    }
    .await;
    app.shutdown().await;
    let done = result?;
    if printer.json {
        print_json(&json!({"agent": agent, "removed": true, "runs": done.runs, "forgotten": done.forgotten}))?;
    } else {
        eprintln!("{agent} was deleted.");
        if !done.runs.deleted.is_empty() || !done.runs.kept.is_empty() {
            eprintln!(
                "Conversations: {} run(s) deleted, {} left whole.",
                done.runs.deleted.len(),
                done.runs.kept.len()
            );
        }
        for kept in &done.runs.kept {
            eprintln!("  {} stays: {}.", kept.id, crate::commands::kept_because(kept.why));
        }
        if done.forgotten > 0 {
            eprintln!("Forgot {} thing(s) it remembered.", done.forgotten);
        }
    }
    Ok(Exit::Done)
}

/// Where an agent about to be deleted is used, and what the choices would take with it.
fn described(uses: &AgentUses, args: &AgentRemoveArgs) -> String {
    let mut text = String::new();
    let mut used = Vec::new();
    for (what, names) in
        [("teams", &uses.teams), ("workflows", &uses.workflows), ("agents that may ask it", &uses.delegators)]
    {
        if !names.is_empty() {
            used.push(format!("{what}: {}", names.join(", ")));
        }
    }
    if !used.is_empty() {
        text.push_str(&format!(" It is used by {}.", used.join("; ")));
    }
    if uses.worker {
        text.push_str(" It works in the organisation and is let go.");
    }
    if uses.conversations > 0 {
        let verb = if args.conversations { "are deleted" } else { "stay unless you add --conversations" };
        text.push_str(&format!(" Its {} conversation(s) {verb}.", uses.conversations));
    }
    if uses.memories > 0 {
        let verb = if args.memory { "are forgotten" } else { "stay unless you add --memory" };
        text.push_str(&format!(" The {} thing(s) it remembers {verb}.", uses.memories));
    }
    text
}

async fn add(hub: &Hub, printer: Printer, args: AgentAddArgs) -> Result<Exit, CliError> {
    let done = hub.add_template(&args.template, args.rename.as_deref()).await?;
    if printer.json {
        print_json(&json!({
            "agent": done.imported.agent.slug.as_str(), "version": done.imported.version.version,
            "created": done.imported.created, "skills": done.skills.iter().map(|s| &s.name).collect::<Vec<_>>(),
            "cases": done.cases
        }))?;
    } else {
        report(printer, "Added", &done.imported)?;
        let names: Vec<&str> = done.skills.iter().map(|s| s.name.as_str()).collect();
        let skills = if names.is_empty() { String::new() } else { format!("Skills: {}. ", names.join(", ")) };
        eprintln!(
            "{skills}Evaluation cases: {}. Try it: ranzip run --agent {} \"…\"",
            done.cases, done.imported.agent.slug
        );
    }
    Ok(Exit::Done)
}

async fn templates(hub: &Hub, printer: Printer) -> Result<Exit, CliError> {
    let all = hub.templates().await?;
    if printer.json {
        let rows: Vec<_> = all
            .iter()
            .map(|t| json!({"template": t.id, "category": t.category.id(), "name": t.name, "description": t.description, "skills": t.skills, "cases": t.cases, "installed": t.installed}))
            .collect();
        print_json(&rows)?;
    } else {
        let mut under = None;
        for t in &all {
            if under != Some(t.category) {
                println!("{}{}", if under.is_some() { "\n" } else { "" }, t.category.name());
                under = Some(t.category);
            }
            println!(
                "  {:<17} {} {:<18} {}{}",
                t.id,
                t.emoji,
                t.name,
                shorten(&t.description, 70),
                if t.installed { "  (added)" } else { "" }
            );
        }
    }
    Ok(Exit::Done)
}

// ---------------------------------------------------------------------------------------------------------------------
// ranzip skill

pub async fn skill(home: &Path, tenant: &TenantId, printer: Printer, command: SkillCommand) -> Result<Exit, CliError> {
    let hub = open_hub(home, tenant)?;
    match command {
        SkillCommand::List => {
            let skills = hub.skills_list().await?;
            if printer.json {
                print_json(&skills)?;
            } else if skills.is_empty() {
                eprintln!("No skills yet. `ranzip skill import FOLDER` adds one.");
            } else {
                for s in &skills {
                    println!(
                        "{:<24} {}  {} file(s)  {}",
                        s.name,
                        short(&s.hash),
                        s.files.len(),
                        shorten(&s.description, 56)
                    );
                }
            }
        }
        SkillCommand::Show(SkillNameArg { name }) => {
            let s = hub.skill(&name).await?;
            if printer.json {
                print_json(&s)?;
            } else {
                println!("Skill        {} ({})", s.name, short(&s.hash));
                println!("About        {}", s.description);
                if let Some(v) = &s.license {
                    println!("License      {v}");
                }
                if let Some(v) = &s.compatibility {
                    println!("Works with   {v}");
                }
                if let Some(v) = &s.source {
                    println!("From         {v}");
                }
                if !s.allowed_tools.is_empty() {
                    println!("Asks for     {}  (shown only: a skill never grants anything)", s.allowed_tools.join(" "));
                }
                for f in &s.files {
                    println!("File         {:<40} {} bytes", f.path, f.size);
                }
                if !s.packages.is_empty() {
                    let state = hub.skill_packages(&s.name).await?;
                    match state.approval {
                        Some(a) => println!("Approved     by {}", a.by),
                        None => println!("Approved     no: `ranzip skill approve {}`", s.name),
                    }
                }
                for p in &s.packages {
                    let runs = match (p.is_native(), processor(&p.url)) {
                        (true, Some(processor)) => format!("container only, {processor}"),
                        (true, None) => "container only".to_string(),
                        (false, _) => "sandbox".to_string(),
                    };
                    println!(
                        "Package      {} {} {}  {} bytes  {runs}",
                        p.ecosystem.as_str(),
                        p.name,
                        p.version,
                        p.size
                    );
                }
            }
        }
        SkillCommand::Import(SkillImportArgs { path }) => {
            let s = hub.import_skill(&path).await?;
            if printer.json {
                print_json(&s)?;
            } else {
                eprintln!("Skill {} imported ({}, {} files).", s.name, short(&s.hash), s.files.len());
            }
        }
        SkillCommand::Lock(SkillLockArgs { folder }) => {
            let path = folder.join("SKILL.md");
            let text = std::fs::read_to_string(&path)
                .map_err(|e| CliError(format!("{} could not be read: {e}", path.display())))?;
            let (meta, _) = parse_skill_md(&text, None).map_err(CliError)?;
            if meta.requirements.is_empty() {
                eprintln!("{} declares no dependencies: there is nothing to lock.", meta.name);
                return Ok(Exit::Done);
            }
            let locked = lock::lock(&meta.requirements, &lock::Registries::default()).await.map_err(CliError)?;
            let rewritten = lock::rewrite(&text, &locked).map_err(CliError)?;
            std::fs::write(&path, rewritten)
                .map_err(|e| CliError(format!("{} could not be written: {e}", path.display())))?;
            if printer.json {
                print_json(&locked.iter().filter_map(Requirement::package).collect::<Vec<_>>())?;
            } else {
                for r in &locked {
                    println!("{}", r.line());
                }
                eprintln!("Locked {} package file(s) into {}. Import the skill again.", locked.len(), path.display());
            }
        }
        SkillCommand::Approve(SkillApproveArgs { name, yes }) => {
            let state = hub.skill_packages(&name).await?;
            // Approving again fetches what is missing (a file, the container image) and asks nothing new.
            if let Some(approval) = &state.approval {
                hub.approve_skill(&name, &state.record.hash, &approval.by).await?;
                eprintln!("The packages of {name} are already approved by {}; what they need is here.", approval.by);
                return Ok(Exit::Done);
            }
            eprintln!("The skill {name} needs these packages:");
            for p in &state.record.packages {
                let runs = match (p.is_native(), processor(&p.url)) {
                    (true, Some(processor)) => format!("runs only in a container, for {processor}"),
                    (true, None) => "runs only in a container".to_string(),
                    (false, _) => "runs in the sandbox".to_string(),
                };
                eprintln!(
                    "  {} {} {}  {} bytes, {runs}\n    {}",
                    p.ecosystem.as_str(),
                    p.name,
                    p.version,
                    p.size,
                    p.url
                );
            }
            if !yes {
                if !std::io::stdin().is_terminal() {
                    return Err(CliError(
                        "Approving packages needs your confirmation: run this on a terminal, or add --yes.".into(),
                    ));
                }
                if !ask_yes("Fetch them and let this skill's scripts use them?") {
                    return Ok(Exit::Cancelled);
                }
            }
            hub.approve_skill(&name, &state.record.hash, "you").await?;
            eprintln!(
                "Approved. Each file was fetched, checked against its SHA-256 and is checked again before every use."
            );
        }
        SkillCommand::Remove(SkillNameArg { name }) => {
            hub.remove_skill(&name).await?;
            eprintln!("Skill {name} was forgotten. Its files stay until `ranzip skill gc`.");
        }
        SkillCommand::Gc => {
            let report = hub.clean_skills().await?;
            if printer.json {
                print_json(&json!({"removed": report.removed, "bytes": report.bytes}))?;
            } else {
                eprintln!("{} skill folder(s) deleted, {} bytes freed.", report.removed, report.bytes);
            }
        }
    }
    Ok(Exit::Done)
}

// ---------------------------------------------------------------------------------------------------------------------
// ranzip eval

pub async fn eval(home: &Path, tenant: &TenantId, printer: Printer, command: EvalCommand) -> Result<Exit, CliError> {
    if let EvalCommand::Run(args) = command {
        return eval_run(home, tenant, printer, args).await;
    }
    if let EvalCommand::Collect(args) = command {
        return eval_collect(home, tenant, printer, args).await;
    }
    if let EvalCommand::Suite(args) = command {
        return eval_suite(home, tenant, printer, args).await;
    }
    if let EvalCommand::RunDelete(args) = command {
        return eval_run_delete(home, tenant, printer, args).await;
    }
    let hub = open_hub(home, tenant)?;
    match command {
        EvalCommand::Add(args) => eval_add(&hub, printer, args).await,
        EvalCommand::List(arg) => eval_list(&hub, printer, arg).await,
        EvalCommand::Remove(args) => eval_remove(&hub, printer, args).await,
        EvalCommand::Runs(arg) => eval_runs(&hub, printer, arg).await,
        EvalCommand::Show(arg) => eval_show(&hub, printer, arg).await,
        EvalCommand::Compare(args) => eval_compare(&hub, printer, args).await,
        EvalCommand::Run(_) | EvalCommand::Suite(_) | EvalCommand::Collect(_) | EvalCommand::RunDelete(_) => {
            unreachable!("handled above")
        }
    }
}

fn read_cases(file: &Path) -> Result<Vec<EvalCase>, CliError> {
    let mut text = String::new();
    if file == Path::new("-") {
        std::io::stdin().read_to_string(&mut text).map_err(|e| CliError(e.to_string()))?;
    } else {
        text =
            std::fs::read_to_string(file).map_err(|e| CliError(format!("{} cannot be read: {e}", file.display())))?;
    }
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| CliError(format!("That is not JSON: {e}")))?;
    let items = match value {
        serde_json::Value::Array(items) => items,
        single => vec![single],
    };
    items
        .into_iter()
        .map(|v| serde_json::from_value::<EvalCase>(v).map_err(|e| CliError(format!("A case is not valid: {e}"))))
        .collect()
}

async fn eval_add(hub: &Hub, printer: Printer, args: EvalAddArgs) -> Result<Exit, CliError> {
    let (agent, _) = hub.agent(&args.agent).await?;
    let cases = read_cases(&args.file)?;
    for case in &cases {
        case.validate().map_err(|e| CliError(format!("{}: {e}", case.name)))?;
    }
    let now = ranzip_core::Clock::now(&ranzip_core::SystemClock);
    let mut names = Vec::new();
    for case in cases {
        names.push(case.name.clone());
        hub.agents.put_eval_case(&tenant_of(hub), agent.id, case, now).await?;
    }
    if printer.json {
        print_json(&json!({"agent": args.agent, "cases": names}))?;
    } else {
        eprintln!("{} case(s) saved for {}: {}.", names.len(), args.agent, names.join(", "));
    }
    Ok(Exit::Done)
}

async fn eval_list(hub: &Hub, printer: Printer, arg: AgentSlugArg) -> Result<Exit, CliError> {
    let (agent, _) = hub.agent(&arg.agent).await?;
    let cases = hub.agents.eval_cases(&tenant_of(hub), agent.id).await?;
    if printer.json {
        print_json(&cases)?;
    } else if cases.is_empty() {
        eprintln!("{} has no cases yet. `ranzip eval add {} FILE.json` adds some.", arg.agent, arg.agent);
    } else {
        for c in &cases {
            let judge = if c.case.judge.is_some() { " +judge" } else { "" };
            println!("{:<32} {} check(s){judge}  {}", c.case.name, c.case.checks.len(), c.case.tags.join(","));
        }
    }
    Ok(Exit::Done)
}

async fn eval_remove(hub: &Hub, printer: Printer, args: EvalRemoveArgs) -> Result<Exit, CliError> {
    let (agent, _) = hub.agent(&args.agent).await?;
    if !hub.agents.remove_eval_case(&tenant_of(hub), agent.id, &args.case).await? {
        return Err(CliError(format!("{} has no case called {}.", args.agent, args.case)));
    }
    if printer.json {
        print_json(&json!({"agent": args.agent, "removed": args.case}))?;
    } else {
        eprintln!("Case {} was deleted.", args.case);
    }
    Ok(Exit::Done)
}

fn money(micros: u64) -> String {
    if micros == 0 { "free".into() } else { format!("${:.4}", micros as f64 / 1_000_000.0) }
}

fn print_run(run: &EvalRun, slug: &str) {
    println!("{slug} v{} · {} · run {} · {}", run.version, run.model, run.id, run.status);
    for r in &run.results {
        let verdict = if r.passed { "PASS" } else { "FAIL" };
        let score = r.judge.as_ref().map(|j| format!(", judge {}/5", j.score)).unwrap_or_default();
        println!(
            "  {verdict}  {:<32} {} step(s), {} tool call(s), {}{score}",
            r.case,
            r.steps,
            r.tool_calls,
            money(r.cost_micros)
        );
        if !r.passed {
            if let Some(error) = &r.error {
                println!("        ✗ {error}");
            }
            for c in r.checks.iter().filter(|c| !c.passed) {
                println!("        ✗ {}: {}", c.check, shorten(&c.detail, 100));
            }
            if let Some(j) = r.judge.as_ref().filter(|j| !j.reasons.is_empty()) {
                println!("        judge: {}", shorten(&j.reasons, 100));
            }
        }
    }
    let passed = run.results.iter().filter(|r| r.passed).count();
    let cost: u64 = run.results.iter().map(|r| r.cost_micros).sum();
    println!("{passed}/{} passed, {}", run.results.len(), money(cost));
}

/// The engine an evaluation runs on, and the models to ask it for. A `script:<file>` model is read once, here, and asked for
/// by the name the engine knows it by.
fn eval_engine(
    home: &Path,
    tenant: &TenantId,
    models: &[String],
    local_only: bool,
) -> Result<(crate::app::App, Vec<String>), CliError> {
    let mut script: Option<crate::cli::ModelChoice> = None;
    let mut named = Vec::new();
    for model in models {
        if model.starts_with("script:") {
            let choice: crate::cli::ModelChoice = model.parse().map_err(CliError)?;
            if script.as_ref().is_some_and(|s| s != &choice) {
                return Err(CliError("One command can run one scripted model.".into()));
            }
            named.push(choice.label());
            script = Some(choice);
        } else {
            named.push(model.clone());
        }
    }
    Ok((open_engine(home, tenant, &ModelArgs { model: script, local_only })?, named))
}

/// One agent of a suite.
struct SuiteAgent {
    agent: String,
    tags: Vec<String>,
}

/// Read a suite file: `suite: NAME` and `agents:`, each a name or `{agent, tags}`.
fn read_suite(path: &Path) -> Result<(String, Vec<SuiteAgent>), CliError> {
    let text = read_agent_file(path)?;
    let value = ranzip_agents::yaml::parse(&text).map_err(CliError)?;
    let bad =
        || CliError("A suite file has `suite: NAME` and `agents:`, each a name or `{agent: NAME, tags: [..]}`.".into());
    let name = value["suite"].as_str().ok_or_else(bad)?.to_string();
    let agents = value["agents"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 50)
        .ok_or_else(bad)?
        .iter()
        .map(|entry| {
            let agent = entry.as_str().or_else(|| entry["agent"].as_str()).ok_or_else(bad)?.to_string();
            let tags = entry["tags"]
                .as_array()
                .map(|t| t.iter().filter_map(|v| v.as_str().map(str::to_string)).collect())
                .unwrap_or_default();
            Ok(SuiteAgent { agent, tags })
        })
        .collect::<Result<_, CliError>>()?;
    Ok((name, agents))
}

/// What a baseline keeps of each case: whether it passed, and the judge's score when there was one.
type Baseline = std::collections::BTreeMap<String, (bool, Option<u8>)>;

/// What got worse than the baseline allows, in sentences. Empty means nothing.
fn regressions(before: &Baseline, now: &Baseline, max_drop: f64) -> Vec<String> {
    let mut found = Vec::new();
    for (case, (passed, _)) in before {
        match now.get(case) {
            None => found.push(format!("{case} is in the baseline and did not run")),
            Some((false, _)) if *passed => found.push(format!("{case} passed before and fails now")),
            _ => {}
        }
    }
    let both: Vec<(f64, f64)> = before
        .iter()
        .filter_map(|(case, (_, score))| Some((f64::from((*score)?), f64::from(now.get(case)?.1?))))
        .collect();
    if !both.is_empty() {
        let n = both.len() as f64;
        let drop = both.iter().map(|(a, _)| a).sum::<f64>() / n - both.iter().map(|(_, b)| b).sum::<f64>() / n;
        if drop > max_drop {
            found.push(format!("the average graded score fell by {drop:.2}, more than {max_drop:.2}"));
        }
    }
    found
}

async fn eval_suite(home: &Path, tenant: &TenantId, printer: Printer, args: EvalSuiteArgs) -> Result<Exit, CliError> {
    let (suite, agents) = read_suite(&args.file)?;
    let before: Option<Baseline> = match &args.baseline {
        Some(path) => Some(serde_json::from_str(&read_agent_file(path)?)?),
        None => None,
    };
    let models: Vec<String> = args.model.iter().cloned().collect();
    let (app, named) = eval_engine(home, tenant, &models, args.local_only)?;
    let evaluator = Evaluator {
        engine: Arc::new(app.engine.clone()) as Arc<dyn ExecutionEngine>,
        store: app.hub.agents.clone(),
        resolver: app.router.clone(),
        judge: Some(app.router.clone() as Arc<dyn ModelGateway>),
    };
    let cancel = CancellationToken::new();
    let on_signal = cancel.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        on_signal.cancel();
    });
    let mut now = Baseline::new();
    let mut complete = true;
    for entry in &agents {
        let (agent, version) = app.hub.agent_version(&entry.agent, None).await?;
        let cases = app.hub.agents.eval_cases(tenant, agent.id).await?;
        let options = EvalOptions {
            model: named.first().cloned(),
            tags: entry.tags.clone(),
            concurrency: usize::from(args.concurrency),
            ..EvalOptions::default()
        };
        let run = evaluator
            .run(&agent, &version, cases, options, cancel.clone(), None)
            .await
            .map_err(|e| CliError(e.to_string()))?;
        complete &= run.status == "finished";
        if !printer.json {
            print_run(&run, agent.slug.as_str());
        }
        for result in &run.results {
            now.insert(
                format!("{}/{}", agent.slug, result.case),
                (result.passed, result.judge.as_ref().map(|j| j.score)),
            );
        }
    }
    app.shutdown().await;
    let found = before.as_ref().map(|b| regressions(b, &now, args.max_drop)).unwrap_or_default();
    let failed: Vec<&String> = now.iter().filter(|(_, (passed, _))| !passed).map(|(case, _)| case).collect();
    if let Some(path) = &args.write_baseline {
        std::fs::write(path, serde_json::to_string_pretty(&now)?)
            .map_err(|e| CliError(format!("{} cannot be written: {e}", path.display())))?;
    }
    if printer.json {
        print_json(&json!({"suite": suite, "cases": now, "failed": failed, "regressions": found}))?;
    } else {
        println!("\nSuite {suite}: {}/{} passed.", now.len() - failed.len(), now.len());
        for line in &found {
            println!("  ✗ {line}");
        }
    }
    // With a baseline the question is whether anything got worse; without one, whether everything passes.
    let ok = complete && if before.is_some() { found.is_empty() } else { failed.is_empty() };
    Ok(if ok { Exit::Done } else { Exit::Failed })
}

async fn eval_collect(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: EvalCollectArgs,
) -> Result<Exit, CliError> {
    let id: ranzip_core::EvalRunId =
        args.run.parse().map_err(|_| CliError("That is not an evaluation run id.".into()))?;
    let app = open_engine(home, tenant, &ModelArgs { model: None, local_only: args.local_only })?;
    let evaluator = Evaluator {
        engine: Arc::new(app.engine.clone()) as Arc<dyn ExecutionEngine>,
        store: app.hub.agents.clone(),
        resolver: app.router.clone(),
        judge: Some(app.router.clone() as Arc<dyn ModelGateway>),
    };
    let mut pause = std::time::Duration::from_secs(5);
    let run = loop {
        let run = evaluator.collect(tenant, id, CancellationToken::new()).await.map_err(|e| CliError(e.to_string()))?;
        if run.status != "pending_batch" || !args.wait {
            break run;
        }
        // Batches take minutes to hours: ask less and less often, up to every five minutes.
        tokio::select! {
            _ = tokio::time::sleep(pause) => pause = (pause * 2).min(std::time::Duration::from_secs(300)),
            _ = tokio::signal::ctrl_c() => break run,
        }
    };
    app.shutdown().await;
    let slug = app.hub.agents.agent(tenant, run.agent).await?.map_or_else(|| "agent".into(), |a| a.slug.to_string());
    if printer.json {
        print_json(&run)?;
    } else {
        print_run(&run, &slug);
        if run.status == "pending_batch" {
            eprintln!("Still waiting for the batch.");
        }
    }
    let passed = run.status == "finished" && run.results.iter().all(|r| r.passed);
    Ok(if passed || run.status == "pending_batch" { Exit::Done } else { Exit::Failed })
}

async fn eval_run(home: &Path, tenant: &TenantId, printer: Printer, args: EvalRunArgs) -> Result<Exit, CliError> {
    let (app, named) = eval_engine(home, tenant, &args.models, args.local_only)?;
    let (agent, version) = app.hub.agent_version(&args.agent, args.version).await?;
    let cases = app.hub.agents.eval_cases(tenant, agent.id).await?;
    let judge: Arc<dyn ModelGateway> = app.router.clone();
    let engine: Arc<dyn ExecutionEngine> = Arc::new(app.engine.clone());
    let evaluator =
        Evaluator { engine, store: app.hub.agents.clone(), resolver: app.router.clone(), judge: Some(judge) };
    let models: Vec<Option<String>> = if named.is_empty() { vec![None] } else { named.into_iter().map(Some).collect() };
    let cancel = CancellationToken::new();
    let on_signal = cancel.clone();
    tokio::spawn(async move {
        let _ = tokio::signal::ctrl_c().await;
        on_signal.cancel();
    });
    let mut all_passed = true;
    let mut outcome = Ok(());
    for model in models {
        let options = EvalOptions {
            model,
            offline: args.offline,
            tags: args.tags.clone(),
            concurrency: usize::from(args.concurrency),
            batch_judges: args.batch,
            ..EvalOptions::default()
        };
        match evaluator.run(&agent, &version, cases.clone(), options, cancel.clone(), None).await {
            Ok(run) => {
                let waiting = run.status == "pending_batch";
                all_passed &= waiting || (run.status == "finished" && run.results.iter().all(|r| r.passed));
                if printer.json {
                    print_json(&run)?;
                } else {
                    print_run(&run, agent.slug.as_str());
                    if waiting {
                        eprintln!("The judging waits in a batch: `ranzip eval collect {}` fetches it.", run.id);
                    }
                }
            }
            Err(error) => {
                outcome = Err(CliError(error.to_string()));
                break;
            }
        }
    }
    app.shutdown().await;
    outcome?;
    Ok(if all_passed { Exit::Done } else { Exit::Failed })
}

fn parse_run(text: &str) -> Result<EvalRunId, CliError> {
    text.parse()
        .map_err(|_| CliError(format!("“{text}” is not an evaluation run id. `ranzip eval runs AGENT` lists them.")))
}

async fn find_run(hub: &Hub, text: &str) -> Result<EvalRun, CliError> {
    let id = parse_run(text)?;
    hub.agents
        .eval_run(&tenant_of(hub), id)
        .await?
        .ok_or_else(|| CliError(format!("There is no evaluation run {text}.")))
}

async fn eval_runs(hub: &Hub, printer: Printer, arg: AgentSlugArg) -> Result<Exit, CliError> {
    let (agent, _) = hub.agent(&arg.agent).await?;
    let runs = hub.agents.eval_runs(&tenant_of(hub), agent.id, 50).await?;
    if printer.json {
        print_json(&runs)?;
    } else if runs.is_empty() {
        eprintln!("{} has no evaluation runs yet. `ranzip eval run {}` makes one.", arg.agent, arg.agent);
    } else {
        for r in &runs {
            let passed = r.results.iter().filter(|x| x.passed).count();
            println!(
                "{}  v{:<3} {:<16} {}  {passed}/{} passed  {}",
                r.id,
                r.version,
                shorten(&r.model, 16),
                when(r.started_at),
                r.results.len(),
                r.status
            );
        }
    }
    Ok(Exit::Done)
}

async fn eval_run_delete(
    home: &Path,
    tenant: &TenantId,
    printer: Printer,
    args: EvalRunDeleteArgs,
) -> Result<Exit, CliError> {
    let found = find_run(&open_hub(home, tenant)?, &args.run).await?;
    if !args.yes {
        let batch = if found.status == "pending_batch" {
            " It still waits for a batch: its verdicts are then never collected, and the provider may still bill it."
        } else {
            ""
        };
        return Err(CliError(format!(
            "This deletes the evaluation run {} with the runs its {} case(s) made, and cannot be undone. What they cost stays.{batch} Add --yes to do it.",
            found.id,
            found.results.len()
        )));
    }
    let retention = SqliteRetention::open(&database_path(home))?;
    let app = open_engine(home, tenant, &ModelArgs::default_demo())?;
    let done = app.hub.delete_eval_run(found.id, &app.engine, &retention).await;
    app.shutdown().await;
    let done = done?;
    if printer.json {
        print_json(&json!({"run": found.id, "removed": true, "runs": done}))?;
    } else {
        eprintln!("The evaluation run was deleted, with {} run(s) of its cases.", done.deleted.len());
    }
    Ok(Exit::Done)
}

async fn eval_show(hub: &Hub, printer: Printer, arg: EvalRunArg) -> Result<Exit, CliError> {
    let run = find_run(hub, &arg.run).await?;
    let slug = hub
        .agents
        .agent(&tenant_of(hub), run.agent)
        .await?
        .map(|a| a.slug.to_string())
        .unwrap_or_else(|| "(deleted agent)".into());
    if printer.json {
        print_json(&run)?;
    } else {
        print_run(&run, &slug);
    }
    Ok(Exit::Done)
}

async fn eval_compare(hub: &Hub, printer: Printer, args: EvalCompareArgs) -> Result<Exit, CliError> {
    let (before, after) = (find_run(hub, &args.before).await?, find_run(hub, &args.after).await?);
    if before.agent != after.agent {
        return Err(CliError("These runs are of different agents; compare runs of one agent.".into()));
    }
    let rows = compare(&before, &after);
    if printer.json {
        let out: Vec<_> = rows
            .iter()
            .map(|r| {
                json!({
                    "case": r.case, "change": format!("{:?}", r.change), "cost_delta_micros": r.cost_delta_micros,
                    "steps_delta": r.steps_delta, "score_delta": r.score_delta
                })
            })
            .collect();
        print_json(&out)?;
    } else {
        println!("v{} · {}   →   v{} · {}", before.version, before.model, after.version, after.model);
        for r in &rows {
            let mark = match r.change {
                Change::StillPasses => "same  pass",
                Change::StillFails => "same  FAIL",
                Change::Fixed => "FIXED",
                Change::Broke => "BROKE",
                Change::OnlyInOne => "only in one",
            };
            let score = r.score_delta.map(|d| format!(", judge {d:+}")).unwrap_or_default();
            println!("  {mark:<11} {:<32} steps {:+}, cost {:+} µ${score}", r.case, r.steps_delta, r.cost_delta_micros);
        }
    }
    let broke = rows.iter().any(|r| r.change == Change::Broke);
    Ok(if broke { Exit::Failed } else { Exit::Done })
}

// ---------------------------------------------------------------------------------------------------------------------
// ranzip team

pub async fn team(home: &Path, tenant: &TenantId, printer: Printer, command: TeamCommand) -> Result<Exit, CliError> {
    let hub = open_hub(home, tenant)?;
    match command {
        TeamCommand::List => {
            let teams = hub.teams().await?;
            if printer.json {
                print_json(&teams.iter().map(team_json).collect::<Vec<_>>())?;
            } else if teams.is_empty() {
                eprintln!(
                    "No teams yet. `ranzip team templates` lists ready-made ones; `ranzip team add --template NAME` adds one."
                );
            } else {
                for t in &teams {
                    let members: Vec<String> = t.team.members.iter().map(ToString::to_string).collect();
                    let flag = if t.missing.is_empty() {
                        String::new()
                    } else {
                        format!("  (missing: {})", t.missing.join(", "))
                    };
                    println!("{:<18} lead {:<16} asks {}{flag}", t.team.slug, t.team.lead, members.join(", "));
                }
            }
        }
        TeamCommand::Show(TeamNameArg { team }) => {
            let t = hub.team(&team).await?;
            if printer.json {
                print_json(&team_json(&t))?;
            } else {
                println!("Team         {} {}", t.team.avatar.emoji, t.team.slug);
                println!("Name         {}", t.team.name);
                println!("About        {}", t.team.description);
                println!("Lead         {}", t.team.lead);
                println!(
                    "Asks         {}",
                    t.team.members.iter().map(ToString::to_string).collect::<Vec<_>>().join(", ")
                );
                if !t.missing.is_empty() {
                    println!(
                        "Missing      {}  (archived or removed: `ranzip team edit` fixes the team)",
                        t.missing.join(", ")
                    );
                }
                println!("\nRun it:      ranzip run --team {} \"…\"", t.team.slug);
            }
        }
        TeamCommand::Export(args) => {
            let text = hub.export_team(&args.team, args.version).await?;
            match &args.output {
                Some(path) => {
                    std::fs::write(path, &text)
                        .map_err(|e| CliError(format!("{} cannot be written: {e}", path.display())))?;
                    eprintln!("Wrote {}.", path.display());
                }
                None => print!("{text}"),
            }
        }
        TeamCommand::Import(args) => {
            let text = read_agent_file(&args.file)?;
            let saved = hub
                .import_team(&text, args.rename.as_deref(), args.note.clone(), args.accept_wider)
                .await
                .map_err(|e| match ranzip_core::Coded::reason(&e).code {
                    "team.widens_access" => CliError(format!("{e} Run it again with --accept-wider to accept that.")),
                    _ => e.into(),
                })?;
            report_team(printer, "Imported", &saved)?;
        }
        TeamCommand::Versions(TeamNameArg { team }) => {
            let versions = hub.team_history(&team).await?;
            if printer.json {
                print_json(
                    &versions
                        .iter()
                        .map(|v| json!({"version": v.team.version, "note": v.note, "created_at": v.created_at}))
                        .collect::<Vec<_>>(),
                )?;
            } else {
                for (index, v) in versions.iter().enumerate() {
                    let current = if index == 0 { "  ← current" } else { "" };
                    println!(
                        "v{:<3} lead {:<16} {} member(s)  {}{current}",
                        v.team.version,
                        v.team.lead,
                        v.team.members.len(),
                        v.note.as_deref().unwrap_or("")
                    );
                }
            }
        }
        TeamCommand::Diff(args) => {
            let lines = hub.diff_team(&args.team, args.from, args.to).await?;
            if printer.json {
                let rows: Vec<_> = lines
                    .iter()
                    .map(|l| {
                        let change = match l.kind {
                            Line::Same => "same",
                            Line::Added => "added",
                            Line::Removed => "removed",
                        };
                        json!({"change": change, "text": l.text})
                    })
                    .collect();
                print_json(&rows)?;
            } else {
                for l in lines.iter().filter(|l| l.kind != Line::Same) {
                    println!("{} {}", if l.kind == Line::Added { '+' } else { '-' }, l.text);
                }
            }
        }
        TeamCommand::Rollback(args) => {
            let saved = hub.rollback_team(&args.team, args.version).await?;
            if printer.json {
                print_json(&team_json(&saved))?;
            } else {
                eprintln!("{} is now at v{}, a copy of v{}.", args.team, saved.team.version, args.version);
            }
        }
        TeamCommand::Create(args) => {
            let slug = ranzip_core::AgentSlug::new(&args.team).map_err(CliError)?;
            if hub.team(&args.team).await.is_ok() {
                return Err(CliError(format!(
                    "There is already a team called {}. `ranzip team edit {}` changes it.",
                    args.team, args.team
                )));
            }
            let saved = hub.save_team(make_team(&hub, slug, &args)?).await?;
            report_team(printer, "Made", &saved)?;
        }
        TeamCommand::Edit(args) => {
            let current = hub.team(&args.team).await?.team;
            let mut next = current.clone();
            if let Some(lead) = &args.lead {
                next.lead = ranzip_core::AgentSlug::new(lead).map_err(CliError)?;
            }
            for name in &args.add {
                let slug = ranzip_core::AgentSlug::new(name).map_err(CliError)?;
                if !next.members.contains(&slug) {
                    next.members.push(slug);
                }
            }
            for name in &args.remove {
                next.members.retain(|m| m.as_str() != name);
            }
            if let Some(name) = &args.name {
                next.name = name.clone();
            }
            if let Some(description) = &args.description {
                next.description = description.clone();
            }
            if next == current {
                eprintln!("{} is unchanged.", args.team);
                return Ok(Exit::Done);
            }
            let saved = hub.save_team(next).await?;
            report_team(printer, "Changed", &saved)?;
        }
        TeamCommand::Remove(args) => {
            hub.team(&args.team).await?;
            if !args.yes {
                return Err(CliError(format!(
                    "This deletes the team {} (its agents stay). Add --yes to do it.",
                    args.team
                )));
            }
            hub.remove_team(&args.team).await?;
            eprintln!("{} was deleted.", args.team);
        }
        TeamCommand::Add(TeamAddArgs { template }) => {
            let done = hub.add_team_template(&template).await?;
            if printer.json {
                print_json(&json!({
                    "team": done.team.slug.as_str(),
                    "added": done.added.iter().map(|a| a.imported.agent.slug.as_str()).collect::<Vec<_>>(),
                }))?;
            } else {
                let added: Vec<&str> = done.added.iter().map(|a| a.imported.agent.slug.as_str()).collect();
                eprintln!(
                    "Added the team {} (lead {}). Agents added: {}. Try it: ranzip run --team {} \"…\"",
                    done.team.slug,
                    done.team.lead,
                    if added.is_empty() { "none, they were already here".to_string() } else { added.join(", ") },
                    done.team.slug
                );
            }
        }
        TeamCommand::Templates => {
            let all = hub.team_templates().await?;
            if printer.json {
                let rows: Vec<_> = all
                    .iter()
                    .map(|t| json!({"template": t.id, "name": t.name, "description": t.description, "lead": t.lead, "members": t.members, "installed": t.installed}))
                    .collect();
                print_json(&rows)?;
            } else {
                for t in &all {
                    println!(
                        "{:<14} {} {:<14} {}  (lead {}, asks {}){}",
                        t.id,
                        t.emoji,
                        t.name,
                        shorten(&t.description, 60),
                        t.lead,
                        t.members.join(", "),
                        if t.installed { "  (added)" } else { "" }
                    );
                }
            }
        }
    }
    Ok(Exit::Done)
}

fn make_team(hub: &Hub, slug: ranzip_core::AgentSlug, args: &TeamCreateArgs) -> Result<ranzip_core::Team, CliError> {
    let members: Vec<ranzip_core::AgentSlug> = args
        .members
        .iter()
        .map(|m| ranzip_core::AgentSlug::new(m.as_str()).map_err(CliError))
        .collect::<Result<_, _>>()?;
    Ok(ranzip_core::Team {
        tenant: tenant_of(hub),
        name: args.name.clone().unwrap_or_else(|| args.team.clone()),
        slug,
        description: args.description.clone().unwrap_or_default(),
        avatar: Default::default(),
        lead: ranzip_core::AgentSlug::new(args.lead.as_str()).map_err(CliError)?,
        members,
        updated_at: Timestamp(0),
        version: 1,
    })
}

fn team_json(t: &ranzip_hub::teams::TeamCard) -> serde_json::Value {
    json!({
        "team": t.team.slug.as_str(), "version": t.team.version, "name": t.team.name, "description": t.team.description,
        "lead": t.team.lead.as_str(), "members": t.team.members.iter().map(|m| m.as_str()).collect::<Vec<_>>(),
        "missing": t.missing,
    })
}

fn report_team(printer: Printer, what: &str, saved: &ranzip_hub::teams::TeamCard) -> Result<(), CliError> {
    if printer.json {
        print_json(&team_json(saved))
    } else {
        eprintln!("{what} the team {} (lead {}, asks {}).", saved.team.slug, saved.team.lead, saved.team.members.len());
        Ok(())
    }
}

/// The processor a native wheel was built for, when its file name says.
fn processor(url: &str) -> Option<&'static str> {
    let file = url.strip_suffix(".whl")?;
    if file.ends_with("_x86_64") || file.ends_with("_amd64") {
        Some("x86-64")
    } else if file.ends_with("_aarch64") || file.ends_with("_arm64") {
        Some("ARM64")
    } else {
        None
    }
}
