<p align="center">
<a href="https://ranzip.com"><img src="docs/readme/hero-en.svg" width="100%" alt="Ranzip. Agents that do real work, under rules you set." /></a>
</p>

<h1 align="center"><img src="docs/images/icon.png" width="32" height="32" align="top" alt="" /> Ranzip</h1>

<p align="center">English · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="Latest release" src="https://img.shields.io/github/v/release/LuisPeixoto/ranzip?style=flat-square&color=960756&labelColor=210120&label=release" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://img.shields.io/github/actions/workflow/status/LuisPeixoto/ranzip/ci.yml?branch=main&style=flat-square&labelColor=210120&label=CI" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-960756?style=flat-square&labelColor=210120" /></a>
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><img alt="macOS, Windows and Linux" src="https://img.shields.io/badge/macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-790355?style=flat-square" /></a>
  <a href="https://ranzip.com"><img alt="ranzip.com" src="https://img.shields.io/badge/ranzip.com-cd274f?style=flat-square" /></a>
</p>

<p align="center">
  <a href="https://ranzip.com"><strong>Website</strong></a> ·
  <a href="https://ranzip.com/docs/getting-started/"><strong>Documentation</strong></a> ·
  <a href="https://github.com/LuisPeixoto/ranzip/releases/latest"><strong>Download</strong></a> ·
  <a href="docs/roadmap.md"><strong>Roadmap</strong></a>
</p>

Ranzip is the harness under the model. It decides what an agent may see and do, stops for a person when it matters, and keeps a record of everything. Whichever model does the thinking.

> [!NOTE]
> **Early development.** Get the [latest release](https://github.com/LuisPeixoto/ranzip/releases/latest), or follow what is done and what is next in the [roadmap](docs/roadmap.md).
> **A cloud provider receives the conversation of a run**; use `--local-only` to keep everything on your computer.

<p align="center">
<img src="docs/screenshots/work-plan-light.png" width="100%" alt="The plan under review: who does what, what each may reach, the tasks in order, the API and the data" />
<br /><sub>The plan you read before anything is built.</sub>
</p>

## The idea

A model can be powerful. The strength is in *integration, orchestration and control.*

Ranzip is the infrastructure under that. It is not tied to one model, and its core does not know which one is behind it.

<table>
<tr>
<td width="33%" valign="top">
<img src="docs/readme/icon-see.svg" width="40" height="40" alt="" />
<p><strong>What it may see</strong><br />Every run has explicit grants: folders, sites, tools. What it was never given it cannot reach, even if it asks, and a prompt hidden in a tool result unlocks nothing.</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-act.svg" width="40" height="40" alt="" />
<p><strong>What it may do</strong><br />Each tool call is checked against the rules before it runs. Money, time, steps and size are limited, and a run that goes past a limit stops with a reason.</p>
</td>
<td width="33%" valign="top">
<img src="docs/readme/icon-approve.svg" width="40" height="40" alt="" />
<p><strong>When a person says yes</strong><br />A call that changes something waits for you. Your answer is tied to that exact call, counts once, and survives closing the program.</p>
</td>
</tr>
</table>

## How it works

<p align="center"><img src="docs/readme/journey-en.svg" width="100%" alt="You describe it. A team plans it. You approve once." /></p>

For a new system no code is written first. The team writes down what you asked for, draws the screens, plans the work, and you read all of it before anything is built.

1. **It writes down what you asked for.** The assistant interviews you, then an analyst writes the requirements: who uses it, what they may do, the rules, and numbered acceptance criteria. Nothing is built from a guess.
2. **It draws the screens.** A designer draws every screen in plain HTML and CSS, linked to the requirements. You click through them in a preview that runs no script and reaches nothing.
3. **Architects plan the build.** Architects close the API and the data model and cut the work into small tasks, each with an owner, what it waits for, and how to know it is done.
4. **One approval, bound to what you read.** You see the cost, the limits and the envelope of what the agents may reach. Pressing Start approves exactly that, and nothing more.
5. **It builds in a copy, and nothing leaves.** The work happens in a copy of your repository, inside the sandbox of the system. A push, a pull request or a message waits in an outbox until you send it.

[Read how work runs](docs/work.md)

## Control

Nothing is allowed by default, and everything is recorded. This is the approval card of the app, made small: one approval, for one exact call.

<p align="center"><img src="docs/readme/approval-en.svg" width="88%" alt="Approval needed: notes.put. refused · this approval was already used. It asks again." /></p>

- **Bound to the exact call.** An approval is tied to the tool and its arguments by a fingerprint. Change one letter and it asks again.
- **Counts once.** An answer cannot be reused for another call, and a model cannot forge one.
- **Survives a crash.** State is saved after every step. A finished tool never runs twice, and one that cannot be repeated asks first.
- **Leaves a record.** Ordered events that can be replayed, with secrets removed from events and logs.

[Read how permissions work](docs/permissions.md)

## Highlights

### <img src="docs/readme/icon-approve.svg" width="24" height="24" align="top" alt="" /> Control and safety

- **Nothing is allowed by default.** An execution has explicit grants. A tool the model was never given is refused even if the model asks for it, and a prompt injected through a tool result cannot unlock anything.
- **Human in the loop that cannot be forged.** A call that changes something suspends the execution until a person answers. The answer is bound to the exact tool and arguments (by hash), can be given once, and survives closing the program.
- **Survives crashes.** State is saved after every step in SQLite. A stopped execution continues from its checkpoint; a finished tool is never run twice, and one that cannot safely be repeated asks you first.
- **You decide how much each agent asks.** Four [levels](docs/agents.md#what-it-may-do-without-asking), from *only suggests* to *trusted*, with exceptions per tool, and *approve and don't ask again* on an approval. Its MCP servers, tools, websites and folders are [chosen on one screen](docs/agents.md#choosing-what-it-may-do-in-the-app), with what they add up to in a sentence.
- **Everything is recorded.** Ordered, replayable events; a summary of model, tools, timings and usage; trace spans that follow the OpenTelemetry GenAI names (and can go to your own collector, off by default); secrets redacted from events and logs.
- **Delete what you want.** Runs, conversations, agents, workflows, evaluations, memories and providers; the [content goes from the database file](docs/persistence.md#deleting-runs), and only dates and cost stay, so a budget is not reset.
- **Bounded.** Iterations, tool calls, tokens, cost, time, output size: every limit is explicit and fails with a clear reason.

### <img src="docs/readme/icon-agents.svg" width="24" height="24" align="top" alt="" /> Agents and teams

- **Agents you can trust to change.** Reusable [agents](docs/agents.md) with instructions, [skills](docs/skills.md) (with pinned, sandboxed [packages](docs/skills.md#packages) when they need them), tools, memory of their own and a list of models they may use. Every change is a version, every run records which one it used, and [evaluations](docs/evals.md) tell you whether a change made the agent worse. Start from scratch, from a description, or from twenty-five ready-made agents, chat with them in the app, or call them over MCP.
- **Agents that work together.** An agent can ask other agents, several at once and several levels deep, through one tool, `agents.delegate`. [Teams](docs/teams.md) say who leads and who may be asked. A parent waits without holding a worker, what it spends and may do only **shrinks** down the tree, an approval asked anywhere below reaches you at the top, and the app draws the whole [tree](docs/orchestration.md).
- **A workforce with a leash you set.** [Workers](docs/workforce.md) are your agents with a role, a department and someone to answer to. Five levels of autonomy, a weekly budget and a time for each task decide what a worker does without asking; tools that always ask still ask. A virtual manager plans the week and writes the Friday report, on a schedule that is off until you turn it on.
- **See why, and try again.** A model's [reasoning](docs/providers.md#reasoning) appears as it arrives; a finished run can be [replayed on another model](docs/runtime.md#replaying-a-run) without running anything twice; [suites](docs/evals.md#suites-and-regressions) catch answers that got worse.

### <img src="docs/readme/icon-work.svg" width="24" height="24" align="top" alt="" /> Work and delivery

- **Hand over a goal; check what comes back.** [Work](docs/work.md) is done by agents in rounds, on a copy of your repository, inside an envelope you approve once: money, time, agents, who may use what, and what may wait to be sent. **Nothing interrupts it.** Commands run in the copy and the operating system's sandbox with the network off, agents above approve what the ones below need, and every refusal says what to do instead; what would leave your computer (a push, a pull request, a message) waits in an **outbox**. At the end one confirmation delivers the branch and sends what you chose. Where the system cannot confine commands (Windows today) they still ask.
- **A new system starts with requirements and screens.** The assistant interviews you in plain words; the team writes [numbered requirements and HTML screens](docs/requirements-and-screens.md) you click through in an isolated preview. Nothing is built until you press Start on what you reviewed.
- **Architects plan before the code.** The API and the data model are closed and the build is cut into [small tasks with owners and dependencies](docs/planning.md), shown before Start and on a project board; a later change replans only what it touches.
- **Proved, not just green.** A new system is run inside the sandbox and used in a browser that reaches nothing else: every acceptance criterion needs a proof, every screen you approved is compared with the built one, a broken page stops the hand-over, and the code is reviewed by an agent that wrote none of it ([verified quality](docs/verification.md)).
- **Say what you want; approve what it does.** The [assistant](docs/assistant.md) reads your agents, teams, workflows, projects and runs, and when something has to change it writes a **plan** you read first: what it makes, what it reuses, what it cannot do and what will still ask you. It has no tool that writes; only you approve a plan, and deleting, widening access, connecting, spending and unattended triggers each ask again. From the app (⌘J on any screen), `ranzip assistant` or over MCP.
- **Work that runs by itself and stops for you.** [Workflows](docs/workflows.md) join triggers (a schedule, a webhook, an event), agents, conditions and approvals into a graph you draw. They are versioned, a test run asks before every action, a step that sends without asking is confirmed when you publish, an approval is bound to exactly what you were shown, and a budget per day, week or month stops them from spending more.
- **Tasks that your agents pick up.** [Projects](docs/projects.md) hold tasks for you and your agents on a board, a list and a timeline. Moving an agent's task to *In progress* starts its run, a finished run lands in *Review* with its answer, boards take lanes of your own, tasks can repeat, and a project's manager plans through tools that ask before they change anything.

### <img src="docs/readme/icon-memory.svg" width="24" height="24" align="top" alt="" /> Models, memory and connections

- **Model agnostic.** The loop talks to a small `ModelGateway` contract. [Anthropic, OpenAI, Gemini, compatible servers and Ollama](docs/providers.md) plug in behind it; keys stay in your system keychain; routes fall back when a provider fails.
- **Memory you control.** Facts and preferences that a person approves (during a run a model can only propose), what an agent you let [learn](docs/memory.md#memory-that-learns) takes from your own words, earlier runs of a conversation, folders of documents that runs cite (kept up to date, scanned PDFs read on your computer), and a record of past work, found by keyword and, if you choose a model, by meaning. A [graph](docs/memory.md#the-memory-graph) shows how it all hangs together. What a run was given is recorded and shown. See [memory](docs/memory.md) and [knowledge](docs/knowledge.md).
- **Connects to the outside, under your rules.** An [MCP client](docs/mcp.md) (stdio and HTTP, OAuth) whose tools are pinned and reviewed by you, local servers [sandboxed](docs/mcp.md#the-sandbox-of-a-local-server), [native integrations](docs/integrations.md) (HTTP, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres) behind per-resource grants, with sign-in and pull requests, [git tools](docs/tools.md#git) that let a repository run nothing, a [WebAssembly sandbox](docs/sandbox.md) for code, and `ranzip mcp serve` to share your memory with other tools, or to run and approve from them.

### <img src="docs/readme/icon-platform.svg" width="24" height="24" align="top" alt="" /> Platform

- **In your language.** The app follows your system's language and speaks English, [Português (Brasil), Español and 简体中文](docs/translating.md), with dates, numbers and money written the way your language writes them. A native speaker's corrections are welcome.
- **One code base, three systems.** Rust core, Tauri shell, tested on macOS, Windows and Linux.

## Screenshots

The pictures below were taken before 0.27.0: the top bar, Home, Settings, AI models and the assistant's message box look different now.

### Assistant and work

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-plan-dark.png" alt="A plan from the assistant: steps in order, the ones that ask again, what only you can do, and Approve plan" />
<br /><sub>The assistant proposes; you read the plan.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-done-light.png" alt="A plan the platform applied: every step done, with the fingerprint of what was approved" />
<br /><sub>An approved plan, applied step by step.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/assistant-panel-light.png" alt="The assistant's panel over the Runs screen, opened with ⌘J" />
<br /><sub>⌘J opens the same conversation over any screen.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/work-proofs-light.png" alt="The proofs of a finished work: each approved screen beside the built one, and the review by an agent that wrote none of it" />
<br /><sub>Proof: approved screens beside built ones.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/work-replan-light.png" alt="A change asked for while it builds: only the new task waits, for your approval" />
<br /><sub>A change replans only what it touches.</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### Runs and approvals

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/images/ui-new-run.png" alt="New run" />
<br /><sub>Choose what a run may use. Anything that changes something says it asks first.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/images/ui-approval.png" alt="Approval card" />
<br /><sub>The tool, the exact arguments, why you are asked, and a fingerprint of the call.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-git-push-light.png" alt="A git push waiting for approval, with the remote, branch, commit and diff" />
<br /><sub>A push asks with the exact commit and its diff, and never forces.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/approval-db-light.png" alt="A database change waiting for approval" />
<br /><sub>What a change would do, with the SQL highlighted.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/replay-compare-light.png" alt="A replay compared with the original run, side by side" />
<br /><sub>A finished run replayed on another model, its tools answered from the record.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/run-notes-reasoning-dark.png" alt="A run with the notes its agents share and the reasoning of each step" />
<br /><sub>Shared notes, and what the model thought at each step.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/run-tree-light.png" alt="A run and the agents it asked" />
<br /><sub>The work tree: who was asked, what each cost, how it ended.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/runs-delete-dark.png" alt="Deleting three runs, with what goes for good and what is kept" />
<br /><sub>Deleting says what goes for good and what stays.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/inbox-dark.png" alt="The Inbox" />
<br /><sub>Everything waiting for a decision, oldest first, in one place.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/new-run-attachments-dark.png" alt="New run with files attached and what it is expected to cost" />
<br /><sub>Files attached with <code>@</code> or by dropping them, and the expected cost.</sub>
</td>
</tr>
</table>

### Agents and teams

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agents-new-light.png" alt="Starting a new agent from scratch, from a description or from a template" />
<br /><sub>A new agent from scratch, a description or a ready-made one.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-access-light.png" alt="How freely an agent works, and a summary of what it can do" />
<br /><sub>What an agent may do is chosen, not typed.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-chat-light.png" alt="An agent's chat" />
<br /><sub>Talk to an agent: tool calls and approvals sit in the conversation.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-versions-light.png" alt="Versions of an agent" />
<br /><sub>Every change is a version you can compare and roll back.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-evals-light.png" alt="An agent's evaluations, with judging in a batch" />
<br /><sub>Evaluation cases, judged in a batch at half the price.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/agent-skill-packages-light.png" alt="The packages a skill needs, waiting for approval" />
<br /><sub>A skill's packages, pinned by hash and approved before anything runs.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/team-page-dark.png" alt="A team: its lead, the members it asks and its versions" />
<br /><sub>Who leads, who may be asked, and every version kept.</sub>
</td>
<td width="50%"></td>
</tr>
</table>

### Workflows, projects and workforce

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-editor-light.png" alt="The workflow editor" />
<br /><sub>Triggers, an agent, a condition, an approval and actions on a canvas.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-run-dark.png" alt="A workflow run waiting for an approval" />
<br /><sub>A run stopped for a person: the card shows exactly what is approved.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-budget-dark.png" alt="A workflow that starts when a task is done, runs another workflow and makes a task, within a weekly budget" />
<br /><sub>Starts when a task ships, within a weekly budget.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workflow-new-ticket-dark.png" alt="A workflow that starts on a new ticket and opens a pull request" />
<br /><sub>Starts on a new issue and opens a pull request.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-board-light.png" alt="A project board" />
<br /><sub>Tasks for you and your agents, with what needs you.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-lanes-light.png" alt="A project board with its own lanes" />
<br /><sub>Lanes of your own, each counting as one of four states.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/projects-timeline-dark.png" alt="A project timeline" />
<br /><sub>Bars by progress, today, and arrows between tasks.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-chart-light.png" alt="The org chart" />
<br /><sub>You at the top, who answers to you below, and each worker's figures.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/workforce-departments-light.png" alt="Workers grouped by department, one of them a team" />
<br /><sub>Agents and teams as workers, moved between departments.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/worker-page-dark.png" alt="A worker" />
<br /><sub>Autonomy, limits, schedule, tasks and what it did this week.</sub>
</td>
</tr>
</table>

### Memory and documents

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/memory-graph-dark.png" alt="The memory graph: who remembers what, the subjects, the conversations it was learned in and what waits for a person" />
<br /><sub>What each agent learned, where, and what still waits for you.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/documents-light.png" alt="Documents: folders that are watched, with scanned PDFs read on this computer" />
<br /><sub>Folders kept up to date, files read from scans and one that could not be read.</sub>
</td>
</tr>
</table>

### Integrations and settings

<table>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/integrations-connected-light.png" alt="Integrations" />
<br /><sub>Servers and services, live. Tools wait for your review.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/server-sandbox-light.png" alt="The sandbox of a local MCP server" />
<br /><sub>A local server starts sandboxed: folders, network and what is enforced.</sub>
</td>
</tr>
<tr>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-mcp-serve-dark.png" alt="The command that lets other MCP clients use Ranzip" />
<br /><sub>Starting runs and answering approvals are off until you choose.</sub>
</td>
<td width="50%" valign="top">
<img src="docs/screenshots/settings-general-dark.png" alt="Settings: long conversations, how long runs are kept, and telemetry" />
<br /><sub>Summaries, retention with a preview, and telemetry off until you give an address.</sub>
</td>
</tr>
</table>

## What it does

| Area | What it does | Guide |
|---|---|---|
| Execution engine and lifecycle | Create, start, pause, resume, cancel, recover. Eleven states, validated transitions | [Runtime](docs/runtime.md) |
| The loop | Context, model call, tool calls, validation, limits, retries, timeouts | [Runtime](docs/runtime.md) |
| Context builder | Ordered, budgeted sources; memory plugs in through it | [ADR-0007](docs/adr/0007-context-builder.md) |
| Tools | MCP-shaped contract, schema validation, timeouts, output caps, eight demo tools | [Tools](docs/tools.md) |
| Permissions and policy | Grants, rules, approvals, prompt-injection containment, tenants | [Permissions](docs/permissions.md) |
| Events and observability | Versioned, persisted, replayable events; spans, redaction, execution summary | [Events](docs/events.md), [Permissions](docs/permissions.md#credentials) |
| Persistence | SQLite, atomic commits, checkpoints, leases, idempotency, recovery | [Persistence](docs/persistence.md) |
| Command line and desktop | `ranzip run`, `approve`, `events`, `recover`…; runs, live view, approval card, providers and keys | [Command line](docs/cli.md), [Desktop app](docs/desktop.md) |
| Providers | Anthropic, OpenAI, Gemini, Ollama, LM Studio, vLLM, Azure, Amazon Bedrock, Vertex AI, Claude Code and about three hundred more by name; routes and fallback | [Providers](docs/providers.md), [Connections](docs/connections.md) |
| Memory and documents | Conversation, approved facts, past work, frozen recall; folders of text, code, HTML and PDF with citations | [Memory](docs/memory.md), [Documents](docs/knowledge.md) |
| MCP and integrations | Both protocol eras, stdio and HTTP, OAuth, pinned tools, Ranzip as a server; HTTP, webhooks, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres | [MCP](docs/mcp.md), [Integrations](docs/integrations.md) |
| Code sandbox | JavaScript (QuickJS) and Python in WebAssembly: no network, hard limits | [Code sandbox](docs/sandbox.md) |
| Agents and teams | Versioned agents, skills, evaluations, delegation with budgets and permissions that only shrink, approvals up the tree | [Agents](docs/agents.md), [Orchestration](docs/orchestration.md), [Teams](docs/teams.md) |
| Workflows, projects and workforce | Triggers and graphs with approvals; boards, lists and timelines; workers in departments with autonomy and budgets | [Workflows](docs/workflows.md), [Projects](docs/projects.md), [Workforce](docs/workforce.md) |
| Work | Agents in rounds on a copy of your repository, inside an envelope you approve once; requirements, screens, plan and proof | [Work](docs/work.md), [Requirements and screens](docs/requirements-and-screens.md), [Architects and the plan](docs/planning.md), [Verified quality](docs/verification.md) |
| Assistant | Proposes plans of typed steps; you approve, a deterministic executor applies, sensitive steps ask again | [The assistant](docs/assistant.md) |

## Install

Installers, command line archives and `SHA256SUMS` are attached to the [latest release](https://github.com/LuisPeixoto/ranzip/releases/latest).

| System | App | Command line |
|---|---|---|
| **macOS** | `.dmg` for Apple silicon and Intel | `tar.gz`, arm64 and x86_64 |
| **Windows** | `.msi` or `.exe` | `.zip`, x86_64 |
| **Linux** | `.AppImage`, `.deb` or `.rpm` | `tar.gz`, x86_64 (static) and arm64 |

The builds are **not signed yet**, so your system warns you the first time. [What to do about the warning](docs/distribution.md).

Or build from source, with Rust 1.97 or newer and, for the desktop app, Node.js 22 or newer:

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## Quick start

Try it on a throwaway data folder:

```bash
export RANZIP_HOME=$(mktemp -d)/ranzip                 # a throwaway data folder

ranzip run "What is 17*23 and save it as result" \
  --allow math.evaluate --allow notes.put --approve never
# runs math.evaluate, then stops: notes.put changes something and asks first (exit code 3)

ranzip list
ranzip approve <execution-id>                          # from another process; continues from the checkpoint
ranzip events  <execution-id>                          # the complete, ordered record
```

With a real model (the conversation goes to that provider, or stays here with Ollama):

```bash
ranzip provider set-key anthropic                      # hidden prompt; kept in the system keychain
ranzip run "What is 17*23?" --allow math.evaluate      # uses Anthropic when it has a key, else the demo model
ranzip run "What time is it?" --allow clock.now --model ollama/qwen3:1.7b --local-only
```

More in [getting started](docs/getting-started.md). To use the runtime from Rust:

```bash
cargo run -p ranzip-runtime --example embed
```

## Documentation

| | |
|---|---|
| **Start** | [Getting started](docs/getting-started.md) · [Desktop app](docs/desktop.md) · [Command line](docs/cli.md) · [Troubleshooting](docs/troubleshooting.md) |
| **Runtime and safety** | [Runtime](docs/runtime.md) · [Permissions](docs/permissions.md) · [Tools](docs/tools.md) · [Events](docs/events.md) · [Persistence](docs/persistence.md) · [Code sandbox](docs/sandbox.md) |
| **Models and memory** | [Providers](docs/providers.md) · [Connections](docs/connections.md) · [Model allocation](docs/allocation.md) · [Memory](docs/memory.md) · [Documents](docs/knowledge.md) |
| **Agents** | [Agents](docs/agents.md) · [Skills](docs/skills.md) · [Evaluations](docs/evals.md) · [Orchestration](docs/orchestration.md) · [Teams](docs/teams.md) · [Workforce](docs/workforce.md) · [The assistant](docs/assistant.md) · [What the assistant can do](docs/assistant-capabilities.md) |
| **Work and delivery** | [Work](docs/work.md) · [Requirements and screens](docs/requirements-and-screens.md) · [Architects and the plan](docs/planning.md) · [Verified quality](docs/verification.md) |
| **Automation and connections** | [Workflows](docs/workflows.md) · [Projects](docs/projects.md) · [MCP](docs/mcp.md) · [Integrations](docs/integrations.md) |
| **Project** | [Architecture](docs/architecture.md) · [Design system](docs/design-system.md) · [Testing](docs/testing.md) · [Engineering guidelines](docs/engineering-guidelines.md) · [Distribution](docs/distribution.md) · [Website](docs/website.md) · [Translating](docs/translating.md) · [Roadmap](docs/roadmap.md) |

Decisions are recorded in the [ADRs](docs/adr), and there is a [technology comparison](docs/research/runtime-landscape.md).

## Project layout

```
crates/
  # core and runtime
  ranzip-core           execution model, lifecycle and contracts
  ranzip-runtime        engine, loop, tools, policy, context, events
  ranzip-store          SQLite persistence of executions, events, checkpoints
  ranzip-sandbox        JavaScript and Python in WebAssembly
  ranzip-net            network guard and pinned downloads
  # models and memory
  ranzip-providers      adapters behind the ModelGateway contract
  ranzip-connect        accounts, sign-in, catalogue of services
  ranzip-oauth          PKCE, loopback answer, token calls
  ranzip-memory         conversation, facts, knowledge, records
  ranzip-sim            simulated models for tests and demos
  # agents and work
  ranzip-agents         versioned agents, skills, evaluations
  ranzip-assistant      plans proposed and applied
  ranzip-work           rounds on a copy, inside an envelope
  ranzip-browser        the browser a built system is used in
  ranzip-workflows      triggers, graphs of steps, people who decide
  ranzip-projects       tasks that start runs, a planning manager
  ranzip-workforce      workers, autonomy and budgets
  # the outside world
  ranzip-mcp            Model Context Protocol client
  ranzip-integrations   native integrations behind grants
  ranzip-hub            assembles the connections for CLI and app
  ranzip-tools          built-in demonstration tools
  # faces and measures
  ranzip-cli            the ranzip command line
  ranzip-bench          times what people wait for
apps/desktop            Tauri 2 shell and Svelte 5 interface
docs/                   guides, architecture, decision records
site/                   the website at ranzip.com
```

## Contributing

Bug reports, documentation, tests and code are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md), the [engineering guidelines](docs/engineering-guidelines.md) and the [code of conduct](CODE_OF_CONDUCT.md).

## Security

Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)

<p align="center">
<a href="https://ranzip.com"><img src="docs/readme/footer-en.svg" width="100%" alt="Download it and try it on a throwaway folder. ranzip.com" /></a>
</p>
