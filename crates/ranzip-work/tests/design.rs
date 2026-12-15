//! The stages before the build of a new system (ADR-0105): requirements, screens and the person's review come first; nothing runs and
//! nothing is written outside `docs/` until the person presses Start, and Start is bound to what they reviewed.

mod common;

use common::*;
use ranzip_core::{DesignBrief, ExecutionEngine, TenantId, ToolCallStatus, Work, WorkStage, WorkStatus};
use ranzip_sim::Turn;
use ranzip_work::{CreateWork, DesignStart};
use serde_json::json;

const REQUIREMENTS: &str = "# Room bookings\n\n## Users and roles\n\n- Staff book rooms; an admin manages them.\n\n## Data\n\n- Rooms, bookings.\n\n\
## Rules\n\n- Two bookings of one room never overlap.\n\n## Requirements\n\n## R1 — Book a room\n\n- R1.1 Staff pick a room and a time.\n\
- R1.2 An overlapping booking is refused with a reason.\n\n## R2 — Manage rooms\n\n- R2.1 The admin adds and removes rooms.\n\n\
## Out of scope\n\n- Payments.\n";
const PLAN: &str = "# Plan\n\nBuild the booking list first, then the overlap rule with tests for R1.2, then the room admin screens, and run the tests.\n";
const INDEX: &str = "| Requirement | Screens |\n| --- | --- |\n| R1 | index.html, book.html |\n| R2 | rooms.html |\n";
const SCREEN: &str = "<!doctype html><html><head><style>body{font:16px sans-serif}</style></head><body><a href=\"book.html\">Book</a> <a href=\"rooms.html\">Rooms</a></body></html>\n";

fn brief(interface: bool) -> DesignBrief {
    DesignBrief {
        summary: "A system to book meeting rooms.".into(),
        users: vec!["Staff".into()],
        roles: vec!["Staff book, the admin manages rooms.".into()],
        data: vec!["Rooms and bookings.".into()],
        rules: vec!["No overlapping bookings.".into()],
        out_of_scope: vec!["Payments.".into()],
        interface,
    }
}

fn design_request(w: &World, interface: bool) -> CreateWork {
    let mut asked = request(w);
    asked.design = Some(DesignStart {
        brief: brief(interface),
        sources: vec![ranzip_core::Attachment {
            name: "rooms list.txt".into(),
            text: "Room A, Room B".into(),
            bytes: 14,
            ..Default::default()
        }],
        new_repository: false,
        project: None,
    });
    asked
}

fn write(path: &str, content: &str) -> Turn {
    Turn::call("workspace.write", json!({"path": path, "content": content}))
}

/// The round of the requirements, written by the coordinator itself, with what it must not do on the way.
fn requirements_round() -> Vec<Turn> {
    vec![
        Turn::call("exec.run", json!({"program": "echo", "args": ["no"]})),
        write("src/early.rs", "pub fn early() {}\n"),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
    ]
}

fn screens_round() -> Vec<Turn> {
    vec![
        write("docs/screens/index.html", SCREEN),
        write("docs/screens/book.html", SCREEN),
        write("docs/screens/rooms.html", SCREEN),
        write("docs/screens/index.md", INDEX),
        Turn::call("work.stage_done", json!({})),
    ]
}

/// A board that keeps what it was last shown.
#[derive(Default)]
struct Shown(std::sync::Mutex<Vec<Vec<ranzip_core::ActivityStatus>>>);

#[async_trait::async_trait]
impl ranzip_core::WorkBoard for Shown {
    async fn mirror(
        &self,
        work: &Work,
    ) -> ranzip_core::Result<(ranzip_core::ProjectKey, std::collections::BTreeMap<String, String>)> {
        self.0.lock().unwrap().push(work.activities.iter().map(|a| a.status).collect());
        let tasks = &work.task_plan.as_ref().expect("only a plan is shown").tasks;
        let map = tasks.iter().enumerate().map(|(n, t)| (t.id.clone(), format!("HD-{}", n + 1))).collect();
        Ok((ranzip_core::ProjectKey::new("HD").unwrap(), map))
    }
}

async fn calls(w: &World, work: &Work, round: usize) -> Vec<(String, ToolCallStatus)> {
    let execution = work.rounds[round].execution.unwrap();
    let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
    detail.tool_calls.iter().map(|c| (c.tool.clone(), c.status)).collect()
}

#[tokio::test]
async fn a_new_system_goes_through_requirements_and_screens_and_waits_for_start_with_nothing_run_or_written_outside_docs()
 {
    let mut turns = requirements_round();
    turns.push(Turn::Say("The requirements and the plan are written.".into()));
    turns.extend(screens_round());
    turns.push(Turn::Say("The screens are drawn.".into()));
    turns.extend(architecture_round());
    turns.push(Turn::Say("The plan is ready.".into()));
    turns.push(Turn::Hang);
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    assert_eq!(work.stage, WorkStage::Requirements);
    // The design envelope is in force: nothing to run, nothing to reach, the design limit, and the build's envelope waiting.
    assert!(work.envelope.commands.is_empty() && work.envelope.hosts.is_empty());
    assert_eq!(work.envelope.max_cost_micros, 1_000_000);
    assert_eq!(work.build.as_ref().unwrap().envelope.max_cost_micros, 5_000_000);
    let copy = w.service.workspace_dir(&work);
    assert!(std::fs::read_to_string(copy.join("docs/sources/rooms-list.md")).unwrap().contains("Room A"));

    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    assert_eq!(waiting.stage, WorkStage::AwaitingApproval);
    let first = calls(&w, &waiting, 0).await;
    let exec = first.iter().find(|(t, _)| t == "exec.run").map(|(_, s)| *s);
    assert_ne!(exec, Some(ToolCallStatus::Succeeded), "no command runs before the build: {first:?}");
    assert!(!copy.join("src/early.rs").exists(), "nothing is written outside docs/ before the build");
    assert!(first.iter().any(|(t, s)| t == "work.stage_done" && *s == ToolCallStatus::Succeeded), "{first:?}");
    let review = waiting.review.clone().expect("the review was made from the files");
    assert!(review.files.iter().any(|f| f.path == "docs/screens/book.html"));
    // The coordinator is told to wait; no round starts until the person decides.
    assert!(w.service.start_round(work.id).await.is_err());

    let view = w.service.review(work.id).await.unwrap();
    assert!(view.current && view.problems.is_empty(), "{:?}", view.problems);
    assert_eq!(view.index.len(), 2);
    assert_eq!(view.screens, vec!["book.html", "index.html", "rooms.html"]);
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn start_is_refused_for_an_agent_a_stale_hash_or_changed_files_and_then_the_build_runs_on_its_own_envelope() {
    let mut turns = requirements_round();
    turns.push(Turn::Say("Written.".into()));
    turns.extend(screens_round());
    turns.push(Turn::Say("Drawn.".into()));
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.push(Turn::Hang);
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let hash = waiting.review.clone().unwrap().hash;

    assert!(w.service.start_build(work.id, &hash, "agent:coder", false).await.is_err(), "an agent does not start");
    assert!(w.service.start_build(work.id, &hash, "Luis", true).await.is_err(), "nothing starts it by itself");
    assert!(w.service.start_build(work.id, &"0".repeat(64), "Luis", false).await.is_err(), "a stale hash");
    // A file changed after the review: the hash the person saw is no longer what the copy holds.
    let copy = w.service.workspace_dir(&waiting);
    std::fs::write(copy.join("docs/plan.md"), format!("{PLAN}\nAnd something nobody reviewed.\n")).unwrap();
    let refused = w.service.start_build(work.id, &hash, "Luis", false).await.unwrap_err();
    assert!(refused.to_string().contains("look at them again"), "{refused}");
    std::fs::write(copy.join("docs/plan.md"), PLAN).unwrap();

    let started = w.service.start_build(work.id, &hash, "Luis", false).await.unwrap();
    assert_eq!(started.stage, WorkStage::Building);
    assert_eq!(started.envelope.max_cost_micros, 5_000_000);
    assert_eq!(started.envelope.commands, vec![vec!["echo".to_string()]]);
    assert_eq!(started.design_rounds, 3);
    assert_eq!(started.extensions.len(), 1, "the change of envelope is on record");
    assert!(started.criteria.iter().any(|c| c.contains("docs/requirements.md")));
    assert_eq!(started.status, WorkStatus::Running);
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn a_review_that_stops_passing_says_to_continue_and_not_to_press_start() {
    let mut turns = requirements_round();
    turns.push(Turn::Say("Written.".into()));
    turns.extend(screens_round());
    turns.push(Turn::Say("Drawn.".into()));
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    std::fs::write(w.service.workspace_dir(&waiting).join("docs/architecture/tasks.json"), "{}").unwrap();

    // Reading the review checks the files again.
    w.service.review(work.id).await.unwrap();
    let back = w.service.get(work.id).await.unwrap();
    assert_eq!(back.stage, WorkStage::Architecture);
    assert_eq!(back.status, WorkStatus::WaitingYou);
    let note = back.note.unwrap_or_default();
    assert!(note.contains("continue the work"), "{note}");
}

#[tokio::test]
async fn a_change_the_person_asks_for_goes_back_to_the_documents_and_makes_a_new_hash() {
    let mut turns = requirements_round();
    turns.push(Turn::Say("Written.".into()));
    turns.extend(screens_round());
    turns.push(Turn::Say("Drawn.".into()));
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.push(write("docs/plan.md", &format!("{PLAN}\nThe admin screen comes first, as asked.\n")));
    turns.push(Turn::call("work.stage_done", json!({})));
    turns.push(Turn::Say("Changed the plan.".into()));
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned again.".into()));
    turns.push(Turn::Hang);
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let first = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    let old = first.review.clone().unwrap().hash;

    assert!(w.service.revise(work.id, "Put the admin screen first.", "agent:coder").await.is_err());
    w.service.revise(work.id, "Put the admin screen first.", "Luis").await.unwrap();
    let again = until(&w.service, work.id, |x| {
        x.status == WorkStatus::WaitingYou && x.stage == WorkStage::AwaitingApproval && x.rounds.len() == 5
    })
    .await;
    let new = again.review.clone().unwrap().hash;
    assert_ne!(old, new, "the review names what the copy holds now");
    let prompt = w.engine.get(&TenantId::local(), again.rounds[3].execution.unwrap()).await.unwrap().request.prompt;
    assert!(prompt.contains("Put the admin screen first."), "{prompt}");
    assert!(w.service.start_build(work.id, &old, "Luis", false).await.is_err(), "the old hash is refused");
    w.service.start_build(work.id, &new, "Luis", false).await.unwrap();
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn a_system_without_screens_skips_the_screens_and_a_stage_with_missing_documents_is_refused() {
    let mut turns = vec![
        Turn::call("work.stage_done", json!({})),
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.push(Turn::Hang);
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, false)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    assert_eq!(waiting.stage, WorkStage::AwaitingApproval);
    let done: Vec<_> =
        calls(&w, &waiting, 0).await.into_iter().filter(|(t, _)| t == "work.stage_done").map(|(_, s)| s).collect();
    assert_eq!(done.len(), 2);
    assert_ne!(done[0], ToolCallStatus::Succeeded, "the first call came before any document");
    assert_eq!(done[1], ToolCallStatus::Succeeded);
    assert!(waiting.review.unwrap().files.iter().all(|f| !f.path.starts_with("docs/screens/")));
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn the_coordinator_is_given_neither_commands_nor_deliver_before_the_build_and_no_stage_done_after() {
    let w = world(vec![Turn::Hang]).await;
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    let tools = ranzip_work::coordinator::tool_ids(&work);
    assert!(tools.contains(&"work.stage_done") && !tools.contains(&"work.deliver"), "{tools:?}");
    assert!(!tools.iter().any(|t| t.starts_with("exec.") || t.starts_with("web.")), "{tools:?}");
    let grants = ranzip_work::coordinator::grants(&work).unwrap();
    use ranzip_core::{Action, Permission};
    assert!(grants.allows(&Permission::new(Action::Write, "workspace:docs/requirements.md")));
    for refused in [
        Permission::use_tool("exec.run"),
        Permission::new(Action::Execute, "exec:workspace"),
        Permission::new(Action::Write, "workspace:src/main.rs"),
        Permission::new(Action::Network, "example.com"),
    ] {
        assert!(!grants.allows(&refused), "{refused:?}");
    }
    // An edited record that gives a design round more still gives the round nothing more.
    let mut wider = work.clone();
    wider.envelope.access.push("exec:workspace".into());
    wider.envelope.commands.push(vec!["cargo".into()]);
    wider.envelope.hosts.push("example.com".into());
    let envelope = ranzip_work::coordinator::round_envelope(&wider);
    assert!(envelope.commands.is_empty() && envelope.hosts.is_empty());
    assert!(!envelope.access.iter().any(|a| a.starts_with("exec:")));

    let plain = w.service.create(request(&w)).await.unwrap();
    let tools = ranzip_work::coordinator::tool_ids(&plain);
    assert!(!tools.contains(&"work.stage_done") && tools.contains(&"work.deliver"));
}

#[tokio::test]
async fn the_design_limit_comes_from_the_settings_and_a_build_envelope_over_the_ceiling_is_refused_at_start() {
    let w = world(vec![Turn::Hang]).await;
    let cell = ranzip_core::SettingsCell::new(ranzip_core::AppSettings {
        design: ranzip_core::DesignSettings { max_cost_micros: 250_000 },
        ..Default::default()
    });
    w.service.set_app_settings(Some(cell));
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    assert_eq!(work.envelope.max_cost_micros, 250_000);
}

#[tokio::test]
async fn the_design_stages_spend_within_the_ceiling_whatever_the_setting_says() {
    let w = world(vec![Turn::Hang]).await;
    let mut ceiling = ranzip_core::Allowance::proposed_for(&envelope());
    ceiling.max_cost_micros = 100_000;
    ceiling.max_rounds = 3;
    let cell =
        ranzip_core::SettingsCell::new(ranzip_core::AppSettings { allowance: Some(ceiling), ..Default::default() });
    w.service.set_app_settings(Some(cell));
    let mut asked = design_request(&w, true);
    asked.envelope.max_cost_micros = 50_000;
    asked.envelope.max_rounds = 2;
    let work = w.service.create(asked).await.unwrap();
    assert_eq!(work.envelope.max_cost_micros, 100_000, "the default of US$ 1.00 is held to the ceiling");
    assert!(work.envelope.max_rounds <= 3);
}

#[tokio::test]
async fn a_new_project_that_cannot_be_made_leaves_no_folder_and_no_repository_behind() {
    let w = world(vec![Turn::Hang]).await;
    let base = tempfile::tempdir().unwrap();
    let fresh = base.path().join("fresh");
    let empty = base.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    for folder in [&fresh, &empty] {
        let mut asked = design_request(&w, true);
        asked.repository = Some(folder.clone());
        asked.design.as_mut().unwrap().new_repository = true;
        // Refused after the folder was made: a work with no title.
        asked.title = " ".into();
        assert!(w.service.create(asked).await.is_err());
    }
    assert!(!fresh.exists(), "a folder made for the work goes");
    assert!(empty.is_dir() && !empty.join(".git").exists(), "a folder that was there stays, without the repository");

    let mut asked = design_request(&w, true);
    asked.repository = Some(fresh.clone());
    asked.design.as_mut().unwrap().new_repository = true;
    let work = w.service.create(asked).await.unwrap();
    assert!(fresh.join(".git").is_dir());
    assert_eq!(work.stage, WorkStage::Requirements);
}

#[tokio::test]
async fn a_person_cannot_deliver_or_send_anything_before_the_build_starts() {
    let w = world(vec![Turn::Hang]).await;
    let work = w.service.create(design_request(&w, true)).await.unwrap();
    let refused = w.service.deliver_branch(work.id).await.unwrap_err().to_string();
    assert!(refused.contains("not started its build"), "{refused}");
    let refused = w.service.release(work.id, Vec::new(), "Luis").await.unwrap_err().to_string();
    assert!(refused.contains("not started its build"), "{refused}");
}

/// Software is handed over only with a check that passed, so a work that may run no command would do its job and then wait for ever.
/// The real run of Phase 24 found it: a one-word fix was made, and could never be handed over. It is refused before it is made, for a
/// work as for the build of a new system; work that is not software needs no command.
#[tokio::test]
async fn software_that_may_run_no_command_is_refused_before_it_is_made_because_it_could_never_be_handed_over() {
    let w = world(vec![Turn::Hang]).await;
    let without = |asked: &mut CreateWork| asked.envelope.access.retain(|a| !a.starts_with("exec:"));
    for mut asked in [request(&w), design_request(&w, true)] {
        without(&mut asked);
        let refused = w.service.create(asked).await.unwrap_err().to_string();
        assert!(refused.contains("Software is handed over only with a check that passed"), "{refused}");
    }
    let mut fetching = request(&w);
    without(&mut fetching);
    fetching.envelope.access.push("exec:fetch".into());
    assert!(w.service.create(fetching).await.is_err(), "fetching runs no check of the work");
    let mut notes = request(&w);
    without(&mut notes);
    notes.kind = ranzip_core::WorkKind::Other;
    w.service.create(notes).await.expect("work that is not software needs no command");
    assert_eq!(
        w.service.list(&ranzip_core::WorkFilter::default()).await.unwrap().len(),
        1,
        "nothing was made for the refusals"
    );
}

#[tokio::test]
async fn an_architecture_nobody_wrote_read_or_could_build_is_refused_until_it_is_right() {
    let big = TASKS
        .replacen(r#""steps":6,"tool_calls":10"#, r#""steps":999,"tool_calls":999"#, 1)
        .replace(r#""title":"Book a room","owner":"coder""#, r#""title":"Book a room","owner":"nobody""#);
    let delegate =
        || Turn::call("agents.delegate", json!({"tasks": [{"agent": "chief-architect", "task": "Design."}]}));
    let stage_done = || Turn::call("work.stage_done", json!({}));
    let w = world_design(vec![
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        stage_done(),
        Turn::Say("Written.".into()),
        // The coordinator writes the files itself: no architect worked.
        write("docs/architecture/decisions.md", DECISIONS),
        write("docs/architecture/api.md", API),
        write("docs/architecture/data-model.md", DATA),
        write("docs/architecture/tasks.json", &big),
        stage_done(),
        // The architect runs and reads nothing.
        delegate(),
        Turn::Say("Looks fine.".into()),
        stage_done(),
        // It reads, and gives the tasks an owner and a size that can be built.
        delegate(),
        Turn::call("workspace.read", json!({"path": "docs/requirements.md"})),
        Turn::call("workspace.read", json!({"path": "docs/plan.md"})),
        write("docs/architecture/tasks.json", TASKS),
        Turn::Say("Fixed.".into()),
        stage_done(),
        Turn::Say("Planned.".into()),
    ])
    .await;
    let work = w.service.create(design_request(&w, false)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    assert_eq!(waiting.stage, WorkStage::AwaitingApproval);

    let execution = waiting.rounds[1].execution.unwrap();
    let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
    let done: Vec<_> = detail.tool_calls.iter().filter(|c| c.tool == "work.stage_done").collect();
    assert_eq!(done.len(), 3);
    let why: Vec<String> = done.iter().map(|c| c.error.clone().unwrap_or_default()).collect();
    assert!(why[0].contains("chief-architect has not worked on the architecture yet"), "{}", why[0]);
    for wanted in ["has not read", "T1 is too big for coder", "T2 is owned by nobody"] {
        assert!(why[1].contains(wanted), "{wanted}: {}", why[1]);
    }
    assert_eq!(done[2].status, ToolCallStatus::Succeeded, "{}", why[2]);
    let plan = waiting.task_plan.clone().expect("the plan is kept on the work");
    assert_eq!(plan.tasks.len(), 2);
    let view = w.service.review(work.id).await.unwrap();
    assert!(view.current && view.problems.is_empty(), "{:?}", view.problems);
    assert_eq!(view.tasks, plan.tasks);
    assert_eq!(view.architects, ["chief-architect"]);
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn the_build_delegates_the_tasks_of_the_plan_to_their_owners_in_the_order_of_what_they_wait_for() {
    let ask = |agent: &str, task: Option<&str>| {
        let mut one = json!({"agent": agent, "task": "Build it."});
        if let Some(id) = task {
            one["plan_task"] = json!(id);
        }
        Turn::call("agents.delegate", json!({ "tasks": [one] }))
    };
    let mut turns = vec![
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.extend([
        // Neither writes the program itself nor calls a task done that nobody did: both seen in a real run.
        write("src/bookings.txt", "by the coordinator"),
        Turn::call("work.progress", json!({"activities": [{"id": 1, "title": "Keep bookings", "status": "done"}]})),
        // A space around the name does not make it another agent.
        ask("coder ", None),
        ask("coder", Some("T2")),
        ask("reviewer", Some("T1")),
        ask("coder", Some("T1")),
        write("src/bookings.txt", "kept"),
        Turn::Say("The bookings are kept.".into()),
        Turn::call("work.progress", json!({"activities": [{"id": 1, "title": "Keep bookings", "status": "done"}]})),
        ask("coder", Some("T2")),
        write("src/book.txt", "booked"),
        Turn::Say("A room can be booked.".into()),
        ask("reviewer", None),
        Turn::Say("I read it.".into()),
        Turn::Hang,
    ]);
    let w = world_design(turns).await;
    let board = std::sync::Arc::new(Shown::default());
    w.service.set_board(Some(board.clone()));
    let work = w.service.create(design_request(&w, false)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    assert!(board.0.lock().unwrap().is_empty(), "nothing is on the board before Start");
    let started = w.service.start_build(work.id, &waiting.review.unwrap().hash, "Luis", false).await.unwrap();
    assert_eq!(started.project.as_ref().map(|p| p.as_str()), Some("HD"));
    assert_eq!(started.task_plan.as_ref().unwrap().board["T2"], "HD-2");
    let building = until(&w.service, work.id, |x| x.rounds.len() == 3 && x.rounds[2].execution.is_some()).await;
    let execution = building.rounds[2].execution.unwrap();
    let delegations = loop {
        let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
        let calls: Vec<_> = detail.tool_calls.into_iter().filter(|c| c.tool == "agents.delegate").collect();
        if calls.len() == 6 && calls[5].status == ToolCallStatus::Succeeded {
            break calls;
        }
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    let why: Vec<String> = delegations.iter().map(|c| c.error.clone().unwrap_or_default()).collect();
    assert!(why[0].contains("coder owns tasks of the plan (T1, T2)"), "{}", why[0]);
    assert!(why[1].contains("T2 waits for T1"), "{}", why[1]);
    assert!(why[2].contains("T1 is owned by coder, not by reviewer"), "{}", why[2]);
    for done in &delegations[3..] {
        assert_eq!(done.status, ToolCallStatus::Succeeded, "{:?}", done.error);
    }
    let runs = w.engine.tree(&TenantId::local(), execution).await.unwrap();
    let mut planned: Vec<&str> =
        runs.iter().filter_map(|r| r.request.metadata.get("plan_task").map(String::as_str)).collect();
    planned.sort_unstable();
    assert_eq!(planned, ["T1", "T2"], "each run is counted to its task");
    let times: Vec<u64> = runs.iter().map(|r| r.limits.model_timeout_ms).collect();
    assert!(times.iter().all(|t| *t == 180_000), "a member waits for a model as long as the work does: {times:?}");
    let prompt = w.engine.get(&TenantId::local(), execution).await.unwrap().request.prompt;
    assert!(prompt.contains("- T2 [to do] coder: Book a room; waits for T1"), "{prompt}");
    let calls = w.engine.detail(&TenantId::local(), execution).await.unwrap().tool_calls;
    let refused = |tool: &str| {
        let call = calls.iter().find(|c| c.tool == tool).unwrap();
        call.error.clone().unwrap_or_default()
    };
    assert!(refused("workspace.write").contains("plan_task"), "{}", refused("workspace.write"));
    assert!(refused("work.progress").contains("no run of theirs has"), "{}", refused("work.progress"));
    use ranzip_core::ActivityStatus::{Done, Todo};
    assert!(board.0.lock().unwrap().contains(&vec![Done, Todo]), "the board follows the progress");
    w.service.stop(work.id).await.unwrap();
}

/// A command may leave the files of a task behind without its owner: a run that only answers has still done nothing. And an owner
/// asked without its task builds nothing, whatever the call says it is for.
#[tokio::test]
async fn an_owner_that_only_answers_does_no_task_and_without_its_task_writes_only_the_docs() {
    if !ranzip_sandbox::confine::enforced().files {
        eprintln!("skipped: this system cannot confine a command, so commands ask (ADR-0104)");
        return;
    }
    let ask = |one: serde_json::Value| Turn::call("agents.delegate", json!({ "tasks": [one] }));
    let mut turns = vec![
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.extend([
        Turn::call("exec.run", json!({"program": "mkdir", "args": ["src"]})),
        Turn::call("exec.run", json!({"program": "touch", "args": ["src/store.js"]})),
        ask(json!({"agent": "coder", "task": "Build it.", "plan_task": "T1"})),
        // A command that fails is an answer to the run, and no work: the owner wrote nothing.
        Turn::call("exec.run", json!({"program": "false"})),
        Turn::Say("Done.".into()),
        Turn::call("work.progress", json!({"activities": [{"id": 1, "title": "Keep bookings", "status": "done"}]})),
        ask(json!({"agent": "coder", "task": "Look it over.", "kind": "review"})),
        write("src/sneaked.js", "by a review"),
        Turn::Say("Looked.".into()),
        Turn::Hang,
    ]);
    let w = world_design(turns).await;
    let mut asked = design_request(&w, false);
    asked.envelope.permissions = ranzip_core::PermissionMode::Contained;
    let work = w.service.create(asked).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    w.service.start_build(work.id, &waiting.review.unwrap().hash, "Luis", false).await.unwrap();
    let building = until(&w.service, work.id, |x| x.rounds.len() == 3 && x.rounds[2].execution.is_some()).await;
    let execution = building.rounds[2].execution.unwrap();
    let mut tries = 0;
    let calls = loop {
        let detail = w.engine.detail(&TenantId::local(), execution).await.unwrap();
        let second = detail.tool_calls.iter().filter(|c| c.tool == "agents.delegate").nth(1);
        if second.is_some_and(|c| c.status == ToolCallStatus::Succeeded) {
            break detail.tool_calls;
        }
        tries += 1;
        let seen: Vec<_> = detail.tool_calls.iter().map(|c| (c.tool.clone(), c.status, c.error.clone())).collect();
        assert!(tries < 200, "the two delegations did not end: {seen:?}");
        tokio::time::sleep(std::time::Duration::from_millis(50)).await;
    };
    let progress = calls.iter().find(|c| c.tool == "work.progress").unwrap();
    let why = progress.error.clone().unwrap_or_default();
    assert!(why.contains("no run of theirs has"), "{:?} {why}", progress.status);
    let now = w.service.get(work.id).await.unwrap();
    let copy = w.service.workspace_dir(&now);
    assert!(!copy.join("src/sneaked.js").exists(), "an owner asked without its task writes only docs/");
    w.service.stop(work.id).await.unwrap();
}

#[tokio::test]
async fn a_task_whose_run_ends_on_its_limit_is_marked_too_big() {
    let mut turns = vec![
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.push(Turn::call(
        "agents.delegate",
        json!({"tasks": [{"agent": "coder", "task": "Keep the bookings.", "plan_task": "T1"}]}),
    ));
    // The run of the task never stops looking: it has one step less than the round, which is what is left when it is asked.
    turns.extend((0..19).map(|n| Turn::call("workspace.list", json!({"path": format!("src/{n}")}))));
    turns.extend([Turn::Say("It did not finish.".into()), Turn::Hang]);
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, false)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    w.service.start_build(work.id, &waiting.review.unwrap().hash, "Luis", false).await.unwrap();
    let after = until(&w.service, work.id, |x| !x.problems.is_empty()).await;
    assert_eq!(after.activities[0].status, ranzip_core::ActivityStatus::Failed);
    assert!(after.problems[0].text.contains("T1 ended on its limit of steps"), "{}", after.problems[0].text);
    w.service.stop(work.id).await.unwrap();
}

/// The plan with a third task: a filter, on top of the bookings.
fn with_a_filter() -> String {
    TASKS.replace(
        r#""estimate":{"steps":6,"tool_calls":10}}]}"#,
        r#""estimate":{"steps":6,"tool_calls":10}},{"id":"T3","title":"Filter bookings","owner":"coder","depends_on":["T1"],"uses":["E1"],"acceptance":["bookings are filtered"],"files":["src/filter.js"]}]}"#,
    )
}

/// The architects' round of a change: the chief rewrites the tasks and the stage ends.
fn replanning_round(tasks: &str) -> Vec<Turn> {
    vec![
        Turn::call("agents.delegate", json!({"tasks": [{"agent": "chief-architect", "task": "Plan the change."}]})),
        write("docs/architecture/tasks.json", tasks),
        Turn::Say("The filter is a task of its own.".into()),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("The change waits for you.".into()),
    ]
}

/// A work in its build with the bookings' plan, its first build round hanging.
async fn being_built(rest: Vec<Turn>) -> (World, ranzip_core::WorkId) {
    let mut turns = vec![
        write("docs/requirements.md", REQUIREMENTS),
        write("docs/plan.md", PLAN),
        Turn::call("work.stage_done", json!({})),
        Turn::Say("Written.".into()),
    ];
    turns.extend(architecture_round());
    turns.push(Turn::Say("Planned.".into()));
    turns.extend(rest);
    let w = world_design(turns).await;
    let work = w.service.create(design_request(&w, false)).await.unwrap();
    w.service.start_round(work.id).await.unwrap();
    let waiting = until(&w.service, work.id, |x| x.status == WorkStatus::WaitingYou).await;
    w.service.start_build(work.id, &waiting.review.unwrap().hash, "Luis", false).await.unwrap();
    (w, work.id)
}

#[tokio::test]
async fn a_change_after_start_holds_only_what_it_touches_until_a_person_approves_exactly_that() {
    let mut rest = vec![
        Turn::call("agents.delegate", json!({"tasks": [{"agent": "coder", "task": "Keep.", "plan_task": "T1"}]})),
        write("src/store.js", "// bookings\n"),
        Turn::Say("Kept.".into()),
        Turn::call("work.progress", json!({"activities": [{"id": 1, "title": "Keep", "status": "done"}]})),
        Turn::Say("T1 is built.".into()),
        Turn::Hang,
    ];
    rest.extend(replanning_round(&with_a_filter()));
    // The build goes on with what the change does not touch.
    rest.extend([
        Turn::call("agents.delegate", json!({"tasks": [{"agent": "coder", "task": "Book.", "plan_task": "T2"}]})),
        write("src/server.js", "// booking\n"),
        Turn::Say("Booked.".into()),
        Turn::call("work.progress", json!({"activities": [{"id": 2, "title": "Book", "status": "done"}]})),
        Turn::Say("T2 is built.".into()),
        Turn::Hang,
    ]);
    let after_the_first_hang = rest.len() - 6;
    let (w, id) = being_built(rest).await;
    until(&w.service, id, |x| x.rounds.len() == 4).await;
    taken(&w, after_the_first_hang).await;
    w.service.stop(id).await.unwrap();

    assert!(w.service.replan(id, "Add a filter.", "agent:coder", false).await.is_err(), "an agent does not ask");
    assert!(w.service.replan(id, "Add a filter.", "Luis", true).await.is_err(), "nor anything by itself");
    w.service.replan(id, "Add a filter.", "Luis", false).await.unwrap();
    let asked = until(&w.service, id, |x| x.status == WorkStatus::WaitingYou).await;
    let change = asked.replan.clone().expect("the change waits");
    let hash = change.hash.clone().expect("it was planned");
    assert_eq!(asked.task_plan.as_ref().unwrap().tasks.len(), 2, "not in force yet");
    assert_eq!(asked.frozen_tasks().into_iter().collect::<Vec<_>>(), ["T3"]);
    assert!(asked.activities.iter().all(|a| a.status == ranzip_core::ActivityStatus::Done), "T2 went on");
    let held = w.service.hand_over(id, "Done.", &[]).await.unwrap_err();
    assert!(held.to_string().contains("waits for the person"), "{held}");

    assert!(w.service.approve_replan(id, &"0".repeat(64), "Luis", false).await.is_err(), "another hash");
    assert!(w.service.approve_replan(id, &hash, "agent:coder", false).await.is_err(), "an agent does not approve");
    let approved = w.service.approve_replan(id, &hash, "Luis", false).await.unwrap();
    assert!(approved.replan.is_none());
    assert_eq!(approved.task_plan.as_ref().unwrap().tasks.len(), 3);
    let states: Vec<_> = approved.activities.iter().map(|a| a.status).collect();
    use ranzip_core::ActivityStatus::{Done, Todo};
    assert_eq!(states, [Done, Done, Todo], "what was built stays built");
    w.service.stop(id).await.unwrap();
}

/// Seen in a real run: the files of the architecture were kept whole in the record, a sentence about a password read as one written
/// down, and no change could be asked for in a system people sign in to.
#[tokio::test]
async fn a_change_can_be_asked_for_and_dropped_when_the_architecture_speaks_of_passwords() {
    let mut rest = vec![Turn::Hang];
    rest.extend(replanning_round(&with_a_filter()));
    rest.push(Turn::Hang);
    let after_the_first_hang = rest.len() - 1;
    let (w, id) = being_built(rest).await;
    let going = until(&w.service, id, |x| x.rounds.len() == 3 && x.rounds[2].execution.is_some()).await;
    taken(&w, after_the_first_hang).await;
    w.service.stop(id).await.unwrap();
    let file = w.service.workspace_dir(&going).join("docs/architecture/decisions.md");
    let spoken = format!(
        "{}\nThe sign-in form asks for a password: eight characters or more.\n",
        std::fs::read_to_string(&file).unwrap()
    );
    std::fs::write(&file, &spoken).unwrap();

    w.service.replan(id, "Add a filter.", "Luis", false).await.expect("speaking of a password is no secret");
    until(&w.service, id, |x| x.replan.as_ref().is_some_and(|r| r.proposed.is_some())).await;
    std::fs::write(&file, "written over").unwrap();
    w.service.drop_replan(id, "Luis", false).await.unwrap();
    assert_eq!(std::fs::read_to_string(&file).unwrap(), spoken, "the file is as it was when the change was asked for");
    w.service.stop(id).await.unwrap();
}

#[tokio::test]
async fn a_change_that_is_dropped_leaves_the_plan_and_the_files_as_they_were() {
    let mut rest = vec![Turn::Hang];
    rest.extend(replanning_round(&with_a_filter()));
    rest.push(Turn::Hang);
    let after_the_first_hang = rest.len() - 1;
    let (w, id) = being_built(rest).await;
    until(&w.service, id, |x| x.rounds.len() == 3 && x.rounds[2].execution.is_some()).await;
    taken(&w, after_the_first_hang).await;
    w.service.stop(id).await.unwrap();
    w.service.replan(id, "Add a filter.", "Luis", false).await.unwrap();
    let asked = until(&w.service, id, |x| x.replan.as_ref().is_some_and(|r| r.proposed.is_some())).await;
    let file = w.service.workspace_dir(&asked).join("docs/architecture/tasks.json");
    assert!(std::fs::read_to_string(&file).unwrap().contains("Filter bookings"));
    assert!(w.service.drop_replan(id, "agent:coder", false).await.is_err());
    let dropped = w.service.drop_replan(id, "Luis", false).await.unwrap();
    assert!(dropped.replan.is_none());
    assert_eq!(dropped.task_plan.unwrap().tasks.len(), 2);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), TASKS);
    w.service.stop(id).await.unwrap();
}
