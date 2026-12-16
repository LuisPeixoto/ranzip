<p align="center"><img src="docs/images/icon.png" width="96" alt="Ranzip logo" /></p>

<h1 align="center">Ranzip</h1>

<p align="center">English · <a href="README.pt-BR.md">Português (Brasil)</a> · <a href="README.es.md">Español</a> · <a href="README.zh-CN.md">简体中文</a></p>

<p align="center"><a href="https://ranzip.com"><strong>ranzip.com</strong></a></p>

<p align="center"><strong>A harness for AI.</strong> Run activities with explicit permissions, human approval, limits,<br/>
checkpoints and a complete record, whichever model does the thinking.</p>

<p align="center">
  <a href="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml"><img alt="CI" src="https://github.com/LuisPeixoto/ranzip/actions/workflows/ci.yml/badge.svg" /></a>
  <a href="LICENSE"><img alt="License: MIT" src="https://img.shields.io/badge/license-MIT-blue.svg" /></a>
  <img alt="Rust and Tauri" src="https://img.shields.io/badge/Rust%20%2B%20Tauri-macOS%20%C2%B7%20Windows%20%C2%B7%20Linux-5b4bdb" />
</p>

![Ranzip waiting for your approval before a tool changes anything](docs/images/ui-approval.png)

> **Status: early development.** Phases 1 to 26 are done: the **runtime**, **providers**, **memory**, **tools and integrations**, **agents**,
> **orchestration**, **workflows**, **projects** and the **workforce**; phases 10 to 14 audited them against the
> [engineering guidelines](docs/engineering-guidelines.md) and finished what was deferred; phase 15 widened the
> [ways to reach a model](docs/connections.md); phase 16 put agents, their memory and what is kept under your control; and phase 17 audited every screen and added
> **Português (Brasil), Español and 简体中文**; phase 18 added the [assistant](docs/assistant.md), a conversation that sets things up through plans you approve, and phase 19 added [work](docs/work.md): agents that do a job in rounds, inside limits you approve once. Phase 20 gave the product its new name, mark and colours, and screens that use the whole window. Phase 21 gave workers a rank and the models of delegated work a class, so each task gets the cheapest model that is enough, and it shows what each model costs and how well it does ([allocation](docs/allocation.md)). Phase 22 built real software with real models and fixed what that showed, and phase 23 lets a work run on one approval, without interruptions. Phase 24 puts [requirements and screens](docs/requirements-and-screens.md) before any code of a new system, phase 25 makes delivery [prove](docs/verification.md) that what was built works, and phase 26 puts a team of architects and a [plan](docs/planning.md) between the screens and the code. Next come the Command Center and the Marketplace (see the [roadmap](docs/roadmap.md)).
> **A cloud provider receives the conversation of a run**; use `--local-only` to keep everything on your computer.

A model can be powerful, but the real strength is in **integration, orchestration and control**. Ranzip is the
infrastructure under that: it decides what a model may see, what it may do, when a person must say yes, and it records
everything. It is not tied to one model or provider, and the core does not know which one is behind it.

## Highlights

- **Nothing is allowed by default.** An execution has explicit grants. A tool the model was never given is refused even
  if the model asks for it, and a prompt injected through a tool result cannot unlock anything.
- **Human in the loop that cannot be forged.** A call that changes something suspends the execution until a person answers.
  The answer is bound to the exact tool and arguments (by hash), can be given once, and survives closing the program.
- **Survives crashes.** State is saved after every step in SQLite. A stopped execution continues from its checkpoint; a
  finished tool is never run twice, and one that cannot safely be repeated asks you first.
- **You decide how much each agent asks.** Four [levels](docs/agents.md#what-it-may-do-without-asking), from *only suggests* to
  *trusted*, with exceptions per tool, and *approve and don't ask again* on an approval. Its MCP servers, tools, websites and
  folders are [chosen on one screen](docs/agents.md#choosing-what-it-may-do-in-the-app), with what they add up to in a sentence.
- **Delete what you want.** Runs, conversations, agents, workflows, evaluations, memories and providers; the
  [content goes from the database file](docs/persistence.md#deleting-runs), and only dates and cost stay, so a budget is not reset.
- **Everything is recorded.** Ordered, replayable events; a summary of model, tools, timings and usage; trace spans that
  follow the OpenTelemetry GenAI names (and can go to your own collector, off by default); secrets redacted from events and logs.
- **Model agnostic.** The loop talks to a small `ModelGateway` contract. [Anthropic, OpenAI, Gemini, compatible servers and
  Ollama](docs/providers.md) plug in behind it; keys stay in your system keychain; routes fall back when a provider fails.
- **Memory you control.** Facts and preferences that a person approves (during a run a model can only propose), what an agent
  you let [learn](docs/memory.md#memory-that-learns) takes from your own words, the earlier runs of a
  conversation, folders of documents that runs cite (kept up to date as they change, scanned PDFs read on your computer), and a record of
  past work, found by keyword and, if you choose a model, by meaning. A [graph](docs/memory.md#the-memory-graph) shows how
  it all hangs together and how it grew. Give a run a file with `@`, the Attach button or by dropping it.
  What a run was given is recorded and shown. See [memory](docs/memory.md) and [knowledge](docs/knowledge.md).
- **Connects to the outside, under your rules.** An [MCP client](docs/mcp.md) (stdio and HTTP, OAuth) whose tools are pinned and
  reviewed by you, local servers [sandboxed](docs/mcp.md#the-sandbox-of-a-local-server) and anything they ask put to you,
  [native integrations](docs/integrations.md) (HTTP, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres) behind per-resource
  grants, with sign-in and pull requests, [git tools](docs/tools.md#git) that let a repository run nothing, a
  [WebAssembly sandbox](docs/sandbox.md) for code, and `ranzip mcp serve` to share your memory with other tools, or to run and
  approve from them.
- **Agents you can trust to change.** Reusable [agents](docs/agents.md) with instructions, [skills](docs/skills.md) (with pinned, sandboxed [packages](docs/skills.md#packages) when they need them), tools, memory of their own and
  a list of models they may use. Every change is a version, every run records which one it used, and [evaluations](docs/evals.md) tell you whether a change made
  the agent worse. Start from scratch, from a description, or from twenty-five ready-made agents, chat with them in the app, or call them over MCP.
- **Agents that work together.** An agent can ask other agents, several at once and several levels deep, through one tool, `agents.delegate`.
  [Teams](docs/teams.md) say who leads and who may be asked. A parent waits without holding a worker, what it spends and may do only
  **shrinks** down the tree, an approval asked anywhere below reaches you at the top, and the app draws the whole [tree](docs/orchestration.md).
- **See why, and try again.** A model's [reasoning](docs/providers.md#reasoning) appears as it arrives; a finished run can be [replayed on another model](docs/runtime.md#replaying-a-run) without running anything twice; [suites](docs/evals.md#suites-and-regressions) catch answers that got worse.
- **Work that runs by itself and stops for you.** [Workflows](docs/workflows.md) join triggers (a schedule, a webhook, an event), agents, conditions and approvals into a graph you draw. They are
  versioned, a test run asks before every action, a step that sends without asking is confirmed when you publish, an approval is bound to exactly what you were shown, and a budget per day, week or month stops them from spending more.
- **Tasks that your agents pick up.** [Projects](docs/projects.md) hold tasks for you and your agents on a board, a list and a timeline. Moving an agent's task to *In progress* starts its run, a finished
  run lands in *Review* with its answer, boards take lanes of your own, tasks can repeat, and a project's manager plans through tools that ask before they change anything.
- **A workforce with a leash you set.** [Workers](docs/workforce.md) are your agents with a role, a department and someone to answer to. Five levels of autonomy, a weekly budget and a time for each task decide
  what a worker does without asking; tools that always ask still ask. A virtual manager plans the week and writes the Friday report, on a schedule that is off until you turn it on.
- **Say what you want; approve what it does.** The [assistant](docs/assistant.md) reads your agents, teams, workflows, projects and runs, and when something has to change it
  writes a **plan** you read first: what it makes, what it reuses, what it cannot do and what will still ask you. It has no tool that writes; only you approve a plan, and deleting,
  widening access, connecting, spending and unattended triggers each ask again. From the app (⌘J on any screen), `ranzip assistant` or over MCP.
- **Hand over a goal; check what comes back.** [Work](docs/work.md) is done by agents in rounds, on a copy of your repository, inside an envelope you approve once: money, time, agents, who may use what, and what may wait to be sent. **Nothing interrupts it.** Any command runs in the copy and the operating system's sandbox with the network off,
  agents above approve what the ones below need, and every refusal says what to do instead; what would leave your computer (a push, a pull request, a message) waits in an **outbox**. At the end you see what changed and what waits, and one confirmation
  delivers the branch and sends what you chose, from the app. Where the system cannot confine commands (Windows today) they still ask. Close the app and continue later; from the app, `ranzip work` or over MCP.
- **Proved, not just green.** A new system is run inside the sandbox and used in a browser that reaches nothing else: every
  acceptance criterion needs a proof, every screen you approved is compared with the built one, a broken page stops the hand-over, and
  the code is reviewed by an agent that wrote none of it ([verified quality](docs/verification.md)).
- **In your language.** The app follows your system's language and speaks English, [Português (Brasil), Español and 简体中文](docs/translating.md), with dates, numbers and money written the way your language writes them. A native speaker's corrections are welcome.
- **One code base, three systems.** Rust core, Tauri shell, tested on macOS, Windows and Linux.
- **Bounded.** Iterations, tool calls, tokens, cost, time, output size: every limit is explicit and fails with a clear reason.

## Screenshots

| | |
|---|---|
| ![A plan from the assistant: steps in order, the ones that ask again, what only you can do, and Approve plan](docs/screenshots/assistant-plan-dark.png) | ![A plan the platform applied: every step done, with the fingerprint of what was approved](docs/screenshots/assistant-done-light.png) |
| ![The proofs of a finished work: each approved screen beside the built one, and the review by an agent that wrote none of it](docs/screenshots/work-proofs-light.png) | |
| ![The plan under review: who does what, what each may reach, the tasks in order, the API and the data](docs/screenshots/work-plan-light.png) | ![A change asked for while it builds: only the new task waits, for your approval](docs/screenshots/work-replan-light.png) |
| The assistant proposes; you read the plan, and steps that widen access or spend still ask you on their own. | An approved plan, applied step by step. |

| | |
|---|---|
| ![The assistant's panel over the Runs screen, opened with ⌘J](docs/screenshots/assistant-panel-light.png) | |
| ⌘J opens the same conversation over any screen. | |

| | |
|---|---|
| ![The memory graph: who remembers what, the subjects, the conversations it was learned in and what waits for a person](docs/screenshots/memory-graph-dark.png) | ![How freely an agent works, and a summary of what it can do](docs/screenshots/agent-access-light.png) |
| The memory graph: what each agent learned, where, and what still waits for you, with the weeks below. | What an agent may do is chosen, not typed: how freely it works, and a summary from the same policy that decides during a run. |
| ![Starting a new agent from scratch, from a description or from a template](docs/screenshots/agents-new-light.png) | ![Deleting three runs, with what goes for good and what is kept](docs/screenshots/runs-delete-dark.png) |
| A new agent from scratch, from a description or from one of the ready-made ones. | Deleting says what goes for good and what stays: the cost, so spend and budgets do not change. |

| | |
|---|---|
| ![A project board with its own lanes](docs/screenshots/projects-lanes-light.png) | ![A workflow that starts when a task is done, runs another workflow and makes a task, within a weekly budget](docs/screenshots/workflow-budget-dark.png) |
| A board with lanes of your own, each counting as one of four states. | A workflow that starts when a task is shipped, runs another and plans the follow-up, within a weekly budget. |
| ![Workers grouped by department, one of them a team](docs/screenshots/workforce-departments-light.png) | ![The packages a skill needs, waiting for approval](docs/screenshots/agent-skill-packages-light.png) |
| Agents and teams as workers, moved between departments. | A skill's packages, pinned by hash and approved before anything runs. |

| | |
|---|---|
| ![A replay compared with the original run, side by side](docs/screenshots/replay-compare-light.png) | ![A run with the notes its agents share and the reasoning of each step](docs/screenshots/run-notes-reasoning-dark.png) |
| A finished run replayed on another model, its tools answered from the record, beside the original. | The notes the agents of a task share, and what the model thought at each step. |
| ![A team: its lead, the members it asks and its versions](docs/screenshots/team-page-dark.png) | ![An agent's evaluations, with judging in a batch](docs/screenshots/agent-evals-light.png) |
| A team says who leads and who may be asked, and keeps every version. | Evaluation cases, with the judge's work sent in a batch at half the price. |

| | |
|---|---|
| ![A git push waiting for approval, with the remote, branch, commit and diff](docs/screenshots/approval-git-push-light.png) | ![The sandbox of a local MCP server](docs/screenshots/server-sandbox-light.png) |
| A push asks with the exact commit and its diff, and never forces. | A local MCP server starts sandboxed: its folders, the network, and what this computer enforces. |
| ![A workflow that starts on a new ticket and opens a pull request](docs/screenshots/workflow-new-ticket-dark.png) | ![The command that lets other MCP clients use Ranzip](docs/screenshots/settings-mcp-serve-dark.png) |
| A workflow that starts when an issue is created and opens a pull request. | Other MCP clients can use Ranzip; starting runs and answering approvals are off until you choose. |

| | |
|---|---|
| ![Documents: folders that are watched, with scanned PDFs read on this computer](docs/screenshots/documents-light.png) | ![New run with files attached and what it is expected to cost](docs/screenshots/new-run-attachments-dark.png) |
| Documents: folders kept up to date as they change, files read from scans (*2 via OCR*) and a scan that could not be read. | New run: files attached with `@` or by dropping them, and what the run is expected to cost, from your last similar runs. |
| ![Settings: long conversations, how long runs are kept, and telemetry](docs/screenshots/settings-general-dark.png) | |
| Settings: summaries of long conversations, how long runs are kept (with a preview), and telemetry that is off until you give an address. | |

| | |
|---|---|
| ![The workflow editor](docs/screenshots/workflow-editor-light.png) | ![A workflow run waiting for an approval](docs/screenshots/workflow-run-dark.png) |
| A workflow on its canvas: triggers, an agent, a condition, an approval and actions. | A run stopped for a person: the card shows exactly what is being approved. |
| ![The org chart](docs/screenshots/workforce-chart-light.png) | ![A worker](docs/screenshots/worker-page-dark.png) |
| The workforce: you at the top, who answers to you below, and each worker's figures. | A worker: autonomy, limits, schedule, tasks and what it did this week. |
| ![A project board](docs/screenshots/projects-board-light.png) | ![A project timeline](docs/screenshots/projects-timeline-dark.png) |
| The board: tasks for you and your agents, with what needs you. | The timeline: bars by progress, today, and arrows between tasks. |

| | |
|---|---|
| ![A run and the agents it asked](docs/screenshots/run-tree-light.png) | ![The Inbox](docs/screenshots/inbox-dark.png) |
| The work tree: who was asked, what each cost, how it ended. | Everything waiting for a decision, oldest first, in one place. |

| | |
|---|---|
| ![An agent's chat](docs/screenshots/agent-chat-light.png) | ![Versions of an agent](docs/screenshots/agent-versions-light.png) |
| Talk to an agent: tool calls and approvals sit in the conversation. | Every change is a version you can compare and roll back. |

| | |
|---|---|
| ![New run](docs/images/ui-new-run.png) | ![Approval card](docs/images/ui-approval.png) |
| Choose what a run may use. Anything that changes something says it asks first. | The tool, the exact arguments, why you are asked, and a fingerprint of the call. |

| | |
|---|---|
| ![Integrations](docs/screenshots/integrations-connected-light.png) | ![A database change waiting for approval](docs/screenshots/approval-db-light.png) |
| Servers and services, live. Tools wait for your review. | What a change would do, with the SQL highlighted. |

## What is in Phases 1 to 18

| Area | What it does | Guide |
|---|---|---|
| Execution engine and lifecycle | Create, start, pause, resume, cancel, recover. Eleven states, validated transitions | [Runtime](docs/runtime.md) |
| The loop | Context, model call, tool calls, validation, limits, retries, timeouts | [Runtime](docs/runtime.md) |
| Context builder | Ordered, budgeted sources; memory plugs in through it | [ADR-0007](docs/adr/0007-context-builder.md) |
| Tools | MCP-shaped contract, schema validation, timeouts, output caps, eight demo tools | [Tools](docs/tools.md) |
| Permissions and policy | Grants, rules, approvals, prompt-injection containment, tenants | [Permissions](docs/permissions.md) |
| Events | Versioned, persisted, replayable, followed live | [Events](docs/events.md) |
| Persistence | SQLite, atomic commits, checkpoints, leases, idempotency, recovery | [Persistence](docs/persistence.md) |
| Observability | Spans, redaction, execution summary | [Permissions](docs/permissions.md#credentials) |
| Command line | `ranzip run`, `approve`, `events`, `recover`… | [CLI](docs/cli.md) |
| Desktop app | Runs, new run, live view, approval card, providers and keys, model picker | [Desktop](docs/desktop.md) |
| Providers | Anthropic, OpenAI, Gemini, Ollama, LM Studio, vLLM, Azure, Amazon Bedrock, Vertex AI, Claude Code and about three hundred more by name; accounts, keys in the keychain, variants; routes and fallback | [Providers](docs/providers.md), [Connections](docs/connections.md) |
| Memory | Conversation, approved facts, past work, scopes, frozen recall, calibrated token budgets | [Memory](docs/memory.md) |
| Documents | Folders of text, code, HTML and PDF; citations; keyword and embeddings search | [Documents](docs/knowledge.md) |
| MCP | Client for both protocol eras, stdio and HTTP, OAuth, pinned and reviewed tools, catalogue, import; Ranzip as a server | [MCP](docs/mcp.md) |
| Integrations | HTTP, signed webhooks, GitHub, GitLab, Jira, Slack, Discord, SQLite, Postgres; grants per resource | [Integrations](docs/integrations.md) |
| Code sandbox | JavaScript (QuickJS) and Python in WebAssembly: no network, hard limits | [Sandbox](docs/sandbox.md) |
| Agents | Versioned agents, skills, memory of their own, model allow-list, evaluations, starter agents | [Agents](docs/agents.md) |
| Orchestration | Parallel and nested delegation, structured handoff, budgets and permissions that only shrink, approvals up the tree, teams | [Orchestration](docs/orchestration.md), [Teams](docs/teams.md) |
| Workflows | Versioned graphs with schedules, webhooks, events and task changes, conditions, approvals, actions, sub-workflows and period budgets; `ranzip serve` | [Workflows](docs/workflows.md) |
| Projects | Tasks for you and your agents: board with your own lanes, list, timeline, deliverables, history, dependencies, repeating tasks, project files, and a manager that plans through tools that ask | [Projects](docs/projects.md) |
| Workforce | Agents and teams as workers in departments, five levels of autonomy, weekly budgets, org chart import, a manager that plans and reports | [Workforce](docs/workforce.md) |
| Work | Agents work on a copy of your repository in rounds, inside an envelope you approve once (money, time, agents, commands); proof is read from what ran, you take a branch to review; research through a search service you connect | [Work](docs/work.md) |
| Requirements and screens | A new system starts with an interview, numbered requirements and HTML screens you click through in an isolated preview; nothing is built until you press Start on what you reviewed | [Requirements and screens](docs/requirements-and-screens.md) |
| Architects and the plan | Architects close the API and the data model and break the build into small tasks with owners and dependencies, shown before Start and on a project board; a later change replans only what it touches | [Architects and the plan](docs/planning.md) |
| Assistant | A conversation that knows Ranzip and proposes plans of typed steps; you approve, a deterministic executor applies, sensitive steps ask again, in the app, on the command line and over MCP | [Assistant](docs/assistant.md) |

## Install

Prebuilt installers will be attached to each [release](https://github.com/LuisPeixoto/ranzip/releases). The first releases
are not signed (see [distribution](docs/distribution.md)). To build from source you need Rust 1.97 or newer and, for the
desktop app, Node.js 22 or newer:

```bash
git clone https://github.com/LuisPeixoto/ranzip.git && cd ranzip
cargo build --release -p ranzip-cli        # target/release/ranzip
cd apps/desktop && npm install && npm run tauri build
```

## Quick start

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

| Guide | |
|---|---|
| [Getting started](docs/getting-started.md) | Build it, run the first activity |
| [The runtime](docs/runtime.md) | Executions, lifecycle, loop, limits, failures |
| [Permissions, policy and approvals](docs/permissions.md) | What an AI may do, and how a person decides |
| [Tools](docs/tools.md) | The contract, the built-in tools, writing your own |
| [Events](docs/events.md) | Every event and how to follow them |
| [Persistence and recovery](docs/persistence.md) | What is saved, what happens after a crash |
| [Providers, models and routing](docs/providers.md) | The kinds of provider, keys, routes and fallback |
| [Connecting to model providers](docs/connections.md) | Three hundred services by name, accounts, the clouds, local servers, Claude Code, variants |
| [Memory](docs/memory.md) | What Ranzip remembers, who writes it, how a run finds it, how to forget |
| [Documents](docs/knowledge.md) | Indexing folders, citations, embeddings |
| [MCP servers](docs/mcp.md) | Using, trusting and serving MCP |
| [Integrations](docs/integrations.md) | Connections, grants and what each tool guards |
| [The code sandbox](docs/sandbox.md) | JavaScript and Python, limits and files |
| [Agents](docs/agents.md), [Skills](docs/skills.md), [Evaluations](docs/evals.md) | Reusable agents you can version and test |
| [Orchestration](docs/orchestration.md), [Teams](docs/teams.md) | Agents asking agents: delegation, trees, budgets, approvals |
| [Workflows](docs/workflows.md) | Triggers, steps, people, versions, the host and webhooks |
| [Projects](docs/projects.md) | Tasks that agents pick up, the board, the timeline and the manager |
| [Workforce](docs/workforce.md) | Workers, departments, autonomy, budgets and the manager's week |
| [The assistant](docs/assistant.md) | Plans you approve, what still asks you, and [what it can do](docs/assistant-capabilities.md) |
| [Work](docs/work.md) | Rounds, the envelope, the copy and the branch, what always asks, and its limits |
| [Requirements and screens](docs/requirements-and-screens.md) | The interview, the requirements and screens of a new system, the review and Start |
| [Architects and the plan](docs/planning.md) | Who designs, what they write, the plan you approve, the board and changing it while it builds |
| [Command line](docs/cli.md) | Every command, option and exit code |
| [Desktop app](docs/desktop.md) | The Tauri app |
| [Design system](docs/design-system.md) | Tokens, themes and the component kit |
| [Architecture](docs/architecture.md) | Layers, contracts, decisions; the [ADRs](docs/adr) |
| [Technology comparison](docs/research/runtime-landscape.md) | LangGraph, OpenAI Agents SDK, ADK, Temporal, MCP and others: what we took, what we built |
| [Testing](docs/testing.md) | How each required case is proven, and the benchmarks, fuzzing, coverage and end-to-end tests |
| [Engineering guidelines](docs/engineering-guidelines.md) | The rules every change follows, and where Ranzip enforces them |
| [Distribution](docs/distribution.md) | Installers, signing, releases |
| [Website](docs/website.md) | The site at ranzip.com: how it is built, checked and published, and its domain |
| [Troubleshooting](docs/troubleshooting.md) | Symptom, cause, fix |
| [Roadmap](docs/roadmap.md) | What is done, and the twenty phases |

## Project layout

```
crates/
  ranzip-core      model and contracts: lifecycle, permissions, events, the traits everything depends on (no I/O)
  ranzip-runtime   the engine, loop, tools, policy, context, events, in-memory repository
  ranzip-store     SQLite persistence and the data folder lock
  ranzip-sim       simulated models: scripted, failure-injecting, rule-based demo
  ranzip-tools     built-in demonstration tools
  ranzip-cli       the `ranzip` command line
apps/desktop      Tauri 2 shell (src-tauri) and the Svelte 5 interface (src)
docs/             guides, architecture, decision records, research
```

## Contributing

Bug reports, documentation, tests and code are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md), the
[engineering guidelines](docs/engineering-guidelines.md) and the
[code of conduct](CODE_OF_CONDUCT.md). Report vulnerabilities privately, as described in [SECURITY.md](SECURITY.md).

## License

[MIT](LICENSE)
