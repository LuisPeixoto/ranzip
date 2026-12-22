//! What each command does.

use std::path::{Path, PathBuf};
use std::time::Duration;

use ranzip_core::plan::PlanStatus;
use ranzip_core::{
    Action, ApprovalDecision, ApprovalStatus, EraseReport, ExecutionDetail, ExecutionEngine, ExecutionId,
    ExecutionRepository, ExecutionState, Grants, KeepReason, Limits, ListFilter, NewExecution, Permission, ReplayTools,
    TaskRequest, TenantId,
};
use ranzip_runtime::summarize;
use ranzip_store::{EraseOptions, SqliteRetention, database_path};

use crate::app::{App, CliError, builtin_registry, home_dir, open_engine, open_reader};
use crate::cli::{
    ApproveMode, CancelArgs, Cli, Command, DecideArgs, DeleteArgs, EventsArgs, IdArg, ListArgs, McpCommand, ModelArgs,
    RecoverArgs, ReplayArgs, ReplayMode, ResumeArgs, RunArgs,
};
use crate::follow::{Exit, Printer, decider, default_mode, follow, hint_for_pending};
use crate::render::{event_line, execution_row, shorten};

/// Run the command the person asked for.
pub async fn dispatch(cli: Cli) -> Result<Exit, CliError> {
    let home = home_dir(cli.home.clone());
    let printer = Printer { json: cli.json };
    let tenant = cli.tenant.clone();
    match cli.command {
        Command::Run(args) => run(&home, tenant, printer, *args).await,
        Command::List(args) => list(&home, &tenant, printer, args).await,
        Command::Show(arg) => show(&home, &tenant, printer, arg).await,
        Command::Events(args) => events(&home, &tenant, printer, args).await,
        Command::Approve(args) => decide(&home, tenant, printer, args.decide, true, args.remember).await,
        Command::Deny(args) => decide(&home, tenant, printer, args, false, false).await,
        Command::Cancel(args) => cancel(&home, tenant, printer, args).await,
        Command::Delete(args) => delete(&home, tenant, printer, args).await,
        Command::Conversation(command) => crate::conversations::conversation(&home, tenant, printer, command).await,
        Command::Resume(args) => resume(&home, tenant, printer, args).await,
        Command::Replay(args) => replay(&home, tenant, printer, args).await,
        Command::Recover(args) => recover(&home, tenant, printer, args).await,
        Command::Assistant(args) => crate::assistant::ask(&home, tenant, printer, args).await,
        Command::Plan(command) => crate::assistant::plan(&home, tenant, printer, command).await,
        Command::Work(command) => crate::work::work(&home, tenant, printer, command).await,
        Command::Agent(command) => crate::agents::agent(&home, &tenant, printer, command).await,
        Command::Team(command) => crate::agents::team(&home, &tenant, printer, command).await,
        Command::Tree(arg) => tree(&home, &tenant, printer, arg).await,
        Command::Workflow(command) => crate::workflows::workflow(&home, tenant, printer, command).await,
        Command::Project(command) => crate::projects::project(&home, tenant, printer, command).await,
        Command::Task(command) => crate::projects::task(&home, tenant, printer, command).await,
        Command::Org(command) => crate::workforce::org(&home, tenant, printer, command).await,
        Command::Worker(command) => crate::workforce::worker(&home, tenant, printer, command).await,
        Command::Usage(args) => crate::usage::usage(&home, tenant, printer, args).await,
        Command::Skill(command) => crate::agents::skill(&home, &tenant, printer, command).await,
        Command::Eval(command) => crate::agents::eval(&home, &tenant, printer, command).await,
        Command::Tools => tools(&home, printer),
        Command::Models(args) => crate::providers::models(&home, printer, args).await,
        Command::Provider(command) => crate::providers::provider(&home, printer, command).await,
        Command::Route(command) => crate::providers::route(&home, printer, command),
        Command::Memory(command) => crate::memory::memory(&home, &tenant, printer, command).await,
        Command::Knowledge(command) => crate::memory::knowledge(&home, &tenant, printer, command).await,
        Command::Embeddings(command) => crate::memory::embeddings(&home, &tenant, printer, command).await,
        Command::Settings(command) => crate::settings::settings(&home, &tenant, printer, command).await,
        Command::Allowance(command) => crate::allowance::allowance(&home, &tenant, printer, command).await,
        Command::Retention(command) => crate::settings::retention(&home, &tenant, printer, command).await,
        Command::Backups(command) => crate::settings::backups(&home, printer, command).await,
        Command::Mcp(McpCommand::Serve(args)) => crate::mcp_serve::serve(&home, tenant, args).await,
        Command::Mcp(command) => crate::integrations::mcp(&home, tenant, printer, command).await,
        Command::Connect(command) => crate::integrations::connect(&home, tenant, printer, command).await,
        Command::Sandbox(command) => crate::integrations::sandbox(&home, tenant, printer, command).await,
        Command::Serve(args) => crate::serve::serve(&home, tenant, printer, args).await,
        Command::Calibration => crate::memory::calibration(&home, printer),
        Command::DataDir => {
            println!("{}", home.display());
            Ok(Exit::Done)
        }
    }
}

fn grants_from(args: &RunArgs) -> Grants {
    let mut grants = Grants::none();
    if args.allow_all_tools {
        grants = grants.with(Permission::use_tool("*"));
    }
    for tool in &args.allow {
        grants = grants.with(Permission::use_tool(tool));
    }
    for pattern in &args.allow_read {
        grants = grants.with(Permission::new(Action::Read, format!("workspace:{pattern}")));
    }
    for pattern in &args.allow_write {
        grants = grants.with(Permission::new(Action::Write, format!("workspace:{pattern}")));
    }
    let flags = args
        .allow_http
        .iter()
        .chain(&args.allow_repo)
        .chain(&args.allow_jira)
        .chain(&args.allow_chat)
        .chain(&args.allow_db)
        .chain(&args.allow_code)
        .chain(&args.allow_git)
        .chain(&args.allow_git_push);
    for flag in flags {
        for permission in &flag.0 {
            grants = grants.with(permission.clone());
        }
    }
    grants
}

fn workspace_from(path: &Option<PathBuf>) -> Result<Option<PathBuf>, CliError> {
    let Some(path) = path else { return Ok(None) };
    let real = std::fs::canonicalize(path)
        .map_err(|e| CliError(format!("The workspace {} cannot be used: {e}", path.display())))?;
    if !real.is_dir() {
        return Err(CliError(format!("The workspace {} is not a folder.", path.display())));
    }
    Ok(Some(real))
}

async fn last_seq(engine: &ranzip_runtime::Engine, tenant: &TenantId, id: ExecutionId) -> Result<u64, CliError> {
    Ok(engine.events(tenant, id, 0).await?.last().map_or(0, |e| e.seq))
}

async fn run(home: &Path, tenant: TenantId, printer: Printer, args: RunArgs) -> Result<Exit, CliError> {
    if args.estimate {
        return crate::estimate::estimate(home, &tenant, printer, &args).await;
    }
    let workspace = workspace_from(&args.workspace)?;
    let mut limits = Limits::default();
    if let Some(n) = args.max_iterations {
        limits.max_iterations = n;
    }
    if let Some(n) = args.max_tool_calls {
        limits.max_tool_calls = n;
    }
    if let Some(seconds) = args.max_seconds {
        limits.max_active_ms = seconds * 1_000;
    }
    if let Some(micros) = args.max_cost {
        limits.max_cost_micros = Some(micros);
    }
    let app = open_engine(home, &tenant, &args.model)?;
    let attachments = attachments_from(home, &app, &args.attach).await?;
    let grants = grants_from(&args);
    app.start_servers(&grants).await;
    let memory = ranzip_core::MemoryOptions {
        conversation: !args.no_conversation,
        long_term: !args.no_memory,
        knowledge: if args.no_knowledge { ranzip_core::RecallMode::Off } else { ranzip_core::RecallMode::Auto },
        operations: if args.no_memory { ranzip_core::RecallMode::Off } else { ranzip_core::RecallMode::Auto },
    };
    let new = if args.agent.is_some() || args.team.is_some() {
        if args.instructions.is_some() {
            return Err(CliError(
                "An agent has its own instructions; --instructions cannot be used with --agent or --team.".into(),
            ));
        }
        // Flags only narrow: without any --allow… flag the agent keeps everything it has.
        let narrows = args.allow_all_tools
            || !(args.allow.is_empty()
                && args.allow_read.is_empty()
                && args.allow_write.is_empty()
                && args.allow_http.is_empty()
                && args.allow_repo.is_empty()
                && args.allow_jira.is_empty()
                && args.allow_chat.is_empty()
                && args.allow_db.is_empty()
                && args.allow_code.is_empty()
                && args.allow_git.is_empty()
                && args.allow_git_push.is_empty());
        let mut narrower = Limits::default();
        let mut limited = false;
        for (value, slot) in
            [(args.max_iterations, &mut narrower.max_iterations), (args.max_tool_calls, &mut narrower.max_tool_calls)]
        {
            if let Some(n) = value {
                *slot = n;
                limited = true;
            }
        }
        if let Some(seconds) = args.max_seconds {
            narrower.max_active_ms = seconds * 1_000;
            limited = true;
        }
        if let Some(micros) = args.max_cost {
            narrower.max_cost_micros = Some(micros);
            limited = true;
        }
        let ask = ranzip_agents::AgentAsk {
            // A script or a pipeline may build the prompt out of anything, so only a person at a terminal counts as one.
            from_person: std::io::IsTerminal::is_terminal(&std::io::stdin()),
            prompt: args.prompt.clone(),
            input: args.input.clone(),
            attachments,
            model: args.model.model.as_ref().map(|m| m.label()),
            conversation: args.conversation.clone(),
            workspace,
            narrow: narrows.then(|| grants.clone()),
            limits: limited.then_some(narrower),
            memory: Some(memory),
            idempotency_key: args.idempotency_key.clone(),
            ..ranzip_agents::AgentAsk::default()
        };
        let mut new = match (&args.agent, &args.team) {
            (Some(slug), _) => app.hub.prepare_agent_run(slug, args.agent_version, ask, &*app.router).await?,
            (None, Some(team)) => app.hub.prepare_team_run(team, ask, &*app.router).await?,
            (None, None) => unreachable!("one of them is set"),
        };
        new.tenant = Some(tenant.clone());
        if let Some(binding) = &new.agent {
            app.start_servers(&new.grants).await;
            match &binding.team {
                Some(team) => eprintln!("ranzip: team {team}, led by {} v{}", binding.slug, binding.version),
                None => eprintln!("ranzip: {} v{}", binding.slug, binding.version),
            }
        }
        new
    } else {
        NewExecution {
            tenant: Some(tenant.clone()),
            conversation: args.conversation.clone(),
            parent: None,
            root: None,
            depth: 0,
            request: TaskRequest {
                instructions: args.instructions.clone(),
                prompt: args.prompt.clone(),
                model: app.model.clone(),
                attachments,
                ..TaskRequest::default()
            },
            limits,
            grants,
            workspace,
            idempotency_key: args.idempotency_key.clone(),
            memory,
            agent: None,
            ceiling: None,
            replay: None,
            envelope: None,
        }
    };
    let engine = &app.engine;
    let created = engine.create(new).await?;
    // Subscribe before starting, so no event is missed.
    let stream = engine.subscribe(&tenant, created.id, 0).await?;
    if created.state == ExecutionState::Created {
        engine.start(&tenant, created.id).await?;
    }
    let mode = args.approve.unwrap_or_else(default_mode);
    let exit = follow(&app, &tenant, created.id, stream, mode, printer).await;
    app.shutdown().await;
    exit
}

/// Read the files given with `--attach`, off the async threads. Scanned PDFs are read when reading scans is on. The first file that is refused is the
/// answer, named, and nothing starts.
pub(crate) async fn attachments_from(
    home: &Path,
    app: &crate::app::App,
    paths: &[std::path::PathBuf],
) -> Result<Vec<ranzip_core::Attachment>, CliError> {
    if paths.is_empty() {
        return Ok(Vec::new());
    }
    ranzip_hub::ocr::attach(&app.stack, home, app.settings.get().knowledge.ocr).await?;
    let (stack, paths) = (app.stack.clone(), paths.to_vec());
    let attached = tokio::task::spawn_blocking(move || stack.read_attachments(&paths))
        .await
        .map_err(|e| CliError(e.to_string()))?
        .map_err(|e| CliError(e.to_string()))?;
    for file in &attached {
        eprintln!(
            "ranzip: attached {} ({} characters{})",
            file.name,
            file.text.chars().count(),
            if file.truncated { ", cut" } else { "" }
        );
    }
    Ok(attached)
}

async fn list(home: &Path, tenant: &TenantId, printer: Printer, args: ListArgs) -> Result<Exit, CliError> {
    let repository = open_reader(home)?;
    let agent = match &args.agent {
        Some(slug) => {
            let store = ranzip_store::SqliteAgentStore::open(&ranzip_store::database_path(home))?;
            let slug = ranzip_core::AgentSlug::new(slug).map_err(CliError)?;
            use ranzip_core::AgentStore as _;
            let found = store
                .agent_by_slug(tenant, &slug)
                .await?
                .ok_or_else(|| CliError(format!("There is no agent called {slug}.")))?;
            Some(found.id)
        }
        None => None,
    };
    let filter = ListFilter {
        states: args.state.into_iter().collect(),
        limit: args.limit as usize,
        agent,
        // The sub-runs that agents started belong to the run that asked for them; `--all` lists them too.
        roots_only: !args.all,
        ..ListFilter::default()
    };
    let executions = repository.list(tenant, &filter).await?;
    if printer.json {
        println!("{}", serde_json::to_string(&executions)?);
    } else if executions.is_empty() {
        eprintln!("No executions yet.");
    } else {
        for execution in &executions {
            println!("{}", execution_row(execution));
        }
    }
    Ok(Exit::Done)
}

async fn detail_of(
    repository: &impl ExecutionRepository,
    tenant: &TenantId,
    id: ExecutionId,
) -> Result<ExecutionDetail, CliError> {
    let execution = repository.get(tenant, id).await?.ok_or(ranzip_core::Error::NotFound(id))?;
    Ok(ExecutionDetail {
        tool_calls: repository.tool_calls(id).await?,
        approvals: repository.approvals(id).await?,
        execution,
    })
}

async fn show(home: &Path, tenant: &TenantId, printer: Printer, arg: IdArg) -> Result<Exit, CliError> {
    let repository = open_reader(home)?;
    let detail = detail_of(&repository, tenant, arg.id).await?;
    let events = repository.events(arg.id, 0, 100_000).await?;
    let summary = summarize(&detail, &events);
    let context = if arg.context { Some(crate::memory::context_of(home, arg.id, &events).await?) } else { None };
    if printer.json {
        println!(
            "{}",
            serde_json::json!({ "summary": summary, "execution": detail.execution, "approvals": detail.approvals, "context": context })
        );
        return Ok(Exit::Done);
    }
    let e = &detail.execution;
    println!("Execution  {}", e.id);
    println!("State      {}", e.state);
    if e.erased {
        println!("Deleted    What it asked, did and answered was deleted. When it was and what it cost are kept.");
        println!("Cost       {} micro-dollars", e.usage.cost_micros);
        return Ok(Exit::Done);
    }
    println!("Task       {}", shorten(&e.request.prompt, 100));
    println!("Model      {}", summary.model);
    if let Some(agent) = &e.agent {
        println!(
            "Agent      {} v{}{}",
            agent.slug,
            agent.version,
            agent.team.as_ref().map(|t| format!(" (team {t})")).unwrap_or_default()
        );
    }
    if let Some(parent) = e.parent {
        println!("Part of    {parent} (see `ranzip tree {}`)", e.root.unwrap_or(parent));
    } else {
        let kids = repository.children(tenant, e.id).await?;
        if !kids.is_empty() {
            println!("Sub-runs   {} (see `ranzip tree {}`)", kids.len(), e.id);
        }
    }
    if !summary.models.is_empty() {
        println!(
            "Served by  {}{}",
            summary.models.join(", "),
            if summary.fallbacks > 0 { format!(" ({} switch(es))", summary.fallbacks) } else { String::new() }
        );
    }
    println!("Steps      {} model call(s), {} retried", summary.model_calls, summary.model_retries);
    println!("Usage      {} tokens, {} tool call(s)", summary.usage.total_tokens(), summary.usage.tool_calls);
    if let Some(total) = summary.total_ms {
        println!("Took       {} ms ({} ms of work)", total, summary.active_ms);
    }
    for call in &summary.tool_calls {
        let took = call.duration_ms.map(|ms| format!(", {ms} ms")).unwrap_or_default();
        println!("Tool       {} → {:?} ({} attempt(s){took})", call.tool, call.status, call.attempts);
    }
    for approval in detail.approvals.iter().filter(|a| a.status == ApprovalStatus::Pending) {
        println!(
            "Waiting    approval {} for {} {}",
            approval.id,
            approval.tool,
            shorten(&approval.arguments.to_string(), 80)
        );
    }
    if let Some(failure) = &summary.failure {
        println!("Failure    {}: {}", serde_json::to_string(&failure.kind)?.trim_matches('"'), failure.message);
    }
    if let Some(result) = &e.result {
        println!("\n{}", result.text);
    }
    if let Some(context) = &context {
        crate::memory::print_context(context);
    }
    Ok(Exit::Done)
}

async fn events(home: &Path, tenant: &TenantId, printer: Printer, args: EventsArgs) -> Result<Exit, CliError> {
    let repository = open_reader(home)?;
    detail_of(&repository, tenant, args.id).await?;
    let mut after = args.after;
    loop {
        for event in repository.events(args.id, after, 1_000).await? {
            after = event.seq;
            if printer.json {
                println!("{}", serde_json::to_string(&event)?);
            } else {
                println!("{}", event_line(&event));
            }
        }
        if !args.follow {
            return Ok(Exit::Done);
        }
        let state = detail_of(&repository, tenant, args.id).await?.execution.state;
        let more = repository.events(args.id, after, 1).await?;
        if more.is_empty()
            && (state.is_terminal() || matches!(state, ExecutionState::WaitingForApproval | ExecutionState::Paused))
        {
            return Ok(Exit::Done);
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

async fn decide(
    home: &Path,
    tenant: TenantId,
    printer: Printer,
    args: DecideArgs,
    approve: bool,
    remember: bool,
) -> Result<Exit, CliError> {
    let app = open_engine(home, &tenant, &args.model)?;
    let engine = &app.engine;
    let detail = engine.detail(&tenant, args.id).await?;
    app.start_servers(&detail.execution.grants).await;
    // An approval may be asked anywhere in the tree below the execution you name.
    let pending = engine.pending_in_tree(&tenant, args.id).await?;
    if pending.is_empty() {
        app.shutdown().await;
        return Err(CliError(format!(
            "Execution {} is {}, not waiting for an approval (and nothing it started is).",
            args.id, detail.execution.state
        )));
    }
    let chosen = match (args.approval, pending.as_slice()) {
        (Some(id), _) => pending.iter().find(|p| p.approval.id == id),
        (None, [only]) => Some(only),
        (None, _) => None,
    };
    let Some(item) = chosen else {
        app.shutdown().await;
        let ids: Vec<String> = pending
            .iter()
            .map(|p| {
                format!("{} ({} asks for {})", p.approval.id, p.agent.as_deref().unwrap_or("this run"), p.approval.tool)
            })
            .collect();
        return Err(CliError(format!("Say which approval to answer. Pending: {}", ids.join(", "))));
    };
    let (target, approval) = (item.execution, item.approval.clone());
    eprintln!(
        "{} {} with {}{}",
        if approve { "Approving" } else { "Refusing" },
        approval.tool,
        shorten(&approval.arguments.to_string(), 200),
        item.agent.as_ref().map(|a| format!(" (asked by {a})")).unwrap_or_default()
    );
    let after = last_seq(engine, &tenant, args.id).await?;
    let stream = engine.subscribe(&tenant, args.id, after).await?;
    let decision = ApprovalDecision {
        approve,
        decided_by: decider(),
        note: args.note.clone(),
        call_hash: Some(approval.call_hash.clone()),
        automatic: false,
        remember,
    };
    crate::follow::answer(&app, &tenant, target, approval.id, decision).await?;
    let exit = follow(&app, &tenant, args.id, stream, args.then, printer).await;
    app.shutdown().await;
    exit
}

async fn cancel(home: &Path, tenant: TenantId, printer: Printer, args: CancelArgs) -> Result<Exit, CliError> {
    let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
    let result = app.engine.cancel(&tenant, args.id, args.reason.clone()).await;
    app.shutdown().await;
    let execution = result?;
    if printer.json {
        println!("{}", serde_json::to_string(&execution)?);
    } else {
        eprintln!("Cancelled execution {}.", execution.id);
    }
    Ok(Exit::Cancelled)
}

/// Why a run was left, in words.
pub(crate) fn kept_because(why: KeepReason) -> &'static str {
    match why {
        KeepReason::Missing => "there is no such run",
        KeepReason::SubRun => "it is part of another run; delete the one at the top",
        KeepReason::Active => "it is still going; add --stop to cancel it first",
        KeepReason::Workflow => "a workflow that is still going needs it",
        KeepReason::Task => "a task still counts it as its run in progress",
        KeepReason::Report => "a report that is still being written needs it",
    }
}

async fn delete(home: &Path, tenant: TenantId, printer: Printer, args: DeleteArgs) -> Result<Exit, CliError> {
    let ids = if args.finished {
        SqliteRetention::open(&database_path(home))?.finished_roots(&tenant).await?
    } else {
        args.ids.clone()
    };
    delete_runs(home, tenant, printer, ids, args.stop, EraseOptions::default()).await
}

/// Delete runs a person chose and say what went and what stayed. It exits 1 when something stayed.
pub async fn delete_runs(
    home: &Path,
    tenant: TenantId,
    printer: Printer,
    ids: Vec<ExecutionId>,
    stop: bool,
    options: EraseOptions,
) -> Result<Exit, CliError> {
    let app = open_engine(home, &tenant, &ModelArgs::default_demo())?;
    let result = erase(home, &tenant, &app, &ids, stop, options).await;
    app.shutdown().await;
    let report = result?;
    if printer.json {
        println!("{}", serde_json::to_string(&report)?);
    } else {
        let s = if report.deleted.len() == 1 { "" } else { "s" };
        let asked = report.deleted.len();
        if report.records > asked as u64 {
            eprintln!("Deleted {asked} run{s}, {} in all with their sub-runs.", report.records);
        } else {
            eprintln!("Deleted {asked} run{s}.");
        }
        if options.forget_learned {
            let items = if report.forgotten == 1 { "memory" } else { "memories" };
            eprintln!("Forgot {} {items} remembered from them.", report.forgotten);
        }
        for kept in &report.kept {
            eprintln!("Kept {}: {}.", kept.id, kept_because(kept.why));
        }
    }
    Ok(if report.kept.is_empty() { Exit::Done } else { Exit::Failed })
}

async fn erase(
    home: &Path,
    tenant: &TenantId,
    app: &App,
    ids: &[ExecutionId],
    stop: bool,
    options: EraseOptions,
) -> Result<EraseReport, CliError> {
    if stop {
        ranzip_hub::runs::stop_runs(&app.engine, tenant, ids).await;
    }
    // Tasks and reports read what their runs answered before the answers go.
    app.projects.reconcile().await?;
    app.workforce.reconcile().await?;
    Ok(SqliteRetention::open(&database_path(home))?.erase_with(tenant, ids, options).await?)
}

async fn resume(home: &Path, tenant: TenantId, printer: Printer, args: ResumeArgs) -> Result<Exit, CliError> {
    let app = open_engine(home, &tenant, &args.model)?;
    let engine = &app.engine;
    if let Ok(execution) = engine.get(&tenant, args.id).await {
        app.start_servers(&execution.grants).await;
    }
    let after = last_seq(engine, &tenant, args.id).await?;
    let stream = engine.subscribe(&tenant, args.id, after).await?;
    engine.resume(&tenant, args.id).await?;
    let exit = follow(&app, &tenant, args.id, stream, args.then, printer).await;
    app.shutdown().await;
    exit
}

/// Run a finished execution again on another model and print how the two compare.
async fn replay(home: &Path, tenant: TenantId, printer: Printer, args: ReplayArgs) -> Result<Exit, CliError> {
    if args.model.model.is_none() {
        return Err(CliError("Name the model to try with --model.".into()));
    }
    let app = open_engine(home, &tenant, &args.model)?;
    let tools = match args.tools {
        ReplayMode::Recorded => ReplayTools::Recorded,
        ReplayMode::Live => ReplayTools::Live,
    };
    let engine = &app.engine;
    let source = engine.get(&tenant, args.id).await?;
    let new = engine.replay_request(&tenant, args.id, &app.model, tools).await?;
    if tools == ReplayTools::Live {
        app.start_servers(&new.grants).await;
    }
    let created = engine.create(new).await?;
    // The original was told what memory it recalled; so is the replay.
    app.stack.copy_recall(source.id, created.id).await?;
    let stream = engine.subscribe(&tenant, created.id, 0).await?;
    engine.start(&tenant, created.id).await?;
    let exit = follow(&app, &tenant, created.id, stream, args.then, printer).await?;
    let done = engine.get(&tenant, created.id).await?;
    if printer.json {
        println!("{}", serde_json::to_string(&serde_json::json!({"compare": [compared(&source), compared(&done)]}))?);
    } else {
        eprintln!("\n{:<14} {:<36} replay", "", "original");
        let (a, b) = (compared(&source), compared(&done));
        for key in ["model", "state", "steps", "tool_calls", "tokens", "cost_micros"] {
            let show = |v: &serde_json::Value| v[key].as_str().map_or_else(|| v[key].to_string(), str::to_string);
            eprintln!("{:<14} {:<36} {}", key.replace('_', " "), show(&a), show(&b));
        }
    }
    app.shutdown().await;
    Ok(exit)
}

/// What a comparison shows of a run.
fn compared(run: &ranzip_core::Execution) -> serde_json::Value {
    serde_json::json!({
        "id": run.id, "model": run.request.model, "state": run.state.as_str(), "steps": run.usage.model_calls,
        "tool_calls": run.tool_calls_requested, "tokens": run.usage.total_tokens(), "cost_micros": run.usage.cost_micros,
        "answer": run.result.as_ref().map(|r| r.text.clone()),
    })
}

/// Those of the runs a plan started that can be followed: one that was deleted since, that is over, or that was made and
/// never started has nothing to say.
pub(crate) async fn still_going(app: &App, tenant: &TenantId, runs: Vec<ExecutionId>) -> Vec<ExecutionId> {
    let mut going = Vec::new();
    for id in runs {
        let Ok(run) = app.engine.get(tenant, id).await else { continue };
        if !run.state.is_terminal() && run.state != ExecutionState::Created {
            going.push(id);
        }
    }
    going
}

/// Follow runs one after the other. Returns the worst way one of them ended.
pub(crate) async fn follow_each(
    app: &App,
    tenant: &TenantId,
    ids: Vec<ExecutionId>,
    mode: ApproveMode,
    printer: Printer,
) -> Result<Exit, CliError> {
    let mut worst = Exit::Done;
    for id in ids {
        let stream = app.engine.subscribe(tenant, id, 0).await?;
        worst = worst.worse(follow(app, tenant, id, stream, mode, printer).await?);
    }
    Ok(worst)
}

async fn recover(home: &Path, tenant: TenantId, printer: Printer, args: RecoverArgs) -> Result<Exit, CliError> {
    let app = open_engine(home, &tenant, &args.model)?;
    let engine = &app.engine;
    let queued =
        engine.list(&tenant, &ListFilter { states: vec![ExecutionState::Queued], ..ListFilter::default() }).await?;
    // Work that was in the middle of a step may need MCP servers; have them ready before it continues.
    let active = engine
        .list(
            &tenant,
            &ListFilter {
                states: vec![
                    ExecutionState::Queued,
                    ExecutionState::Running,
                    ExecutionState::WaitingForModel,
                    ExecutionState::WaitingForTool,
                ],
                ..ListFilter::default()
            },
        )
        .await?;
    for execution in &active {
        app.start_servers(&execution.grants).await;
    }
    let report = engine.recover().await?;
    // After the runs: a plan that was being applied is taken up, and may start runs of its own.
    let unfinished = app.assistant.platform.plans.unfinished(&tenant).await?;
    if unfinished.iter().any(|plan| plan.status != PlanStatus::Waiting)
        && let Err(error) = app.hub.manager.start_all().await
    {
        eprintln!("ranzip: some MCP servers did not start: {error}");
    }
    let plans = app.assistant.executor.recover().await?;
    let quiet = report.requeued.is_empty() && report.needs_decision.is_empty() && report.untouched == 0;
    if printer.json {
        let mut shown = serde_json::to_value(&report)?;
        let taken: Vec<_> = plans
            .plans
            .iter()
            .map(|p| serde_json::json!({"id": p.id.to_string(), "status": p.status.as_str()}))
            .collect();
        let not: Vec<_> =
            plans.failed.iter().map(|(id, why)| serde_json::json!({"id": id.to_string(), "why": why})).collect();
        shown["plans"] = serde_json::json!(taken);
        shown["plans_not_taken_up"] = serde_json::json!(not);
        println!("{shown}");
    } else if quiet && plans.plans.is_empty() && plans.failed.is_empty() {
        eprintln!("Nothing to recover.");
    } else if !quiet {
        eprintln!(
            "Recovered: {} continued, {} waiting for a decision, {} left as they were.",
            report.requeued.len(),
            report.needs_decision.len(),
            report.untouched
        );
    }
    if !printer.json && !plans.plans.is_empty() {
        eprintln!("Plans taken up again: {}.", plans.plans.len());
    }
    for plan in plans.plans.iter().filter(|p| p.status == PlanStatus::Failed) {
        eprintln!("The plan “{}” failed.", crate::render::visible(&plan.title.replace('\n', " ")));
    }
    for (id, why) in &plans.failed {
        eprintln!("ranzip: the plan {id} could not be taken up: {why}");
    }
    for id in &report.needs_decision {
        if let Ok(detail) = engine.detail(&tenant, *id).await
            && let Some(approval) = detail.approvals.iter().find(|a| a.status == ApprovalStatus::Pending)
        {
            hint_for_pending(
                *id,
                &serde_json::json!({
                    "approval_id": approval.id, "tool": approval.tool, "arguments": approval.arguments, "reason": approval.reason,
                }),
            );
        }
    }
    let lost = !plans.failed.is_empty() || plans.plans.iter().any(|p| p.status == PlanStatus::Failed);
    let mut worst = if lost { Exit::Failed } else { Exit::Done };
    if !args.no_wait {
        let mut ids: Vec<ExecutionId> = report.requeued.iter().copied().chain(queued.iter().map(|e| e.id)).collect();
        for id in still_going(&app, &tenant, plans.runs()).await {
            if !ids.contains(&id) {
                ids.push(id);
            }
        }
        worst = worst.worse(follow_each(&app, &tenant, ids, args.then, printer).await?);
    }
    app.shutdown().await;
    Ok(worst)
}

fn tools(home: &Path, printer: Printer) -> Result<Exit, CliError> {
    use ranzip_core::ToolRegistry;
    let registry = builtin_registry(home)?;
    // The native integrations and the sandbox too: they are offered only to runs that are granted them.
    let hub = ranzip_hub::Hub::open(
        home,
        TenantId::local(),
        crate::app::secrets(home, &crate::app::load_config(home)?)?,
        registry.clone(),
    )?;
    hub.register_native_tools()?;
    let specs = registry.list();
    if printer.json {
        println!("{}", serde_json::to_string(&specs)?);
        return Ok(Exit::Done);
    }
    for spec in specs {
        let how = if spec.requires_approval {
            "asks first"
        } else if spec.annotations.read_only {
            "read-only"
        } else {
            "changes things"
        };
        println!("{:<22} {:<14} {:<12} {}", spec.id, how, spec.source.label(), shorten(&spec.description, 70));
    }
    Ok(Exit::Done)
}

async fn tree(home: &Path, tenant: &TenantId, printer: Printer, arg: IdArg) -> Result<Exit, CliError> {
    let repository = open_reader(home)?;
    let root = repository.get(tenant, arg.id).await?.ok_or(ranzip_core::Error::NotFound(arg.id))?;
    // Name the top of the tree even when a sub-run was given.
    let top = match root.root {
        Some(top) => repository.get(tenant, top).await?.unwrap_or(root),
        None => root,
    };
    let mut all = vec![top.clone()];
    all.extend(repository.descendants(tenant, top.id).await?);
    if printer.json {
        println!("{}", serde_json::to_string(&all)?);
    } else {
        println!("{}", crate::render::tree_text(&all));
        let cost: u64 = top.usage.cost_micros;
        eprintln!(
            "\n{} execution(s); the root's usage includes theirs: {} tokens, ${:.4}.",
            all.len(),
            top.usage.total_tokens(),
            cost as f64 / 1_000_000.0
        );
    }
    Ok(Exit::Done)
}
