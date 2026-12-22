# Roadmap

Ranzip is built in phases. Each phase ends in a release with acceptance criteria, and each is designed to work alone and
plug into the rest. The order follows what depends on what: the runtime first, because everything else runs on it.

Phases 1 to 9 built the product. Phases 10 to 14 made sure what was built meets the [engineering guidelines](engineering-guidelines.md),
fixed what that found, and completed the features that were deferred. Phase 15 widens the ways to connect to a model, Phase 16 puts
agents, their memory and what is kept under the person's control, and Phase 17 finishes the interface and adds its languages. Phase 18
puts a conversational assistant over the whole platform, and Phase 19 turns Ranzip into a place where agents do real work for you; the
new name, brand and responsive layout come in Phase 20, Phase 21 gives the organisation a rank and a model for every responsibility, and Phase 22 puts all of it to the test by building real software with real models, and Phase 23 lets a work run on one approval without interruptions; Phase 24 puts requirements and screens before any code of a new system, Phase 25 makes delivery prove that what was built works, and Phase 26 puts a team of architects and a plan between the screens and the code; the dashboards of the Command Center and the Marketplace come after them, on a base that has been audited.

## ✅ Phase 1 — Harness Runtime · v0.1.0

The execution core: [executions with a strict lifecycle](runtime.md#the-lifecycle) · [the loop with limits, retries,
timeouts, cancel, pause and resume](runtime.md#the-loop) · [a context builder with sources and a budget](adr/0007-context-builder.md)
· [a tool registry and executor with schema validation, timeouts and output caps](tools.md) · [deny-by-default grants, a policy
engine, human approval bound to one call, and prompt-injection containment](permissions.md) · [ordered, replayable events](events.md) ·
[SQLite persistence with checkpoints, leases, idempotency and crash recovery](persistence.md) · [GenAI-named trace spans, secret
redaction and an execution summary](permissions.md#credentials) · simulated models · built-in demo tools with path confinement ·
[the `ranzip` command line](cli.md) · [a minimal desktop app](desktop.md) · [CI on three operating systems and a release
workflow](distribution.md) · [documentation, ADRs and a technology comparison](research/runtime-landscape.md).

## ✅ Phase 2 — AI Provider Engine · v0.2.0

Real models behind `ModelGateway`: [adapters for Anthropic, OpenAI (and compatible servers), Gemini and Ollama](providers.md)
· a curated model catalogue with discovery · [credentials in the operating system's keychain](providers.md#credentials) ·
[routes, aliases and fallback](providers.md#fallback) with cooldowns and `local_only` · the context budget taken from the model's
real window · [native turn replay](adr/0012-native-turns-append-only.md) · token, cache and reasoning usage with cost when the price
is known · the provider and model of every step · `ranzip models`, `provider` and `route` and a providers screen in the desktop
app · [live tests](testing.md#live-tests) against Ollama and, with your keys, the cloud.

Live text and embeddings arrived in Phases 5 and 3. Later: a classifier-based router and image or audio generation (see [Ideas](#ideas)), and batch APIs for evaluations (Phase 13).

## ✅ Phase 3 — Context & Memory Engine · v0.3.0

Memory as new context sources: the **conversation**, **facts and preferences** that a person approves, **documents** (text, code,
HTML and PDF folders, with citations) and **past work**, found by keyword search (SQLite FTS5) and, when you choose an embeddings
model, by meaning (Ollama, OpenAI, Gemini). What was retrieved is frozen per execution. Token counts are learned per model from the
usage providers report. Scopes: global, project, conversation. Guides: [memory](memory.md), [knowledge](knowledge.md).

Phase 11 added summaries of long conversations, watched folders, OCR for scanned PDFs, an on-disk vector index and attached files; memory shared between people comes in Phase 27.

## ✅ Phase 4 — Tool & Integration Engine · v0.4.0

- A **Model Context Protocol client** for both protocol eras, over stdio and Streamable HTTP with OAuth 2.1, with tool pinning
  and review, a catalogue, and import from Claude Desktop, VS Code and Cursor ([MCP](mcp.md)).
- **Native integrations**: generic HTTP, outbound signed webhooks, GitHub, GitLab, Jira, Slack, Discord, SQLite and Postgres,
  behind per-resource grants and approvals ([integrations](integrations.md)).
- A **WebAssembly sandbox** for JavaScript and Python ([sandbox](sandbox.md)).
- **`ranzip mcp serve`**: Ranzip's memory, read-only, for other MCP clients.
- The CLI (`mcp`, `connect`, `sandbox`, run flags), the **Integrations screens**, approval cards per kind of call, a command
  palette and design system v2.

Inbound webhooks arrived with workflows (Phase 7), and sandboxing of stdio MCP servers, MCP sampling and elicitation, OAuth for the native
integrations and more catalogue entries in Phase 12. Cloud providers' APIs are in [Ideas](#ideas).

## ✅ Phase 5 — AI Agent Engine · v0.5.0

- **Agents**: identity, instructions, skills, tools and access, memory of their own and authorised models, independent of the model that runs them. Stored in the
  database, versioned (every run records the version it used) and exported and imported as one Markdown file ([agents](agents.md)).
- **Skills** in the open Agent Skills format: a folder with a `SKILL.md`, loaded on demand, scripts only in the sandbox ([skills](skills.md)).
- An **agent memory scope**, approved by a person like every memory ([memory](memory.md)).
- A **model allow-list** the router cannot escape, and **live text** that appears as an answer is written.
- **Evaluations**: deterministic checks, an optional judge, comparison between versions and models ([evals](evals.md)).
- Four **starter agents** with skills and evaluation suites; agents over **MCP** (`ranzip.agents`, `ranzip.run_agent`).
- The CLI (`agent`, `skill`, `eval`, `run --agent`), and the **Agents screens**: gallery, chat, definition, skills, versions, evals and memory.

Later (Phase 13): skills that need native packages, reasoning-token streaming.

## ✅ Phase 6 — Multi-Agent Orchestration · v0.6.0

- **Delegation**: the `agents.delegate` tool starts child runs, up to eight at once, three levels deep. A parent waits in a new state, `waiting_for_children`,
  without holding a worker, and receives each child's answer, structured result, steps and cost ([orchestration](orchestration.md)).
- **Budgets and permissions only shrink**: a child's grants are its agent's grants intersected with the parent's, the remaining budget is split among the children,
  and what they spend rolls up. Loops, archived agents and models the parent may not use are refused with a reason.
- **Approvals rise to the root**: a sub-run's approval stops the tree and is answered from the run you started. Cancelling the root cancels the tree.
- **Teams**: a lead and the agents it may ask, run from one place, with a ready-made *research desk* ([teams](teams.md)).
- The CLI (`team`, `run --team`, `tree`, roots-only `list`), **MCP** (`team` on `ranzip.run_agent`), and the app: delegation cards in the chat, a work tree in the run view,
  the Teams screens, and teams in New run and ⌘K. Database schema 5.

Later (Phase 13): adaptive budget splits, a scratchpad shared by siblings, team versions and a team file format.

## Design system v3 · v0.6.1

The app follows the [design system v3](design-system.md) strictly: tokens generated from `design/tokens.json`, a design lint in the gates, the kit matched to its
specifications, and the shell, Runs, Run, New run, Providers, Memory, Documents, Integrations, Agents, Teams, Agent chat and Settings rebuilt to the assembled screens in
`design/screens/`. New: an **Inbox** with everything waiting for a person, a Runs page, and spend and running counts in the sidebar ([ADR-0032](adr/0032-design-system-v3-is-the-contract.md)).

Every later phase below lists its screens and the design system components they are built from (from `design/surfaces.md`). A screen the design system lacks is added there first.

## ✅ Phase 7 — Workflow Engine · v0.7.0

Visual workflows with conditions, parallel branches, human approvals, schedules, webhooks and events as triggers. Versioned and reusable. Guide: [workflows](workflows.md). Shipped:
the model and store (schema 6), the engine and host (`ranzip-workflows`, `ranzip serve`), `ranzip workflow`, and the Workflows screens in the app.
Screens: Workflows, Workflow editor, workflow run view. Built from WorkflowCanvas, WorkflowNode, TriggerChip, Drawer, VersionTimeline and ApprovalCard.

- **Triggers:** a schedule ("Weekdays at 08:00"), a webhook (for example a GitHub issue labelled `incident`), and an event (another workflow finishing, a new ticket).
- **Steps:** an agent or a team; logic (condition, loop, wait); people (an **approval** step, and a step that asks a question); actions (send a message, open a pull request, an HTTP request).
- **Approval step:** who decides (a person or an on-call rotation), what they are shown (summary, severity, diff, cost), a time-out and what happens then (refuse, or continue), and a reminder in Slack.
- **Editor:** a canvas with a palette of triggers, work, logic, people and actions; an inspector for the selected step with the last runs of that step and its median wait; zoom and fit.
- **Versions:** a draft beside the live version, a **test run**, and **Publish vN**, shown with VersionTimeline and compared with DiffView.
- **List:** active, paused, runs this week and success rate, workflows waiting for people, time saved; each row shows what starts it, the last 14 runs, the version and the state, with an on/off switch and templates.
- **In New run:** *Run as Workflow* and *Save as workflow*.

Decisions: [ADR-0033](adr/0033-workflows-are-versioned-graphs-that-create-executions.md) (versioned graphs that create executions),
[ADR-0034](adr/0034-the-workflow-host-and-triggers.md) (the app or `ranzip serve` hosts the triggers; webhooks are off by default) and
[ADR-0035](adr/0035-people-steps-and-unattended-actions.md) (people steps; unattended actions are confirmed when publishing).
The screens add *Workflow run* to the design system, logged in `design/local-additions.md`.

The **pull request** action and the **new ticket** event arrived with Phase 12. Per-period budgets and sub-workflows arrived in Phase 14. Later: an
**on-call rotation** as the approver (needs people and accounts, Phase 27).

## ✅ Phase 8 — Task & Project Management · v0.8.0

Projects, tasks, assignment to people or agents, priorities, dependencies, deadlines, history and deliverables.
Screens: Projects, board, list, timeline, task. Built from TaskBoard, TaskCard, Avatar, Drawer and Stepper.

- **Projects** with an owner, an agent manager, a due date and progress ("18 of 29 tasks"), shared with people.
- **Tasks** with a key (`OPS-38`), priority (urgent, high, normal, low), assignee (a person or an agent), progress, due date, links (a pull request), and a *Needs you* flag when a person must act.
- **Views:** Board, List and Timeline (bars fill with progress; dependencies are drawn), plus Deliverables and History, with filters for everyone, agents, people, and urgent and high.
- A task moving to Done under a manager asks for approval like any other change.

Guide: [projects](projects.md). Shipped: the model and store (schema 7), `ranzip-projects`, `ranzip project` and `ranzip task`, and the Projects screens in the app.

Decisions: [ADR-0036](adr/0036-projects-and-tasks-are-records-that-create-runs.md) (projects and tasks are records that create runs; fixed lanes; *Needs you* is derived)
and [ADR-0037](adr/0037-project-tools-and-the-manager.md) (project tools and the manager; a move to Done always asks).
The screens add *Projects*, the project's *List*, *Deliverables* and *History*, *Task* and *New project* to the design system, and dependency arrows to the timeline,
logged in `design/local-additions.md`. Until accounts exist (Phase 27) the only person is you, so there is no *Share*. A task now remembers the day it went to Done (0.9.0).

Custom lanes, recurring tasks, workflow steps and triggers for tasks and project files arrived in Phase 14. Later: **people and sharing** (Phase 27).

## ✅ Phase 9 — AI Workforce Management · v0.9.0

Virtual employees, departments, hierarchies and virtual managers that plan, assign, monitor and report within configurable autonomy.
Screens: Organisation (org chart, list, activity), worker profile, autonomy. Built from OrgChart, WorkerCard, AutonomyDial, MetricTile and LogStream.

- **Workers** (agents and people) in departments, with who they report to; a virtual manager plans the week, assigns tasks and reports on Fridays.
- **Autonomy** in five levels: Suggest, Ask, Notify, Budgeted and Full, with a weekly budget and a time limit per task; writes still ask.
- A worker's tasks, on-time rate, eval score, weekly spend and activity; *Hire a worker* and *Org settings*; a weekly spend against a budget.

Guide: [workforce](workforce.md). Shipped: the model and store (schema 8), `ranzip-workforce`, the autonomy levels in the policy, `ranzip org` and `ranzip worker`, and the Workforce screens in the app.

Decisions: [ADR-0038](adr/0038-workers-are-records-over-agents.md) (workers are records over agents; chains end at you; trees shrink; figures are derived)
and [ADR-0039](adr/0039-autonomy-is-decided-by-the-policy.md) (autonomy is decided by the policy; what still asks; budgets are narrowings).
The screens add the Workforce *List* and *Activity* tabs, *Worker*, *Hire a worker* and *Org settings* to the design system, logged in `design/local-additions.md`.

Moving workers between departments, teams as workers and importing an org chart arrived in Phase 14. Later: people other than you and
hiring them, and a **daily** budget (Phase 27, with the Command Center).

## How a quality phase works

Phases 11 to 15 each take one area of the product through the same steps, so nothing is left to luck:

1. **Audit.** Check the area against sections 2 to 14 of the [guidelines](engineering-guidelines.md): tests, completeness, UX, architecture, security, performance, errors, documentation, compatibility, accessibility, observability, AI quality and dependencies. The result is `docs/audits/<area>.md`, with a severity for every finding.
2. **Issues.** Every finding becomes an issue in the phase's milestone. Security findings are fixed first.
3. **Fixes.** Each fix is its own branch and carries a regression test that fails without it.
4. **Completion.** Then the area's deferred features are built, each with its tests, documentation and a security review where it touches permissions, tools or execution.
5. **Close.** The phase ends with the [final approval criteria](engineering-guidelines.md#17-final-approval-criteria), the documentation checked against the code, and a release.

## ✅ Phase 10 — Quality foundation · v0.10.0

The tools every audit needs, and the gaps already known. Shipped: **seven security fixes**, each with a regression test that failed before it (untrusted trigger, task and judge text now wrapped and defused in any case and spacing · an approval must name its call · IPv6 tunnels to private addresses refused · replayed webhooks start nothing · `.RANZIP` is the reserved folder · MCP descriptions cut at 4,000 characters) · **simulated faults** in `ranzip-sim` (cut streams, typed failures, malformed output, seeded faults) and `FaultyRepository` · a **full disk** said in words and recoverable, a **`kill -9` mid-run** that recovers, concurrent writers · a model that **refuses** or **runs out of room** no longer ends as a success · an **adversarial suite** over every untrusted input · **14 fuzz targets** with a corpus and a weekly workflow ([testing](testing.md#fuzzing)) · **scale benchmarks** in CI at a tenth of the scale, which found three slow lists that are now 20 to 200 times faster (schema 10) ([testing](testing.md#benchmarks)) · **coverage** per crate in CI ([testing](testing.md#coverage)) · **schedules on `jiff`** with a cron evaluator of our own, and `chrono`, `chrono-tz` and `croner` gone ([#17](https://github.com/LuisPeixoto/ranzip/issues/17), ADR-0041) · **every interface string in one catalogue** with a lint that rejects literals, one formatter for dates, numbers and money, and a pseudo-locale ([#1](https://github.com/LuisPeixoto/ranzip/issues/1), ADR-0040) · **errors with stable codes** that the interface writes from its catalogue · **end-to-end tests** of the built app, five scenarios on Linux and a launch check on macOS and Windows ([#2](https://github.com/LuisPeixoto/ranzip/issues/2)) · **installers installed, started and removed** on a fresh runner of each system, and a checklist per release ([#3](https://github.com/LuisPeixoto/ranzip/issues/3)) · **documentation drift** audited, with the template the next audits use ([audits](audits/README.md)).

Guides: [testing](testing.md), [distribution](distribution.md), [desktop](desktop.md#text-and-languages). Decisions: [ADR-0040](adr/0040-interface-text-and-error-reasons.md), [ADR-0041](adr/0041-schedules-on-jiff-with-our-own-cron.md), [ADR-0042](adr/0042-quality-harnesses.md).

**What is left, each tracked:** driving the flows through WebDriver on Windows ([#27](https://github.com/LuisPeixoto/ranzip/issues/27); macOS has no WebDriver for its web view) · about 170 validation sentences that are text, not codes ([#26](https://github.com/LuisPeixoto/ranzip/issues/26), moved area by area in Phases 11 to 14) · GitHub Sponsors ([#4](https://github.com/LuisPeixoto/ranzip/issues/4)).

## ✅ Phase 11 — Runtime, providers and memory · v0.11.0

Phases 1 to 3 audited against the guidelines ([the audit](audits/phase-11-runtime-providers-memory.md): thirteen findings, each an issue and each fixed with a regression test that failed before the fix) and completed.
Fixed: **past work belonged to every agent of a project** (schema 11) · **secrets kept in past work** (tool arguments), in the project, organisation and report records, and by patterns that redaction missed (`password=…`, PEM keys, Google, Stripe and GitLab keys) · **a run whose lease
another engine took kept working beside it**, and two overlapping drives that left runs unfinished · a model call **cut at 60 seconds while its answer was still arriving** (the limit is now time without progress, ten minutes at most) · a **cost limit that never tripped on a model with no known price** ·
syncs that **cut a file again whenever its time changed**, loaded every text to count them and counted the whole tenant for each file written.
Completed: **long conversations are summarised** instead of cut ([ADR-0043](adr/0043-summaries-of-long-conversations.md)) · **retention** of finished runs, compacted or deleted, with a preview ([ADR-0044](adr/0044-retention-of-finished-runs.md), schema 14) ·
an **estimate before a run**, and budget, time and steps in New run (`ranzip run --estimate`, [ADR-0045](adr/0045-estimates-before-a-run.md)) · **OpenTelemetry export** over HTTP, off by default, with no prompt or answer in the bytes ([ADR-0046](adr/0046-opentelemetry-export.md)) ·
an **on-disk vector index**: search by meaning in 7 ms over 50,000 pieces and 49 ms over 490,000, and the limit rises from 200,000 to 500,000 pieces ([ADR-0047](adr/0047-index-of-document-vectors.md), schema 15) ·
**watched folders** that read again by themselves (schema 16) and **OCR for scanned PDFs** on this computer, from models that are checked, with *N via OCR* and *N scans not read* on each folder ([ADR-0048](adr/0048-watching-folders-and-reading-scans.md)) ·
**files attached to a run** with a button, `@` or by dropping them, checked before anything is read, and `ranzip run --attach` ([ADR-0049](adr/0049-files-attached-to-a-run.md)) · one place for the **settings** that live in the database (schema 13), `ranzip settings` and `ranzip retention`.
Every new setting is off, or conservative, until you change it.

Guides: [knowledge](knowledge.md), [memory](memory.md), [runtime](runtime.md), [persistence](persistence.md), [providers](providers.md), [testing](testing.md#benchmarks). Decisions: ADR-0043 to ADR-0049.

**What is left, each tracked:** summaries fold the history of one run, and the exchanges of earlier runs of a conversation are still dropped, not summarised ([#49](https://github.com/LuisPeixoto/ranzip/issues/49)) · the webhook settings still live in `settings.json`, not in the settings table ([#50](https://github.com/LuisPeixoto/ranzip/issues/50)) · a failure of the telemetry exporter is not reported
in the app ([#51](https://github.com/LuisPeixoto/ranzip/issues/51)) · about 170 validation sentences that are text, not codes ([#26](https://github.com/LuisPeixoto/ranzip/issues/26), moved area by area in Phases 12 to 14) · driving the flows through WebDriver on Windows ([#27](https://github.com/LuisPeixoto/ranzip/issues/27)) · GitHub Sponsors ([#4](https://github.com/LuisPeixoto/ranzip/issues/4)).

## ✅ Phase 12 — Tools, integrations and sandbox · v0.12.0

Phase 4 audited against the guidelines ([the audit](audits/phase-12-tools-integrations-sandbox.md): thirty-four findings, each an issue and each fixed with a regression test) and completed.
Fixed, security first: a Jira search could be **widened to other projects** · a workflow's HTTP step could be **aimed at any machine by the data that started it** · a link in the workspace walked around a grant ·
a remote server could make Ranzip call **private addresses** while signing in · a `*` in a host grant matched hosts others register · a tool could be approved after it had changed · **a run could plant a git hook** by writing into `.git`.
Completed: local MCP servers run in a **sandbox**, native or in a container ([ADR-0050](adr/0050-sandbox-of-local-mcp-servers.md), schema 17) · MCP **sampling and elicitation**, asked of you each time ([ADR-0051](adr/0051-sampling-and-elicitation.md)) ·
**runs and approvals over `ranzip mcp serve`**, each answer confirmed by you ([ADR-0052](adr/0052-runs-and-approvals-over-mcp.md)) · **sign-in** to GitHub, GitLab and Jira ([ADR-0053](adr/0053-sign-in-for-native-integrations.md)) ·
**git tools** that let a repository run nothing ([ADR-0054](adr/0054-git-tool.md)) · **pull requests**, from runs and workflows ([ADR-0055](adr/0055-pull-requests.md)) · a **new ticket** trigger ([ADR-0056](adr/0056-new-ticket-trigger.md)) · 22 catalogue entries, each local one pinned to a version.

**What is left, each tracked:** Windows confines a local server's processes only (files and network need container mode) · Slack takes a pasted token ·
the sign-in flows were tried against mock services, not the real ones · parts of the audit not examined ([#85](https://github.com/LuisPeixoto/ranzip/issues/85)) · about 120 validation sentences that are text, not codes ([#26](https://github.com/LuisPeixoto/ranzip/issues/26)).

## ✅ Phase 13 — Agents, teams and orchestration · v0.13.0

Phases 5 and 6 audited against the guidelines ([the audit](audits/phase-13-agents-teams-orchestration.md): twenty-one suspicions, nineteen proved and fixed with a test that failed first, two dropped with the reason) and completed.
Fixed, security first: the top run's **list of models did not hold two levels down** · an imported file could **widen an agent unseen** or name a skill folder outside the one given · **archived agents still ran** · a **cancel during delegation was undone** · a crash could leave a tree **stuck for ever** · the **sub-run cap could be raced** · a tree could work **past its root's time** · a cancelled tree's **cost disappeared** · evaluations did not see or isolate what **delegated agents** did.
Completed: **reasoning** shown as it arrives and kept ([ADR-0057](adr/0057-reasoning-shown-and-kept.md)) · **budgets by weight** that sub-runs can borrow from finished siblings ([ADR-0058](adr/0058-adaptive-budget-shares.md)) ·
**shared notes** for the agents of one task ([ADR-0059](adr/0059-a-notebook-for-a-tree.md), schema 18) · **team versions** and a team file ([ADR-0060](adr/0060-team-versions-and-files.md), schema 19) ·
**replay** of a run on another model, from its record or live ([ADR-0061](adr/0061-replaying-a-run.md)) · **quality suites** with weighted criteria, references and a regression gate, run in CI ([ADR-0062](adr/0062-quality-suites.md)) · **judging in batches** at half the price ([ADR-0063](adr/0063-judging-in-batches.md)).

**What is left, each tracked:** skills that need packages moved to Phase 14 ([#113](https://github.com/LuisPeixoto/ranzip/issues/113)) · only the judge's calls are batched, the cases themselves run one by one · batches and reasoning were tried against mock servers, not real providers ·
interface text still in the code on screens outside agents and runs ([#111](https://github.com/LuisPeixoto/ranzip/issues/111)) · an end-to-end scenario that sometimes leaves its run unfinished ([#112](https://github.com/LuisPeixoto/ranzip/issues/112)) · about 130 validation sentences that are text, not codes ([#26](https://github.com/LuisPeixoto/ranzip/issues/26)).

## ✅ Phase 14 — Workflows, projects and workforce · v0.14.0

Phases 7 to 9 audited against the guidelines ([the audit](audits/phase-14-workflows-projects-workforce.md): every finding fixed with a test that failed first) and completed.
Fixed, security first: a signed webhook could be **replayed** under a new delivery id · a token compare accepted extra zeros · test runs **sent reminders** · confirmations were not checked again at run time · **workflow runs escaped the worker's level and budget** · a skill's files were not checked when used · parallel steps could **overspend** a run · schedule, spend and week-start errors.
Completed: **skills with packages**, pinned, approved and sandboxed, native code only in a container ([ADR-0064](adr/0064-skills-with-packages.md), schema 20) ·
**period budgets** ([ADR-0065](adr/0065-workflow-period-budgets.md)), **sub-workflows** ([ADR-0066](adr/0066-sub-workflows.md)) and **task steps and triggers** ([ADR-0067](adr/0067-workflow-tasks.md)) ·
**custom lanes** ([ADR-0068](adr/0068-project-lanes.md), schema 21), **repeating tasks** ([ADR-0069](adr/0069-repeating-tasks.md)) and **project files** ([ADR-0070](adr/0070-project-files.md)) ·
**teams as workers** ([ADR-0071](adr/0071-teams-as-workers.md)), moving workers between departments and **org chart import** ([ADR-0072](adr/0072-org-chart-import.md)) · the first Python run no longer times out.

**What is left, each tracked:** an **on-call rotation** and people (Phase 27) · interface text still in the code on some screens ([#111](https://github.com/LuisPeixoto/ranzip/issues/111)) · validation sentences that are text, not codes ([#26](https://github.com/LuisPeixoto/ranzip/issues/26)) ·
webhooks were not received from real GitHub or GitLab services.

## ✅ Phase 15 — Model connections · v0.15.0

Many more ways to reach a model, so a person connects the service they already use without writing a provider by hand
([the guide](connections.md)).

- **One way to connect:** `ranzip provider connect <service>` and **Add provider** in the app, with a key (kept in the keychain), an **environment variable**,
  **a key printed by a command you wrote** (shown and approved by the hash of its exact arguments, run without a shell, bounded; [ADR-0074](adr/0074-key-printed-by-a-command.md)) and the clouds' own ways.
  A provider can have **several accounts**, one in use; every run records which account it used. **A saved account beats the environment** ([ADR-0073](adr/0073-accounts-of-model-providers.md), schema 22).
- **A catalogue of 310 services and 8 140 models** as data, pinned by size and SHA-256, with limits, capabilities and prices at the highest tier; the services Ranzip cannot speak are listed with the reason. **Updated only on request**, checked and shown as a diff before it is kept ([ADR-0075](adr/0075-catalogue-of-services.md)).
- **The large clouds:** **Azure OpenAI** (a key, a service principal of Entra ID or the Azure CLI; the models are the deployments of your resource) ·
  **Amazon Bedrock** (the Converse API with streaming; AWS Signature Version 4 and the event-stream framing written here and tested against independent vectors; access keys, a profile, single sign-on, a web identity or a Bedrock key) ·
  **Google Vertex AI** (a service account or application default credentials, through the compatible endpoint) ([ADR-0077](adr/0077-cloud-credentials.md)). Credential files are read only after you choose that method; nothing is scanned for.
- **Local servers found by themselves:** **LM Studio** and **vLLM** join Ollama, with their own listings, an optional key and the last good list kept while one is off ([ADR-0076](adr/0076-local-model-servers.md)).
- **Claude Code on this computer** as a provider for text, approved by its exact path and run alone in an empty folder with its tools, plugins and settings off ([ADR-0078](adr/0078-claude-code-as-a-provider.md)).
- **Settings, variants and policy:** extra headers and body fields (a credential only as `{env:…}` or `{secret:…}`), timeouts, cache lifetimes, an **Anthropic-compatible** kind, `provider/model#variant` with the effort levels built in and your own, models and providers that can be turned off, and a provider policy ([ADR-0079](adr/0079-provider-settings-variants-and-policy.md)).
- **Left out on purpose:** signing in with a ChatGPT, GitHub Copilot or Grok subscription, which work only by presenting another company's app ([ADR-0080](adr/0080-no-sign-in-with-a-subscription-of-another-service.md)); an API key or Claude Code reaches the same models.
- Found on the way and fixed: an Anthropic provider behind a proxy lost the path of its address, and the models of every Chat Completions server were asked for at `/chat/models`.

**What is left, each tracked:** Claude on Vertex AI, SAP AI Core, IBM watsonx.ai and GitLab Duo (their own protocols) · a bridge that gives Ranzip's tools to Claude Code · a profile that runs a program or assumes a role ·
real accounts were tried only where a key existed.

## ✅ Phase 16 — Agents under your control · v0.16.0

What using the product every day asked for: a person decides what an agent may do, what it knows and what stays.

- **Delete what you want:** a run, several runs or every finished one, a conversation, an archived agent, a provider (the built-in ones too), the runs of a workflow, evaluation runs and records of past work. The content goes for good; only the date and the cost stay, so a budget is not reset by deleting.
- **Permission levels for every agent:** only suggest, careful, read freely and ask before changing, or trusted, with exceptions per tool, in chat, new runs, tasks and workflows; *Approve and do not ask again* on an approval.
- **What an agent may reach, chosen instead of typed:** the MCP servers and their tools, built-in tools, connections, websites and folders, each checked as you write, with a sentence that says what it adds up to.
- **Make your own agents:** from scratch, from a description a model drafts for you to review, or from one of seventeen templates; duplicate any agent; give it a picture.
- **Memory that learns:** after a conversation an agent keeps what it learned about you and about the work, with the protection that what did not come from your own words waits for your review; every memory says where it came from.
- **A graph of what it knows**, with a timeline that shows how it grew.
- Providers take effect at once ([#139](https://github.com/LuisPeixoto/ranzip/issues/139)), and forms keep what you type.

Decisions: [ADR-0083](adr/0083-agent-permissions.md) permissions, [ADR-0084](adr/0084-pictures-of-agents-and-teams.md) pictures, [ADR-0085](adr/0085-memory-that-learns.md) learning, [ADR-0086](adr/0086-deleting-what-a-person-chooses.md) deleting and [ADR-0087](adr/0087-drafting-an-agent.md) drafting; schemas 23 to 25.
Found on the way and fixed: deleted text could stay readable in the free space of the database file, and a change could fail with *database is locked*.

**What is left, each tracked:** learning, drafting and the new templates were never run against a real model ([#144](https://github.com/LuisPeixoto/ranzip/issues/144)) ·
parts of the new screens were not exercised by hand ([#145](https://github.com/LuisPeixoto/ranzip/issues/145)).

## ✅ Phase 17 — Interface and languages · v0.17.0

Every screen audited and finished, and the app in three more languages.

- **Languages:** **Português (Brasil)**, **Español** and **简体中文**, with the system's language followed until you choose one in *Settings › Appearance*, dates, numbers and money in each language's own format, Portuguese's plural of zero, system fonts for Chinese, and the macOS menu bar and file dialogs in the language. A check in CI fails on a missing key, a lost placeholder, a wrong plural form, a word the glossary forbids or a translation made from older English; the READMEs are translated too. A native speaker's corrections are welcome ([translating](translating.md)).
- **Text:** every sentence of every screen is in the catalogue (a stricter lint fails on single words, plurals chosen by hand, labels built around values and tooltips), sentences made of pieces are whole messages with named values, and what was not text (classes, selectors, key names) is back in the code.
- **What the backend says** (validation, why a call waits for approval, why a run failed, the shipped catalogues) is translated where it is shown, from a table generated from the Rust sources ([ADR-0088](adr/0088-translating-what-the-backend-says.md)), and what is made from a template is named in your language.
- **Layout and states:** the screens were looked at in the real app at 960×600, 1280 and a large window, light and dark, with the longest language; an end-to-end scenario now checks every screen in every language at three sizes ([audit](audits/phase-17-interface.md)).

Decisions: [ADR-0088](adr/0088-translating-what-the-backend-says.md) and [ADR-0089](adr/0089-languages.md). No schema change: 0.16.0 data opens as it is.

**What is left, each tracked:** the sentences of the backend have no codes of their own, so a program cannot tell two apart ([#26](https://github.com/LuisPeixoto/ranzip/issues/26)) · the parts of the Phase 16 screens that were never exercised by hand, and a screen reader on any screen ([#145](https://github.com/LuisPeixoto/ranzip/issues/145)) · the space under page titles is larger than the design's ([#156](https://github.com/LuisPeixoto/ranzip/issues/156)) · a copy of the database before an upgrade ([#147](https://github.com/LuisPeixoto/ranzip/issues/147)).

## ✅ Phase 18 — AI Command Center & Universal Orchestrator · v0.18.0

Ranzip stops being only a set of tools and becomes a place where you say what you want and an assistant arranges it. You talk to it in
plain language; it reads what already exists, proposes a **plan**, and the platform carries out exactly what you approved.
Screens: Assistant (the start screen) and the assistant panel (⌘J, from any screen). Built from ChatBubble, Composer, Markdown,
ToolCallCard and the new PlanCard.

- **A conversation that knows the platform:** it answers questions about projects, agents, teams, tasks, workflows, integrations, memory,
  providers and runs, explains settings and limits, and keeps the context from one message to the next.
- **Plans you can read before anything happens:** what will be created, changed and reused, which agents, teams, workflows and tasks, which
  integrations are missing, which permissions are asked for and what will still ask you separately. Approve, refuse, or ask for changes in
  the conversation.
- **It does the work, not only the advice:** agents, teams, workflows, projects, tasks, priorities and dependencies, workers, catalogue MCP
  servers and facts to remember, reusing what exists instead of making it again.
- **Your control stays:** the assistant has no tool that writes; an approval covers exactly the listed steps, and deleting, widening what an
  agent may reach, connecting something, starting runs, turning on triggers and giving autonomy or budget each still ask you.
- **It follows up:** what is running, who is working, what is done, blocked or failed and why, what is missing, and a report of the work;
  you can stop a plan or change it while it runs.
- **It knows itself:** a catalogue of what Ranzip can do, checked so a new capability cannot be added without the assistant learning it.
- **Also from the command line and over MCP:** `ranzip assistant` and `ranzip plan`, and the same over `ranzip mcp serve`.

Guide: [the assistant](assistant.md) and [what it can do](assistant-capabilities.md). Decisions: [ADR-0090](adr/0090-the-assistant-and-its-plans.md) (the
assistant and its plans, with the security review) and [ADR-0091](adr/0091-the-capability-catalogue.md) (the catalogue). Schema 26 adds the `plans`
table: a program older than 0.18 refuses a database that has it. The [audit](audits/phase-18-assistant.md) lists what was found and fixed on the way.

**What is left, each tracked:** the assistant was tried with scripted models, never a real one ([#161](https://github.com/LuisPeixoto/ranzip/issues/161)) · the
panel has no end-to-end scenario ([#158](https://github.com/LuisPeixoto/ranzip/issues/158)), Ctrl+J is untried in WebView2
([#159](https://github.com/LuisPeixoto/ranzip/issues/159)) and 960×600 was not looked at in every language
([#162](https://github.com/LuisPeixoto/ranzip/issues/162)) · the list of conversations reads the newest 500 runs
([#160](https://github.com/LuisPeixoto/ranzip/issues/160)) · conversations cannot be renamed or deleted
([#163](https://github.com/LuisPeixoto/ranzip/issues/163)) · the catalogue's "asks again" is not compared with the sensitivity table by a test
([#164](https://github.com/LuisPeixoto/ranzip/issues/164)).

## ✅ Phase 19 — Autonomous AI Work Environment · v0.19.0

You hand Ranzip a goal; it prepares the place to work, coordinates agents, does the work, follows it to the end and hands you
something you can check. The assistant of Phase 18 plans and the platform applies what you approved; Phase 19 makes the platform a
place where that work really happens, under limits you approved once and can change at any time.

**Three things in one:** an *assistant* that understands, answers and looks things up; a *universal orchestrator* that manages
Ranzip itself (agents, teams, workflows, tasks, integrations) and reuses what exists before it makes anything new; and an
*autonomous work environment* where agents use tools to do real jobs and deliver results that can be verified.

- **Work is a record.** A goal with its success criteria, a team, activities with owners and dependencies, the decisions that wait for
  you, problems found, the deliverable and a journal. It lives across rounds, so you can stop it, close the app and say *continue from
  where we left off*. Nothing is lost: context, decisions and progress are kept.
- **An envelope, approved once.** A plan that starts work declares its limits: a budget of money and time, how many rounds and agents,
  which agents, what they may reach and which commands they may run. Inside the envelope the coordinator acts without asking you at
  every step; outside it, it asks. Deleting, connecting, sending anything out (push, pull request, messages, webhooks), fetching
  dependencies from the network and spending more than the envelope all still ask you. An approved plan never becomes a licence
  for something the plan did not list.
- **Real work on a real repository, on a copy.** The agents work on an isolated copy (a git worktree on a branch of its own); your
  folder is never touched. They read, search and edit code, and run commands and tests in the operating system's sandbox with the network off
  by default. The result is a branch and a diff for you to review and merge. The evidence that the tests passed is taken by the platform from the
  commands that ran, not from what a model says.
- **Agents that work together.** The coordinator splits the goal, delegates the independent parts in parallel, shares findings in a notebook,
  has one agent review another's work before delivering, notices conflicts and gathers one deliverable. It uses as many agents as the
  job needs, and reuses the ones you have.
- **Research and analysis.** Web search through a service you connect, reading pages as text, comparing alternatives and writing a
  report, with the sources named.
- **Following and continuing.** What is running, who is working, what is done, what is waiting, what went wrong, what needs you and what
  is left, in a Work screen, in the assistant, in the Inbox and from the command line. When a round fails, the next one investigates
  the cause, says what happened and, when it is within the envelope, tries a fix.
- **Lessons that are reviewed.** What a job taught (a fix, a command that works, a decision) is proposed as a lesson with where it came from and waits
  for your say before it is trusted; approved lessons are offered to later jobs on the same repository, with their age, and go stale.
- **The assistant keeps up.** A catalogue of tools checked by a test, so a capability that is added later is known to the assistant and
  to the coordinator; types of work are playbooks in code, so new kinds can be added.
- **Left over from Phase 18:** rename and delete conversations ([#163](https://github.com/LuisPeixoto/ranzip/issues/163)), a conversation list that reads
  every conversation ([#160](https://github.com/LuisPeixoto/ranzip/issues/160)), a test that compares what the catalogue says asks again
  with the sensitivity table ([#164](https://github.com/LuisPeixoto/ranzip/issues/164)), and the assistant tried with a real model
  ([#161](https://github.com/LuisPeixoto/ranzip/issues/161)).

Screens: Work (list and detail), the work card in the conversation and a decision in the Inbox. Built from the new WorkCard, EnvelopeCard and
ActivityList and from PlanCard, TreeView, TaskBoard, ApprovalCard and Callout. Faces: the desktop app, `ranzip work …` and MCP.

**What shipped:** [work](work.md) as a record that lives across rounds, a coordinator that splits, delegates and hands over, an envelope a person approves once
([ADR-0092](adr/0092-work-and-its-rounds.md), [ADR-0093](adr/0093-the-envelope-and-the-policy.md)), commands in the operating system's sandbox on a clone of the repository, delivered as a
branch ([ADR-0094](adr/0094-commands-and-the-isolated-copy.md)), `web.search` and `web.read` ([ADR-0095](adr/0095-looking-things-up-on-the-web.md)), `workspace.search` and `workspace.edit`,
lessons that wait for a person, the assistant's `start_work`, `continue_work`, `extend_work`, `stop_work`, `works.list` and `works.get` with a test that keeps its catalogue and the sensitivity table
together ([#164](https://github.com/LuisPeixoto/ranzip/issues/164)), conversations that can be renamed and deleted and a list that reads every run ([#163](https://github.com/LuisPeixoto/ranzip/issues/163),
[#160](https://github.com/LuisPeixoto/ranzip/issues/160)), `ranzip work …`, MCP `ranzip.works`, `ranzip.work_control` and `ranzip.answer_work`, the Work screen, its decisions and Settings › Web search, in
English, Portuguese, Spanish and Chinese. Schema 27 adds `works` and `work_events`: a program older than 0.19 refuses a database that has them. The [audit](audits/phase-19-work.md) lists what was found
and fixed on the way. One change from the plan: the copy is a **clone**, not a `git worktree`, because a worktree shares config, hooks and objects with the repository ([ADR-0094](adr/0094-commands-and-the-isolated-copy.md)).

**What is left, each tracked:** the limits of the sandbox ([#166](https://github.com/LuisPeixoto/ranzip/issues/166), [#167](https://github.com/LuisPeixoto/ranzip/issues/167),
[#168](https://github.com/LuisPeixoto/ranzip/issues/168), [#169](https://github.com/LuisPeixoto/ranzip/issues/169)) · the limit of agents is per delegation ([#170](https://github.com/LuisPeixoto/ranzip/issues/170)) ·
retention does not know which work a run belongs to ([#171](https://github.com/LuisPeixoto/ranzip/issues/171)) · proof is not tied to the criteria ([#172](https://github.com/LuisPeixoto/ranzip/issues/172)) ·
a whole piece of work was run with a real model only once, on one small task ([#161](https://github.com/LuisPeixoto/ranzip/issues/161)), and `exec.run` was not run on a real Windows machine ([#173](https://github.com/LuisPeixoto/ranzip/issues/173)) · a round started by a short-lived program is left running ([#177](https://github.com/LuisPeixoto/ranzip/issues/177)) ·
translations not read by native speakers ([#174](https://github.com/LuisPeixoto/ranzip/issues/174)) · no end-to-end scenario for the Work screen ([#175](https://github.com/LuisPeixoto/ranzip/issues/175)).

**Known limits, planned in the open:** on Windows the sandbox cannot confine files or the network, so commands there always ask
you; a work starts from the last commit of the repository, not from your uncommitted changes; the list of allowed commands is not a security
boundary (the operating system's sandbox is), because a test script runs whatever is in the project.

## ✅ Phase 20 — Ranzip: name, brand and responsive layout · v0.20.0

The product takes a new name, a new identity and screens that use the whole window.

- **The name is Ranzip** everywhere: the app, the command line, the crates, the data folder, the keychain service, the file formats, the MCP tools and the repository.
  It is a **clean break**: nothing written under the earlier name is read ([ADR-0096](adr/0096-the-product-is-called-ranzip.md)).
- **A new logo and colours:** the mark is rebuilt as a vector, the accent comes from the background of the mark, and the dark theme is a lighter grey.
- **Responsive screens:** no screen sits in a narrow centred column. Pages use the window, grids add columns as it widens, empty states fill their area, the organisation chart
  uses the canvas and Settings gets a section menu.
- Every screenshot in the repository is taken again.

## ✅ Phase 21 — Hierarchical AI Workforce & Intelligent Model Allocation · v0.21.0

The organisation stops being a picture. Agents have a **rank** of responsibility, every activity gets the **class of model** it needs, a failed activity **escalates** to a stronger model, and what each agent, team, project and model costs is kept and reported.
Screens: Workforce › Allocation, rank and class on the org chart and the worker page, Work › Organisation. Built from OrgChart, WorkerCard, MetricTile, ChartPanel and KeyValue.

- **Ranks and structures:** *Strategic*, *Specialist* and *Operational* ranks, optional on every worker; a structure of members for one project or one piece of work, made by Ranzip from the organisation when you give none. Nothing is rigid or required.
- **A model for each responsibility:** the models of a worker, a class (*Economy*, *Standard*, *Advanced*) or a rank; advanced models for planning and hard or risky decisions, cheap ones for routine work; a policy that names the models of each class or lets Ranzip choose from what is connected.
- **Delegation that allocates:** a superior says what kind of activity it is, how complex and how risky; Ranzip picks the cheapest model that is enough, never one the agent, its parent or the policy does not allow, and records why.
- **Escalation:** an activity that fails for want of capability is tried again, once per step, on the next class, with what the failed attempt did and the reason recorded; outages, limits and refusals never escalate.
- **Costs and quality:** every model response is recorded with the model that answered; usage by agent, team, project, work, activity, model and provider over a day, a week or a month; quality per model and kind of activity; estimates before a job; savings; limits and a cap for advanced models.
- **Work uses it by itself:** the coordinator of a piece of work gets its organisation, the model of each round and delegation is chosen by the policy, and the balance of the crew is checked.
- **The assistant organises it:** it can change the policy, and the ranks, classes and models of workers, in plan steps that ask you first; `ranzip usage` and `ranzip.usage` read the figures.

Decisions: [ADR-0097](adr/0097-ranks-classes-and-structures.md), [ADR-0098](adr/0098-allocation-and-escalation.md) (with the security review) and [ADR-0099](adr/0099-the-usage-ledger-and-quality.md). Schema 28. The guide is [allocation](allocation.md).

**Not in this phase:**

- A structure for a project as a whole (a structure is kept for one piece of work only).
- An `allocation.preview` read tool, to show a choice before a task runs.
- An `organise` plan operation: `edit_worker` and `start_work` cover it.
- The model and cost of each member on the Work organisation card.
- A daily budget for each agent, and people other than you (hiring them, sharing): Phase 27, with the Command Center.
- `reports_to` changes still do not ask, although they can change a worker's derived rank. The step asks only for the autonomy and budget it touches.

## ✅ Phase 22 — Real-World Autonomous Software Engineering · v0.22.0

Everything built so far was put to one real test: a person asks for a complete piece of software and Ranzip carries it from the request to a tested, audited and documented project, with real models and real agents and no simulated step.
The test project is **SupportHub**, a help desk (users and roles, customers, tickets with states, priorities and SLA, departments and queues, comments and history, in-app notifications, a dashboard, search and paging, and an audit trail), chosen because it needs every part of the platform at once.

- **A complete flow, run once:** the assistant read the request and proposed a plan; a person approved it; a piece of work built the application on an isolated copy over ten rounds, ran its tests, recorded 60 problems with severity, owner, cause, fix and proof, and handed over a branch; the person delivered it. It cost $7.92 for 2,976 model calls. The branch was then checked apart from the run: clean clone, 241 tests, the HTTP API and a real browser.
- **Models by rank on a real provider:** the coordinator and the strategic ranks used `deepseek-v4.1-flash` on OpenCode Go, and the lower ranks used the provider's other models, free ones included, chosen by the allocation policy. Every call, failure, retry and escalation is kept: `ranzip work calls`, `ranzip usage` and `ranzip work report`.
- **Permission modes** ([ADR-0102](adr/0102-permission-modes-of-a-work.md)): `manual`, `automatic` (the coordinator decides) and `bypass`, so a work can run for hours without a person at every call and without widening what the person approved.
- **Installing packages inside the envelope** ([ADR-0100](adr/0100-installing-packages-inside-the-envelope.md)), **problems with a life** ([ADR-0101](adr/0101-problems-with-a-life.md)), a repository with no commit as a starting point, `ranzip work report`, `ranzip work calls`, `ranzip work problem`, a notebook that lasts the rounds, a floor of steps for every member, and a work that cannot be handed over while a critical or high problem stands.
- **What the test is for:** it found what was missing. Ranzip was fixed where the flow stopped, each fix with a test that failed first (eighteen findings, in [the audit](audits/phase-22-supporthub.md)), and what could not be fixed is written down. Nothing was simulated to make a step pass.

What the run showed, without softening: the coordinator made two calls in three and spent 88% of the money; a third of the delegated attempts ended on a step or tool-call limit; the application's tests were green while its interface did not work until it was opened in a browser.

The guide is [autonomous engineering](autonomous-engineering.md) and the report of the run is in [the audit](audits/phase-22-supporthub.md) and [its generated report](audits/phase-22-supporthub-report.md).

**Not in this phase:**

- A link between a work and a project's tasks (the plan's project and the work do not mirror each other); the plan called it `feat/work-project-link` and schema 29.
- The Work screen showing the permission mode and the problems of a work.
- A tool of its own for a lower agent to ask its superior (the `agent:` access and `agents.delegate` do it).
- A notebook kept in the database between rounds (decisions go into the summaries and the repository).
- Agents that can syntax-check a script, and a browser inside the work.
- More than one application, more than one provider, Windows and Linux for the run.

## ✅ Phase 23 — Permissions without interruption · v0.23.0

A work is approved once and then runs without asking: the boundary is *where* an agent acts, not *what text* it types. In the SupportHub run of Phase 22 the visible journal held 31 decisions, 30 approved, and in 27 of them the command only read.
The goal: **one approval at the start, no interruption during the task and at most one confirmation at the end.**

- **A contained mode.** Inside the isolated copy and the operating system's sandbox with the network off, any command runs. Where the system cannot confine a command (Windows today), the questions stay until it can; [ADR-0104](adr/0104-isolating-commands-on-windows.md) proposes how to isolate there.
- **A ceiling the person sets once.** The assistant sets the permissions of each agent when it builds the crew, up to that ceiling; what fits inside it asks nobody.
- **Superiors approve the ones below.** Any agent above may approve a request from below; nobody approves their own request or grants what they do not hold, and every decision is on the record.
- **An outbox.** Pushes, publishing, messages, payments and deleting outside the copy wait in an outbox, bound to the exact call, without stopping the rest of the work; a person releases them at the end.
- **A check before starting.** Access, keys, tools and budget are verified, and what is missing is asked in one list.
- **An undo of the delivery** (a restore point for the one change a work makes to the person's repository: the branch it adds).
- **Every refusal says what the agent can do instead**, and the coordinator can adjust the steps and tools of the agents below it.
- **A final screen** with the changes and the pending sends, and delivery from the app, with no terminal.

Decision: [ADR-0103](adr/0103-permissions-without-interruption.md), with its security review. Schema 29 (the outbox); the link between a work and a project's tasks, which was to use schema 29, moves to schema 30.

The [audit](audits/phase-23-permissions.md) records a real run on free models: what it found (the coordinator was told every command asks, so it asked), what was fixed, and what it did not verify.

## ✅ Phase 24 — Requirements and screens · v0.24.0

Every request for a new system goes through requirements and screens before any code, and the person sets up nothing. Small fixes do not go through these stages, and a system with no interface skips the screens.
Before this phase the assistant asked one or two short questions and there was no agent for design.

The flow: the person asks for a system; the assistant interviews them in plain words, a few questions at a time, takes the files they attach and confirms a summary; the team writes the requirements and
draws screens that can be clicked through; the person reviews the requirements, the screens, the plan and the cost on one screen, changes them by talking, and presses **Start**. That is the only approval.

- **Ready-made agents:** a *requirements analyst* (from the product manager) and a *UX designer*.
- **An interview that ends only when** the users, their roles, the data, the rules and what is left out are clear.
- **Requirements with numbered acceptance criteria**, and **screens in HTML** with an index that links each requirement to its screen.
- **Stages of a work** (requirements, screens, waiting for approval, building) **enforced by the platform**, not only by the prompt.
- **Before the approval** the team writes only under `docs/`, runs no command and has a cost limit of its own.
- **The approval is bound to the content** of the requirements, the screens and the plan.
- **A review screen in the app**; the preview of the screens is isolated, with no network and no access to the app.
- **The assistant proposes** whether it is a new system or an adjustment, and the person can change it.

Done when: asking for a new system starts the interview by itself; no code is written before the approval; the person changes requirements and screens before starting; a small fix does not go through the stages.

The guide is [requirements and screens](requirements-and-screens.md); the decisions are [ADR-0105](adr/0105-requirements-and-screens-before-code.md) (stages and an approval bound to the content) and
[ADR-0106](adr/0106-an-isolated-preview-of-the-screens.md) (the preview). The database goes to schema 30 (records only).

The [audit](audits/phase-24-requirements-and-screens.md) records a real run on free models, what it and the reviews found, what was fixed, and what it did not verify.

## Phase 25 — Verified quality ✅ · v0.25.0

A green test suite is not proof: in the SupportHub run of Phase 22 the suite passed while the interface did not work. This phase comes before the clones, so that code is not multiplied without verification.

- **A browser inside the work:** the system the team builds runs in the sandbox and is used like a person would, with no way to reach the network outside (only the app's own loopback port is open).
- **Agents receive images:** screenshots, logos and the person's references, for the models that can read them; the others are told an image was there.
- **Agents check the syntax of scripts** without running them.
- **Proof at delivery:** every acceptance criterion points to a proof that passed, and every approved screen exists in the built system and is compared with the approved one. A broken interface stops the delivery.
- **The reviewer is never the author** and receives the diff ready-made.

Done when: a broken interface prevents delivery; the delivered screen is compared with the approved one; every acceptance criterion has a proof; opening ports in the sandbox went through a security review, with tests of the refusals.

## ✅ Phase 26 — Architects and planning · v0.26.0

A group of architects plans before anybody programs. The assistant coordinates, a chief architect settles the conflicts and the builders build. A small project uses one architect.
Before this phase the plan of a build was a few paragraphs, the tasks were whatever the team wrote as it went, with no size, order or way to know they were done, and nothing could be replanned after **Start**.

- **A planning stage of its own**, after the screens: architects for the product, the data, the backend, the frontend and security as the project needs them, and a chief architect who decides conflicts.
- **The number of architects follows the size of the project**, decided by the platform and not by a model.
- **An architect reads the files before writing decisions**, and the platform checks it.
- **APIs and the data model are closed before any code.**
- **Small tasks, the size of an agent's limit**, each with an owner, its dependencies and its acceptance criteria; a task too big for its owner is refused.
- **The tasks of a work are linked to the tasks of its project.**
- **The plan is on the same approval screen** as the requirements and screens, in plain words: who does what, what it costs, what it can touch and what is assumed.
- **A change after the start replans only the tasks it affects**, and the person approves only what changed.

Done when: a medium project produces a plan with contracts and tasks with the right dependencies; the person changes the plan before starting; no task goes over the limit for being too big.

The guide is [architects and the plan](planning.md); the decisions are [ADR-0111](adr/0111-architects-and-plan-before-code.md) (the stage and the plan) and
[ADR-0112](adr/0112-project-link-and-replanning.md) (the link with the project and replanning). The database goes to schema 32.

The [audit](audits/phase-26-architects.md) records the real runs on a free model, what they and the reviews found, what was fixed, and what was not fixed or verified.

## ✅ Guided interface · v0.27.0

Making the app usable without knowing its vocabulary ([ADR-0113](adr/0113-a-guided-interface.md)): a Home screen to start from · a top bar that
says where you are · New task in numbered steps · settings by subject, chosen rather than typed · *Choose your AI* in three steps · the choice of
AI in the assistant's chat · a default spending limit · one Activity entry for the inbox, work and runs. Still to come: the same treatment for
workflows, projects, teams, the workforce, integrations, memory and documents.

## Phase 27 — Command Center · v0.28.0

The complete interface: dashboards, monitoring, logs and observability, reports, settings and permissions.
Screens: Overview, Logs and traces, Settings (permissions and policy, members, secrets, retention, updates). Built from MetricTile, ChartPanel, LogStream, HealthGrid, ToggleRow and KeyValue.

- **Overview:** runs today, **spend against a daily budget**, runs waiting for people, success rate, spend per day against the previous period, spend by provider, the waiting queue, health with 24 hours of history, a live log, periods (today, 7 and 30 days) and *Export report*.
- **Logs and traces:** a live view with filters by source and level, a trace waterfall for a run or workflow, the selected line with its span and run, secrets redacted before anything is stored, export and alerts.
- **Settings:** permission and policy rules (ask first, allow or deny, with the hits of the week), the approval switches ("Always for this run" off for databases and money), members and roles (Owner, Approver, Viewer), secrets, retention and updates.
- Per-provider latency (p95) and spend; today's budget in the sidebar.
- **Accounts, people and roles** (Owner, Approver, Viewer), behind the existing repository trait (the tenant is already part of every record). They unlock what earlier phases deferred: *Share* on projects, hiring people as workers, on-call rotations as workflow approvers, memory shared between people, and the **daily budget**.

## Phase 28 — Marketplace & Ecosystem · v0.29.0

Sharing agents, skills, integrations and workflows.
Screens: Browse, listing, publish. Built from ListingCard, Tabs, Stepper, Callout and Modal.

- Search, categories (agents, teams, workflows, skills, integrations), sorting, ratings and install counts, and the publisher.
- Every item lists the permissions it asks for before install, and nothing is granted until a person says so.
- The listing page and the publish flow.

**Numbering.** Phase 16 was added in December 2026, and the assistant took Phase 18 afterwards. Architecture decisions and audits written before call the interface phase 16 and the Command Center 17 or 18; the Autonomous AI Work Environment took Phase 19 in December 2026, and the new name and layout took Phase 20, and Hierarchical AI Workforce & Intelligent Model Allocation took Phase 21, Real-World Autonomous Software Engineering took Phase 22, Permissions without interruption took Phase 23, Requirements and screens took Phase 24, Verified quality took Phase 25, and Architects and planning took Phase 26, so the Command Center is now Phase 27 and the Marketplace Phase 28.

## Across phases

- **Signed releases and automatic updates** (see [distribution](distribution.md)).
- **Organisations and a shared store** for teams, behind the existing repository trait (the tenant is already part of every record). People and roles arrive with the Command Center (Phase 27).

## Ideas

Not planned yet: a Temporal or Postgres backend for team deployments; a classifier-based router; image and audio generation; the cloud providers' own APIs as integrations.
