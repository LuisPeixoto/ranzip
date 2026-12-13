//! The hub's agent operations: a file in, a version out; the same file again changes nothing; a run is built from a version.

use ranzip_agents::starters;
use std::sync::Arc;

use ranzip_agents::{AgentAsk, ModelResolver};
use ranzip_core::{AgentSlug, AgentStore, PermissionLevel, SkillFile, SkillRecord, TemplateWords, TenantId, Timestamp};
use ranzip_hub::Hub;
use ranzip_providers::MemoryStore;
use ranzip_runtime::InMemoryToolRegistry;
use std::collections::BTreeMap;

struct Anything;

impl ModelResolver for Anything {
    fn candidates(&self, model: &str) -> Result<Vec<(Option<String>, String)>, String> {
        Ok(vec![(None, model.to_string())])
    }
}

fn hub() -> (Hub, tempfile::TempDir) {
    let dir = tempfile::tempdir().unwrap();
    let hub =
        Hub::open(dir.path(), TenantId::local(), Arc::new(MemoryStore::new()), Arc::new(InMemoryToolRegistry::new()))
            .unwrap();
    (hub, dir)
}

const FILE: &str = "---\nranzip: agent/1\nslug: writer\nname: Writer\ndescription: Edits text.\nmodels:\n  default: demo\ntools:\n  - clock.now\n---\n\nYou edit text kindly.\n";

#[tokio::test]
async fn a_file_makes_an_agent_and_the_same_file_again_changes_nothing() {
    let (hub, _dir) = hub();
    let first = hub.import_agent(FILE, None, Some("from a file".into()), false).await.unwrap();
    assert!(first.created && first.changed);
    assert_eq!((first.agent.slug.as_str(), first.version.version), ("writer", 1));

    let again = hub.import_agent(FILE, None, None, false).await.unwrap();
    assert!(!again.created && !again.changed, "the same content is not a new version");
    assert_eq!(again.agent.current_version, 1);

    let edited = FILE.replace("kindly", "kindly and briefly");
    let second = hub.import_agent(&edited, None, Some("shorter".into()), false).await.unwrap();
    assert!(!second.created && second.changed);
    assert_eq!(second.version.version, 2);

    // Exporting gives back what was imported, and exporting an old version gives the old text.
    let newest = hub.export_agent("writer", None).await.unwrap();
    assert!(newest.contains("kindly and briefly") && newest.contains("version: 2"), "{newest}");
    let oldest = hub.export_agent("writer", Some(1)).await.unwrap();
    assert!(!oldest.contains("briefly") && oldest.contains("version: 1"));
    let again = hub.import_agent(&newest, None, None, false).await.unwrap();
    assert!(!again.changed, "an exported file imports as no change");
    assert!(hub.export_agent("writer", Some(9)).await.unwrap_err().to_string().contains("no version 9"));
    assert!(hub.agent("nobody").await.unwrap_err().to_string().contains("ranzip agent list"));
}

#[tokio::test]
async fn rename_imports_under_another_slug_and_rollback_and_diff_work() {
    let (hub, _dir) = hub();
    hub.import_agent(FILE, None, None, false).await.unwrap();
    let copy = hub.import_agent(FILE, Some("writer-two"), None, false).await.unwrap();
    assert!(copy.created);
    assert_eq!(copy.agent.slug.as_str(), "writer-two");
    assert!(hub.import_agent(FILE, Some("Not A Slug"), None, false).await.is_err());

    hub.import_agent(&FILE.replace("kindly", "sternly"), None, None, false).await.unwrap();
    let lines = hub.diff_agent("writer", 1, 2).await.unwrap();
    assert!(lines.iter().any(|l| l.text.contains("sternly")), "{lines:?}");
    let back = hub.rollback_agent("writer", 1).await.unwrap();
    assert_eq!((back.version, back.note.as_deref()), (3, Some("rollback to v1")));
    assert!(hub.export_agent("writer", None).await.unwrap().contains("kindly"));
}

#[tokio::test]
async fn a_skill_named_in_a_file_is_pinned_to_the_librarys_current_version_or_the_import_says_what_is_missing() {
    let (hub, _dir) = hub();
    let with_skill = FILE.replace("tools:", "skills:\n  - checklist\ntools:");
    let error = hub.import_agent(&with_skill, None, None, false).await.unwrap_err().to_string();
    assert!(error.contains("checklist") && error.contains("not in the library"), "{error}");

    // A record whose files are not in the library does not count: a run would fail on it.
    let hash = "a".repeat(64);
    let fake = SkillRecord {
        name: "checklist".into(),
        hash: hash.clone(),
        description: "A checklist.".into(),
        files: vec![SkillFile { path: "SKILL.md".into(), size: 1, sha256: hash.clone() }],
        license: None,
        compatibility: None,
        metadata: Default::default(),
        allowed_tools: vec![],
        packages: Vec::new(),
        source: None,
        imported_at: Timestamp(1),
    };
    hub.agents.record_skill(hub.tenant(), fake).await.unwrap_or_else(|_| panic!("record"));
    let error = hub.import_agent(&with_skill, None, None, false).await.unwrap_err().to_string();
    assert!(
        error.contains("checklist") && error.contains("not in the library") && error.contains("--skills"),
        "{error}"
    );

    let real = hub
        .skills
        .import_files(
            vec![("SKILL.md".into(), b"---\nname: checklist\ndescription: A checklist.\n---\nCheck it.\n".to_vec())],
            Some("checklist"),
            None,
            Timestamp(2),
        )
        .unwrap();
    let hash = real.hash.clone();
    hub.agents.record_skill(hub.tenant(), real).await.unwrap_or_else(|_| panic!("record"));
    let done = hub.import_agent(&with_skill, None, None, false).await.unwrap();
    assert_eq!(done.version.spec.skills[0].hash, hash);
    let file = hub.export_agent("writer", None).await.unwrap();
    assert!(file.contains(&format!("checklist@sha256:{hash}")), "{file}");
}

#[tokio::test]
async fn a_run_is_built_from_a_version_and_the_version_is_chosen_by_number() {
    let (hub, _dir) = hub();
    hub.import_agent(FILE, None, None, false).await.unwrap();
    hub.import_agent(&FILE.replace("kindly", "sternly"), None, None, false).await.unwrap();
    let ask = |p: &str| AgentAsk { prompt: p.into(), ..AgentAsk::default() };
    let newest = hub.prepare_agent_run("writer", None, ask("edit this"), &Anything).await.unwrap();
    assert!(newest.request.instructions.unwrap().contains("sternly"));
    assert_eq!(newest.agent.as_ref().unwrap().version, 2);
    let old = hub.prepare_agent_run("writer", Some(1), ask("edit this"), &Anything).await.unwrap();
    assert!(old.request.instructions.unwrap().contains("kindly"));
    assert_eq!(old.agent.unwrap().version, 1);
    assert!(newest.grants.allows(&ranzip_core::Permission::use_tool("clock.now")));
    assert!(hub.prepare_agent_run("writer", Some(7), ask("x"), &Anything).await.is_err());
}

#[tokio::test]
async fn a_skill_is_imported_listed_removed_and_its_files_are_only_cleaned_when_nothing_names_them() {
    let (hub, dir) = hub();
    let folder = dir.path().join("src").join("checklist");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("SKILL.md"),
        "---\nname: checklist\ndescription: A checklist. Use before shipping.\n---\n\nTick the boxes.\n",
    )
    .unwrap();
    let record = hub.import_skill(&folder).await.unwrap();
    assert_eq!(record.name, "checklist");
    assert_eq!(hub.skills_list().await.unwrap().len(), 1);
    assert_eq!(hub.skill("checklist").await.unwrap().hash, record.hash);
    assert!(hub.skill("nothing").await.unwrap_err().to_string().contains("ranzip skill list"));
    assert!(hub.import_skill(&dir.path().join("src").join("absent")).await.is_err());

    // An agent pins it; removing the skill keeps its files for that agent.
    let file = FILE.replace("tools:", "skills:\n  - checklist\ntools:");
    hub.import_agent(&file, None, None, false).await.unwrap();
    hub.remove_skill("checklist").await.unwrap();
    assert!(hub.skill("checklist").await.is_err());
    let report = hub.clean_skills().await.unwrap();
    assert_eq!(report.removed, 0, "the agent still names it");
    assert!(hub.skills.has(&record.hash));

    // With the agent gone, nothing names it and cleaning removes the files.
    let (agent, _) = hub.agent("writer").await.unwrap();
    hub.agents.remove_agent(hub.tenant(), agent.id).await.unwrap();
    let report = hub.clean_skills().await.unwrap();
    assert_eq!(report.removed, 1);
    assert!(!hub.skills.has(&record.hash));
    assert!(!hub.registry_has_skill_tools(), "nothing is registered until the app asks");
    hub.register_native_tools().unwrap();
    assert!(hub.registry_has_skill_tools());
    // The application and the browser are offered to the runs that were granted them, and each of them says why it asks.
    use ranzip_core::ToolRegistry as _;
    for id in ranzip_core::BROWSER_TOOLS {
        let tool = hub.registry.get(id).unwrap_or_else(|| panic!("{id} is not registered"));
        assert!(tool.spec().requires_approval && !tool.spec().annotations.open_world, "{id}");
    }
}

#[tokio::test]
async fn the_templates_are_listed_and_installing_one_brings_its_skills_cases_and_a_pinned_agent() {
    let (hub, _dir) = hub();
    let before = hub.templates().await.unwrap();
    assert_eq!(
        before.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(),
        starters::all().iter().map(|s| s.id).collect::<Vec<_>>()
    );
    assert!(before.iter().all(|t| !t.installed && t.cases >= 3 && !t.description.is_empty()));
    for id in ["researcher", "code-reviewer", "data-analyst", "research-lead", "writer"] {
        assert!(before.iter().any(|t| t.id == id && !t.skills.is_empty()), "{id} comes with its skill");
    }

    let done = hub.add_template("data-analyst", None).await.unwrap();
    assert!(done.imported.created);
    assert_eq!((done.skills.len(), done.cases), (1, 3));
    let (agent, version) = hub.agent("data-analyst").await.unwrap();
    assert_eq!(version.spec.skills.len(), 1);
    assert_eq!(version.spec.skills[0].name, "csv-profiling");
    assert_eq!(version.spec.skills[0].hash, done.skills[0].hash, "the agent pins the exact skill that was imported");
    assert!(hub.skills.has(&done.skills[0].hash), "and its files are in the library");
    let cases = hub.agents.eval_cases(&TenantId::local(), agent.id).await.unwrap();
    assert_eq!(cases.len(), 3);
    assert!(hub.templates().await.unwrap().iter().any(|t| t.id == "data-analyst" && t.installed));

    // Installing again is safe: nothing new is written.
    let again = hub.add_template("data-analyst", None).await.unwrap();
    assert!(!again.imported.created && !again.imported.changed);
    assert_eq!(again.skills[0].hash, done.skills[0].hash);
    assert_eq!(
        hub.agents.eval_cases(&TenantId::local(), agent.id).await.unwrap().len(),
        3,
        "cases are replaced by name"
    );
    assert_eq!(hub.agents.versions(&TenantId::local(), agent.id).await.unwrap().len(), 1);

    // A copy under another name has its own cases.
    let copy = hub.add_template("data-analyst", Some("my-analyst")).await.unwrap();
    assert!(copy.imported.created);
    assert_eq!(hub.agents.eval_cases(&TenantId::local(), copy.imported.agent.id).await.unwrap().len(), 3);

    let error = hub.add_template("nope", None).await.unwrap_err().to_string();
    assert!(error.contains("no template called nope") && error.contains("researcher"), "{error}");
}

#[tokio::test]
async fn every_template_installs_and_makes_a_run_that_carries_its_skill_tools() {
    let (hub, _dir) = hub();
    for info in hub.templates().await.unwrap() {
        hub.add_template(&info.id, None).await.unwrap();
        let new = hub
            .prepare_agent_run(&info.id, None, AgentAsk { prompt: "hello".into(), ..AgentAsk::default() }, &Anything)
            .await
            .unwrap_or_else(|e| panic!("{}: {e}", info.id));
        let binding = new.agent.as_ref().unwrap();
        assert_eq!((binding.slug.as_str(), binding.version), (info.id.as_str(), 1));
        assert_eq!(binding.skills.len(), info.skills.len());
        let carries = !info.skills.is_empty();
        let instructions = new.request.instructions.as_deref().unwrap_or("");
        assert_eq!(instructions.contains("<available_skills>"), carries, "{}", info.id);
        assert_eq!(new.grants.allows(&ranzip_core::Permission::use_tool("skill.load")), carries, "{}", info.id);
    }
}

#[tokio::test]
async fn a_starter_team_installs_its_agents_once_and_never_overwrites_what_a_person_changed() {
    let (hub, _dir) = hub();
    let templates = hub.team_templates().await.unwrap();
    assert_eq!(templates.iter().map(|t| t.id.as_str()).collect::<Vec<_>>(), ["research-desk"]);
    assert!(!templates[0].installed);

    // The researcher was added earlier and changed by a person.
    hub.add_template("researcher", None).await.unwrap();
    let mine =
        hub.export_agent("researcher", None).await.unwrap().replace("careful researcher", "very careful researcher");
    hub.import_agent(&mine, None, Some("my change".into()), false).await.unwrap();

    let done = hub.add_team_template("research-desk").await.unwrap();
    let added: Vec<&str> = done.added.iter().map(|a| a.imported.agent.slug.as_str()).collect();
    assert_eq!(added, ["research-lead", "writer"], "only what was missing");
    assert_eq!(done.team.lead.as_str(), "research-lead");
    assert_eq!(done.team.members.iter().map(|m| m.as_str()).collect::<Vec<_>>(), ["researcher", "writer"]);
    assert!(
        hub.export_agent("researcher", None).await.unwrap().contains("very careful researcher"),
        "their change stays"
    );
    assert_eq!(hub.agent("researcher").await.unwrap().0.current_version, 2);

    let card = hub.team("research-desk").await.unwrap();
    assert!(card.missing.is_empty());
    assert_eq!((card.lead.as_ref().unwrap().slug.as_str(), card.members.len()), ("research-lead", 2));
    assert!(hub.team_templates().await.unwrap()[0].installed);
    // Doing it again changes nothing and adds nothing.
    let again = hub.add_team_template("research-desk").await.unwrap();
    assert!(again.added.is_empty());
    let error = hub.add_team_template("nope").await.unwrap_err().to_string();
    assert!(error.contains("no team template called nope") && error.contains("research-desk"), "{error}");
}

#[tokio::test]
async fn running_a_team_runs_its_lead_with_the_members_added_and_records_the_team() {
    let (hub, _dir) = hub();
    hub.add_team_template("research-desk").await.unwrap();
    let new = hub
        .prepare_team_run(
            "research-desk",
            AgentAsk { prompt: "Compare two things.".into(), ..AgentAsk::default() },
            &Anything,
        )
        .await
        .unwrap();
    let binding = new.agent.as_ref().unwrap();
    assert_eq!((binding.slug.as_str(), binding.team.as_deref()), ("research-lead", Some("research-desk")));
    use ranzip_core::{Action, Permission};
    assert!(new.grants.allows(&Permission::new(Action::Execute, "agent:researcher")));
    assert!(new.grants.allows(&Permission::new(Action::Execute, "agent:writer")));
    assert!(!new.grants.allows(&Permission::new(Action::Execute, "agent:code-reviewer")));
    assert!(new.grants.allows(&Permission::use_tool("agents.delegate")));
    let text = new.request.instructions.unwrap();
    assert!(
        text.contains("<available_agents>") && text.contains("- researcher:") && text.contains("- writer:"),
        "{text}"
    );
    assert!(
        hub.prepare_team_run("nobody", AgentAsk::default(), &Anything)
            .await
            .unwrap_err()
            .to_string()
            .contains("no team called nobody")
    );
}

#[tokio::test]
async fn a_team_needs_agents_that_exist_and_says_so_when_one_goes_away() {
    let (hub, _dir) = hub();
    hub.import_agent(FILE, None, None, false).await.unwrap();
    let team = |lead: &str, members: &[&str]| ranzip_core::Team {
        tenant: TenantId::local(),
        slug: ranzip_core::AgentSlug::new("duo").unwrap(),
        name: "Duo".into(),
        description: String::new(),
        avatar: Default::default(),
        lead: ranzip_core::AgentSlug::new(lead).unwrap(),
        members: members.iter().map(|m| ranzip_core::AgentSlug::new(*m).unwrap()).collect(),
        updated_at: Timestamp(1),
        version: 1,
    };
    let error = hub.save_team(team("writer", &["ghost"])).await.unwrap_err().to_string();
    assert!(error.contains("no agent called ghost"), "{error}");
    hub.import_agent(&FILE.replace("slug: writer", "slug: helper"), None, None, false).await.unwrap();
    let saved = hub.save_team(team("writer", &["helper"])).await.unwrap();
    assert!(saved.missing.is_empty());

    // The member is removed later: the team still lists it, and a run says what is wrong instead of starting.
    hub.remove_agent("helper").await.unwrap();
    let card = hub.team("duo").await.unwrap();
    assert_eq!(card.missing, ["helper"]);
    let error = hub
        .prepare_team_run("duo", AgentAsk { prompt: "go".into(), ..AgentAsk::default() }, &Anything)
        .await
        .unwrap_err()
        .to_string();
    assert!(error.contains("helper") && error.contains("not an agent any more"), "{error}");
    hub.remove_team("duo").await.unwrap();
    assert!(hub.remove_team("duo").await.unwrap_err().to_string().contains("no team called duo"));
    assert_eq!(hub.teams().await.unwrap().len(), 0);
}

#[tokio::test]
async fn an_archived_agent_does_not_run_alone_or_in_a_team() {
    let (hub, _dir) = hub();
    hub.add_team_template("research-desk").await.unwrap();
    let ask = || AgentAsk { prompt: "go".into(), ..AgentAsk::default() };
    hub.archive_agent("writer", true).await.unwrap();

    let error = hub.prepare_agent_run("writer", None, ask(), &Anything).await.unwrap_err().to_string();
    assert!(error.contains("writer") && error.contains("archived"), "{error}");
    let error = hub.prepare_agent_run("writer", Some(1), ask(), &Anything).await.unwrap_err().to_string();
    assert!(error.contains("archived"), "an old version of it neither: {error}");

    let card = hub.team("research-desk").await.unwrap();
    assert_eq!(card.missing, ["writer"]);
    let error = hub.prepare_team_run("research-desk", ask(), &Anything).await.unwrap_err().to_string();
    assert!(error.contains("writer") && error.contains("archived"), "{error}");

    hub.archive_agent("writer", false).await.unwrap();
    hub.prepare_team_run("research-desk", ask(), &Anything).await.unwrap();
}

#[tokio::test]
async fn packages_are_approved_for_the_version_a_person_looked_at() {
    let (hub, _dir) = hub();
    let parent = tempfile::tempdir().unwrap();
    let skill = parent.path().join("reports");
    std::fs::create_dir_all(&skill).unwrap();
    // The package's file, here already (as if fetched before): approving does not need the network.
    let bytes = b"a wheel";
    let sha: String = <sha2::Sha256 as sha2::Digest>::digest(bytes).iter().map(|b| format!("{b:02x}")).collect();
    let line = format!("pypi a==1 {} {sha} https://files.pythonhosted.org/p/a-1-py3-none-any.whl", bytes.len());
    let text = format!("---\nname: reports\ndescription: Reports.\ndependencies:\n  - {line}\n---\n\nSteps.\n");
    std::fs::write(skill.join("SKILL.md"), text).unwrap();
    let record = hub.import_skill(&skill).await.unwrap();
    std::fs::create_dir_all(_dir.path().join("packages")).unwrap();
    std::fs::write(_dir.path().join("packages").join(&sha), bytes).unwrap();

    let before = hub.skill_packages("reports").await.unwrap();
    assert!(before.approval.is_none() && before.present);
    let error = hub.approve_skill("reports", &"0".repeat(64), "ana").await.unwrap_err().to_string();
    assert!(error.contains("does not have that version"), "{error}");
    let after = hub.approve_skill("reports", &record.hash, "ana").await.unwrap();
    assert_eq!(after.approval.map(|a| a.by), Some("ana".to_string()));

    // Cleaning up keeps the files of the skills still in use and drops the rest.
    std::fs::write(_dir.path().join("packages").join("unused"), b"x").unwrap();
    hub.clean_skills().await.unwrap();
    assert!(_dir.path().join("packages").join(&sha).is_file());
    assert!(!_dir.path().join("packages").join("unused").exists());
}

#[tokio::test]
async fn a_new_agent_starts_empty_and_never_writes_over_another() {
    let (hub, _dir) = hub();
    let mut spec = hub.blank_agent().unwrap();
    assert_eq!(spec.permissions.as_ref().map(|p| p.level), Some(PermissionLevel::ReadFreely));
    assert!(spec.tools.is_empty() && spec.access.is_empty(), "nothing is given");
    spec.slug = AgentSlug::new("helper").unwrap();
    assert!(hub.create_agent(spec.clone(), None).await.is_err(), "it needs a name");
    spec.name = "Helper".into();
    let made = hub.create_agent(spec.clone(), Some("created".into())).await.unwrap();
    assert!(made.created && made.version.version == 1);

    spec.instructions = "Take over.".into();
    let taken = hub.create_agent(spec.clone(), None).await.unwrap_err();
    assert!(taken.to_string().contains("already an agent called helper"), "{taken}");
    hub.archive_agent("helper", true).await.unwrap();
    assert!(hub.create_agent(spec, None).await.is_err(), "an archived agent keeps its name");
    let (_, version) = hub.agent("helper").await.unwrap();
    assert_eq!((version.version, version.spec.instructions.as_str()), (1, ""), "untouched");
}

#[tokio::test]
async fn a_duplicate_has_the_definition_and_the_checks_of_the_original() {
    let (hub, _dir) = hub();
    let original = hub.import_agent(FILE, None, None, false).await.unwrap();
    let case = serde_json::from_value(serde_json::json!({
        "name": "greets", "prompt": "Say hello", "checks": [{"kind": "contains", "text": "hello"}]
    }))
    .unwrap();
    hub.agents.put_eval_case(&TenantId::local(), original.agent.id, case, Timestamp(1)).await.unwrap();

    let copy = hub.duplicate_agent("writer", "writer-copy", None).await.unwrap();
    assert_eq!((copy.agent.slug.as_str(), copy.version.spec.name.as_str()), ("writer-copy", "Writer (copy)"));
    assert_eq!(copy.version.spec.instructions, original.version.spec.instructions);
    assert_eq!(copy.version.spec.tools, ["clock.now"]);
    let cases = hub.agents.eval_cases(&TenantId::local(), copy.agent.id).await.unwrap();
    assert_eq!(cases.iter().map(|c| c.case.name.as_str()).collect::<Vec<_>>(), ["greets"]);

    let named = hub.duplicate_agent("writer", "second", Some("  Second  ")).await.unwrap();
    assert_eq!(named.version.spec.name, "Second");
    for (from, to) in [("writer", "second"), ("writer", "Not A Name"), ("nobody", "third")] {
        assert!(hub.duplicate_agent(from, to, None).await.is_err(), "{from} -> {to}");
    }
}

/// A small whole PNG.
fn png() -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    for (name, data) in
        [(&b"IHDR"[..], &[0u8, 0, 0, 8, 0, 0, 0, 8, 8, 6, 0, 0, 0][..]), (b"IDAT", &[9; 32]), (b"IEND", &[])]
    {
        bytes.extend((data.len() as u32).to_be_bytes());
        bytes.extend(name);
        bytes.extend(data);
        bytes.extend([0; 4]);
    }
    bytes
}

#[tokio::test]
async fn an_agents_picture_is_checked_travels_with_its_file_and_must_be_here_to_be_shown() {
    let (home, _dir) = hub();
    assert!(home.put_picture(b"<svg/>".to_vec()).await.unwrap_err().to_string().contains("PNG, JPEG or WebP"));
    let face = home.put_picture(png()).await.unwrap();
    assert_eq!(home.picture(&face).await.unwrap().unwrap().bytes(), png());
    assert!(home.picture("../x").await.unwrap().is_none());

    let mut spec = home.blank_agent().unwrap();
    spec.name = "Faced".into();
    spec.avatar.image = Some("0".repeat(64));
    let missing = home.create_agent(spec.clone(), None).await.unwrap_err().to_string();
    assert!(missing.contains("picture this names is not here"), "{missing}");
    spec.avatar.image = Some(face.clone());
    home.create_agent(spec, None).await.unwrap();
    assert_eq!(home.agent_cards(false).await.unwrap()[0].image.as_ref(), Some(&face));

    // The exported file carries the picture, so another computer has it too.
    let file = home.export_agent("new-agent", None).await.unwrap();
    assert!(file.contains("data:image/png;base64,"));
    let (away, _other) = hub();
    let named = ranzip_agents::format::parse(&file).unwrap();
    let only_named = ranzip_agents::format::render(&named.spec, None);
    assert!(away.import_agent(&only_named, None, None, false).await.is_err(), "a name alone is not the picture");
    let imported = away.import_agent(&file, None, None, false).await.unwrap();
    assert_eq!(imported.version.spec.avatar.image, Some(face.clone()));
    assert_eq!(away.export_agent("new-agent", None).await.unwrap(), file);

    // A team's too.
    let mut team = ranzip_core::Team {
        tenant: TenantId::local(),
        slug: AgentSlug::new("desk").unwrap(),
        name: "Desk".into(),
        description: String::new(),
        avatar: Default::default(),
        lead: AgentSlug::new("new-agent").unwrap(),
        members: Vec::new(),
        updated_at: Timestamp(0),
        version: 1,
    };
    team.avatar.image = Some("1".repeat(64));
    assert!(away.save_team(team.clone()).await.is_err());
    team.avatar.image = Some(face);
    away.save_team(team).await.unwrap();
    let file = away.export_team("desk", None).await.unwrap();
    away.remove_team("desk").await.unwrap();
    assert!(away.import_team(&file, None, None, false).await.unwrap().team.avatar.image.is_some());
}

#[tokio::test]
async fn a_template_can_be_added_under_the_words_of_the_persons_language() {
    let (hub, _dir) = hub();
    let words = TemplateWords { name: Some("Escritor".into()), description: Some("  Escreve e edita.  ".into()) };
    let done = hub.add_template_as("writer", None, &words).await.unwrap();
    assert!(done.imported.created);
    let (_, version) = hub.agent("writer").await.unwrap();
    assert_eq!((version.spec.name.as_str(), version.spec.description.as_str()), ("Escritor", "Escreve e edita."));
    let english = hub.templates().await.unwrap().into_iter().find(|t| t.id == "writer").unwrap();
    assert_eq!(english.name, "Writer", "the template itself is untouched");

    // Adding it again with the same words writes nothing new; blank words leave the template's own.
    assert!(!hub.add_template_as("writer", None, &words).await.unwrap().imported.changed);
    let blank = TemplateWords { name: Some("   ".into()), description: None };
    hub.add_template_as("researcher", None, &blank).await.unwrap();
    assert_eq!(hub.agent("researcher").await.unwrap().1.spec.name, "Researcher");

    // Words too long for an agent are refused like any other name.
    let long = TemplateWords { name: Some("x".repeat(81)), description: None };
    assert!(hub.add_template_as("translator", None, &long).await.is_err());
    assert!(hub.agent("translator").await.is_err(), "and nothing is made");
}

#[tokio::test]
async fn a_team_template_names_the_team_and_the_agents_it_adds() {
    let (hub, _dir) = hub();
    let template = hub.team_templates().await.unwrap().remove(0);
    let words = TemplateWords { name: Some("Equipe".into()), description: Some("Trabalha junta.".into()) };
    let lead = BTreeMap::from([(
        template.lead.clone(),
        TemplateWords { name: Some("Quem conduz".into()), description: None },
    )]);
    hub.add_team_template_as(&template.id, &words, &lead).await.unwrap();
    assert_eq!(hub.team(&template.id).await.unwrap().team.name, "Equipe");
    assert_eq!(hub.agent(&template.lead).await.unwrap().1.spec.name, "Quem conduz");
}

#[tokio::test]
async fn making_something_new_never_writes_over_what_is_here() {
    let (hub, _dir) = hub();
    let first = hub.add_template_new("writer", Some("scribe"), "Made by a plan.").await.unwrap();
    assert_eq!(first.imported.version.note.as_deref(), Some("Made by a plan."));
    assert!(first.imported.created);
    let taken = hub.add_template_new("writer", Some("scribe"), "Again.").await.unwrap_err().to_string();
    assert!(taken.contains("scribe"), "{taken}");
    assert_eq!(hub.agent("scribe").await.unwrap().1.version, 1);
    // Its examples can be put back when something ended between the agent and them.
    assert_eq!(hub.add_template_cases("writer", "scribe").await.unwrap(), first.cases);

    let team = ranzip_core::Team {
        tenant: ranzip_core::TenantId::local(),
        slug: ranzip_core::AgentSlug::new("desk").unwrap(),
        name: "Desk".into(),
        description: String::new(),
        avatar: Default::default(),
        lead: ranzip_core::AgentSlug::new("scribe").unwrap(),
        members: Vec::new(),
        updated_at: ranzip_core::Timestamp(0),
        version: 1,
    };
    hub.create_team(team.clone(), "Made by a plan.").await.unwrap();
    let mut other = team.clone();
    other.name = "Other".into();
    assert!(hub.create_team(other, "Again.").await.is_err());
    assert_eq!(hub.team("desk").await.unwrap().team.name, "Desk");

    assert!(hub.delete_archived_agent("scribe").await.is_err(), "archived first");
    hub.remove_team("desk").await.unwrap();
    hub.archive_agent("scribe", true).await.unwrap();
    hub.delete_archived_agent("scribe").await.unwrap();
    assert!(hub.agent("scribe").await.is_err());
}
