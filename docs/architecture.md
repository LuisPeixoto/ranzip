# Architecture

Ranzip is a desktop platform for orchestrating AI models, tools and (later) agents. **Phase 1 builds the Harness
Runtime**: the core that runs one AI-driven activity from request to result under control. Everything later (providers,
memory, tools over MCP, agents, workflows, tasks, the full interface) is a client or a plug-in of this core.

## Layers

```
Frontend (Svelte)        Tauri runtime (commands, Channel events)        CLI
        └──────────────────────────┬─────────────────────────────────────┘
                                   ▼
                          ranzip-runtime  ── Engine (ExecutionEngine)
        ┌────────────┬─────────────┼───────────────┬──────────────┬────────────┐
   Loop + retries   Context     ToolExecutor   PolicyEngine    EventBus     Scheduler
                    Builder     + registry     (grants, limits, (broadcast)  (local)
                                               approvals)
        └────────────┴─────────────┼───────────────┴──────────────┴────────────┘
                                   ▼
                              ranzip-core   (contracts + model, no I/O)
                                   ▲
        ranzip-store (SQLite)   ranzip-sim (simulated models)   ranzip-tools (demo tools)   [Phase 2+: providers, MCP]
```

- **Rust core** owns every rule that needs consistency or safety. The frontend never decides permissions or state.
- **Tauri runtime** is a thin layer: typed commands in, events out through a `Channel`.
- **External services** (providers, tools) are always behind a trait.

## One execution, step by step

An *execution* is one run of one activity. A conversation may own many executions; they share nothing except what the
client passes in.

1. `Engine::create(NewExecution)` validates input, applies the idempotency key (same key → same execution), stores
   `Created`, publishes `execution.created`.
2. `Engine::start(id)` moves it to `Queued`; the scheduler hands it to a worker, which takes a lease and moves it to
   `Running`.
3. **Loop.** Each iteration: build context → checkpoint → call the model (`WaitingForModel`) → classify the answer.
   - *Final answer*: run the `ResultValidator`s; success → `Completed`; rejected → feed the reason back (bounded) or
     `Failed`.
   - *Tool calls*: for each call, resolve the tool, validate arguments against its JSON Schema, ask the policy engine
     **now** (`Allow` / `Deny` / `RequireApproval`), then run it (`WaitingForTool`) with timeout and output cap. The
     result is appended as untrusted data and the loop continues.
   - `RequireApproval` persists an approval bound to the call hash and moves to `WaitingForApproval`. The worker
     releases the execution. `Engine::approve/deny` later re-queues it.
   - `agents.delegate` is intercepted after the same checks: a `DelegationPlanner` turns the tasks into child executions, the call is marked `Delegated`, the run moves to
     `WaitingForChildren` and the worker is released. When the last child is finished the engine hands the results back, rolls their usage up and re-queues the parent.
4. Limits are checked every iteration (iterations, tool calls, tokens, cost, wall-clock). Exceeding one fails the
   execution with a specific error and a final event.
5. Cancellation (`CancellationToken`) is honoured at every await; pause takes effect at the next step boundary.

## Contracts (ranzip-core)

Each trait is one responsibility with a reason to exist.

| Trait | Responsibility | Why it is a trait |
|---|---|---|
| `ExecutionEngine` | The operations clients call: create, start, get, subscribe, cancel, pause, resume, approve, deny, recover | The CLI, the desktop shell and later modules (workflows, agents, tasks) depend on this contract, not on the runtime crate |
| `ModelGateway` | One model call: `ModelRequest` → `ModelResponse` (text or tool calls, usage) | Phase 2 adds providers; tests and demos use the simulator |
| `ContextBuilder` / `ContextSource` | Turn an execution view into a model request, from ordered, budgeted sources | Phase 3 adds memory and retrieval as sources |
| `ToolRegistry` | Register, list and look up tools | Phase 4 adds MCP and integrations |
| `Tool` (executor side) | `ToolSpec` + `call(ctx, args)` | Each tool is independent; the engine validates and executes uniformly (`ToolExecutor` is a concrete helper, not a trait) |
| `PolicyEngine` | Decide Allow / Deny / RequireApproval for a call, and check limits | Rules will come from users and organisations later. *The brief's "PermissionEngine" is the grant check inside it: separating them would add a contract with no second responsibility* |
| `EventPublisher` | Publish a committed event to subscribers | The in-process bus today; a persisted fan-out or remote stream later |
| `ExecutionRepository` | Persist executions, events, checkpoints, tool calls, approvals, leases, idempotency keys | In-memory for tests, SQLite now, others later; shared contract tests |
| `ExecutionScheduler` | Queue executions and hand them to workers with a lease | Local tokio scheduler now; a distributed queue later |
| `ResultValidator` | Accept or reject a final answer, with a reason | Quality evaluation grows in later phases |
| `Clock` | Current time | Deterministic tests of timeouts and leases |

Not traits (yet, on purpose): the loop, the retry policy and the redaction filter. They have one implementation and no
second consumer.

## Persistence and recovery

SQLite through `ExecutionRepository`. One transaction per state change writes: the execution row (with `version`
check), the new events, and a checkpoint when the step defines one. A checkpoint holds the transcript, iteration, pending
tool calls, usage and the next action. `Engine::recover()` runs at start-up:

| Found state | Action |
|---|---|
| `Queued`, `Running`, `WaitingForModel` | Re-queue; the loop resumes from the last checkpoint (the model call is repeated; it has no side effect) |
| `WaitingForTool`, call recorded as started without a result | Idempotent tool → run again. Otherwise → `WaitingForApproval` with the reason "outcome unknown" so a person decides |
| `WaitingForApproval`, `Paused` | Left as they are |
| Expired leases | Released |

**One worker at a time.** An engine drives an execution with one worker at a time; a second worker that picks the same execution up (a run answered at once, as it stopped for a person) waits and tries again, so the first one's clean-up cannot release the lease the second holds. Recovery lets go of the lease it held while taking a run over **before** it queues the run, for the same reason.

**A lease is checked when it matters.** A worker renews the lease of its run while it works. Every commit a run makes names the engine that makes it, and the repository refuses it unless that engine still holds the lease, so an engine that lost it cannot mark a tool as started or write anything else. When the renewal finds that another engine holds the lease, or fails for a whole lease, the run is told to stop and writes nothing more: it does not end as cancelled, because the engine that holds the lease carries on from the last checkpoint.
## Security model

See [ADR-0006](adr/0006-permissions-approvals.md) and `SECURITY.md`. In short: deny by default, policy checked when a
tool runs, approvals bound to the exact call, tool output treated as untrusted data, bounded everything, secrets
redacted from events, logs and traces, built-in file tools confined to a workspace root.

## Observability

Every step emits an event and a `tracing` span named after the OpenTelemetry GenAI conventions (`invoke_agent`, `chat`,
`execute_tool`; attributes such as `gen_ai.tool.name` and `gen_ai.tool.call.id`). `ExecutionSummary` reports model,
iterations, tool calls, per-step durations, usage and the result. A `Secret` type and a key-based redaction filter keep
credentials out of everything that is logged or stored.

The spans can be sent to an OpenTelemetry collector you run (**Settings › Advanced › Telemetry**, or `ranzip settings set telemetry.endpoint …`): off by default, `https` or a collector on this computer only, spans of the runtime only, with the model, token counts, cost, tool names and outcomes and never a prompt, an answer or an argument; see [ADR-0046](adr/0046-opentelemetry-export.md).

## Cross-platform rules

One code base. Crates other than the desktop shell have no platform code and run their tests on macOS, Windows and Linux
in CI. The data folder comes from one function (`data_dir()`), overridable with `RANZIP_HOME`. File tools use
`std::path` and are tested with Windows-style inputs. Anything that will need a platform feature later (keychain,
sandbox) goes behind a trait in its own module.

## Providers (ranzip-providers)

The runtime sees one `ModelGateway`. Behind it a **router** resolves `provider/model`, aliases and routes, filters and orders
candidates, falls back, and records which model answered. One adapter per API family (Anthropic, OpenAI Responses,
Chat Completions, Ollama, Gemini) sits on a shared HTTP client (HTTPS, size and idle limits, no redirects, secret headers)
and streaming parsers. A catalogue knows windows, capabilities and prices; a secret store reads keys when a call is made.
See [providers](providers.md) and ADR-0009 to ADR-0012.

### Connections (ranzip-connect)

`ranzip-connect` sits above the providers and owns **getting connected** ([connections](connections.md)). It keeps the accounts of
each provider (a table, never a secret), hands the adapters a `SecretStore` that finds the right credential (**a saved account beats
the environment**) and exchanges what some methods hold for short-lived tokens: a service principal of Entra ID, an AWS profile, single
sign-on or web identity, a Google service account, a command that prints a key. It also holds the **catalogue of services** (pinned
by size and SHA-256, updated only on request), the detection of local servers, the approval of a command or a program by the hash of
what runs, and the one flow that connects to a service from end to end, used by the command line and the app alike. The adapters
added for it are in `ranzip-providers`: Azure, Amazon Bedrock (AWS Signature Version 4 and the event-stream framing, written here
and tested against independent vectors), Vertex AI, LM Studio, vLLM and the Claude Code program. See ADR-0073 to ADR-0080.

## Memory (ranzip-memory)

Memory plugs in through the `ContextSource` seam and the tool registry, and nothing in the runtime knows about it. The
`ranzip-memory` crate holds retrieval (keyword, vector, fusion and the relevance gate), the recall that is frozen per
execution, the four context sources, the memory tools, the recorder of past work and the folder indexer; `MemoryStack` is the one
wiring both the CLI and the desktop use. The store is behind a `MemoryStore` trait in `ranzip-core`, implemented on SQLite in
`ranzip-store`, and embeddings are one more method on `ModelGateway`, so any provider can supply them. Token counts are
calibrated from real usage in the runtime. See [memory](memory.md), [knowledge](knowledge.md) and ADR-0013 to ADR-0017.

## Integrations (ranzip-mcp, ranzip-integrations, ranzip-oauth, ranzip-net, ranzip-sandbox, ranzip-hub)

Everything that reaches outside plugs in through the same `Tool` contract and a registry that can change while Ranzip runs
(`unregister`, `replace`, a `generation` counter). A tool carries its **source** (built in, memory, an MCP server, an
integration, the sandbox) and may describe a call in a sentence for approval cards. An execution **pins** the definition
and hash of every tool it was offered when it starts, so a server changing a tool cannot change a run in progress.

- **`ranzip-mcp`** is the MCP client (both protocol eras, stdio and Streamable HTTP, OAuth) with the manager that supervises
  servers, pins their tool definitions and registers approved tools; it is also the MCP server behind `ranzip mcp serve`.
- **`ranzip-integrations`** holds the native tools and the SSRF-guarded HTTP client they share.
- **`ranzip-net`** is the network guard both of them use: which addresses a request that came from a model, a file or a server may
  reach, and how to connect to the address that was checked, so a second DNS answer cannot redirect it. It also holds the **pinned
  download** (a file accepted only with its size and SHA-256) that the Python runtime, the OCR models and skill packages use.
- **`ranzip-oauth`** is what every sign-in shares: PKCE, the loopback answer, token calls under those address rules, and
  tokens kept in the keychain and renewed one at a time. MCP and the native integrations build their flows on it.
- **`ranzip-sandbox`** runs JavaScript and Python in WebAssembly.
- **`ranzip-hub`** assembles them once (store, keychain, registry, manager, sandbox) and turns flags such as `--allow-repo` into
  grants; the CLI and the desktop app both use it.

Servers, tool pins and connections are in SQLite (schema 3); secrets only in the keychain. See [MCP](mcp.md),
[integrations](integrations.md), [sandbox](sandbox.md) and ADR-0018 to ADR-0023.

## Agents (ranzip-agents)

An agent is data (a slug and immutable versions of a definition), so the runtime knows nothing about agents beyond a **binding** recorded on the execution
(agent, version, hash, pinned skills, allowed models) and handed to tools. The `ranzip-agents` crate holds the **AgentRunner** (how a version and a request
become a `NewExecution`, with grants, limits and memory that can only narrow), the agent file format and its strict YAML subset, the skill library, importer
and tools, the evaluator, and the embedded starter agents; `ranzip-hub` wires it to the stores and the registry, and the CLI, the desktop and `ranzip mcp serve`
call only the hub. The model allow-list lives in the router (`Router::plan` drops candidates outside it) with a runtime check behind it; live text flows from the
provider adapters through a `TextSink` to a `LiveBus` and `ExecutionEngine::live()`, and is never persisted. See [agents](agents.md), [skills](skills.md),
[evals](evals.md) and ADR-0024 to ADR-0028.

## Orchestration

Delegation lives in three places. `ranzip-core` holds the pieces with no I/O: the state and triggers, the `DelegationPlanner` port, the request and result types, the `agent:` access family, and
`Team`. `ranzip-runtime` holds the mechanism: intercepting the call, suspending without a worker, waking the parent when its children settle (`reconcile_children`, also run by recovery),
cascading cancel, the depth and descendant guards, and `tree` and `pending_in_tree` for approvals. `ranzip-agents` holds the policy (`AgentPlanner`): who may be asked, grants intersected with the
parent's, the budget split, the `<available_agents>` index and the starter team. `ranzip-hub` registers the tool and wires the planner. See [orchestration](orchestration.md), [teams](teams.md) and ADR-0029 to ADR-0031.

## Workflows (ranzip-workflows)

A workflow is a versioned DAG in `ranzip-core` (`workflow.rs`) and `ranzip-store` (schema 6). `ranzip-workflows` runs it as a client of `ExecutionEngine`: `WorkflowEngine` advances a run one
settled step at a time (agents and teams become ordinary executions through the hub; waits for people and timers are records), and `WorkflowHost` fires schedules, starts workflows for
events, and serves webhooks. It runs in the desktop app or under `ranzip serve`. What it cannot depend on it is given: `RunRestrictor`
(the workforce narrows the runs of its workers) and `TaskDesk` (projects make tasks and report what happened to them). A step may start
another workflow, counted in the same chain. See [workflows](workflows.md).

## Projects (ranzip-projects)

Projects, lanes and tasks are records in `ranzip-core` (`project.rs`) and `ranzip-store` (schemas 7 and 21). `ranzip-projects` holds the rules in `ProjectService`: it starts an agent's or a team's task as an
ordinary execution through the hub, reads the run to send the task to Review or mark it failed, holds a run back while a dependency is open, and keeps the history. `reconcile` does that on every
read and on the workflow host's beat (a `Ticker`), so the command line works with no host and the app or `ranzip serve` keeps tasks moving. The `tasks.*` and `task.*` tools are registered with
the native tools. See [projects](projects.md) and ADR-0036 and ADR-0037.

## Workforce (ranzip-workforce)

Workers, departments, settings, weekly plans and reports and the organisation's history are records in `ranzip-core` (`org.rs`) and `ranzip-store` (schema 8). `ranzip-workforce` holds the rules in
`WorkforceService`: it computes the figures from projects, executions and evaluations, shapes the runs a worker starts (it implements `ranzip_projects::RunShaper`, which `ProjectService` asks before
starting a task's or a manager's run, and `ranzip_workflows::RunRestrictor` for workflows), for agents and for teams hired as workers,
imports and exports the org chart, and starts a manager's plan and report. The level itself is applied by the policy engine: `AgentBinding.autonomy` is frozen into the run, and
`DefaultPolicy` answers `Allow`, `AllowUnattended` or `Suggest` besides `Deny` and `RequireApproval`. A `WorkforceTicker` on the host's beat reads finished plans and reports, runs due schedules and
records budget notices. `WorkforceAllocator` (`allocator.rs`) gathers the policy, the worker behind an agent, the models the router can use and the
ledger's record, and hands them to the pure rule in `ranzip-core`; `reports.rs` reads the ledger for the usage, quality, savings and estimate reports.
See [workforce](workforce.md), [allocation](allocation.md) and ADR-0038, ADR-0039 and ADR-0097.

## The assistant (ranzip-assistant)

`ranzip-core` holds the plan model (`plan.rs`): the closed enum `Operation`, `Plan` and its steps, the canonical hash, the limits, the table of
sensitivity (`sensitivity`) and the rules of approval (`Plan::decide`, `decide_step`), with the `PlanStore` trait that `ranzip-store` implements
(schema 26). `ranzip-assistant` holds what depends on the services: the **catalogue** of what Ranzip can do, the **read tools** (`Platform`, one
tool per question, bounded and wrapping untrusted text), **`plan.propose`** and its validation, the **executor** that applies an approved plan
through `Hub`, `WorkflowService`, `ProjectService`, `WorkforceService` and the engine, and the built-in **assistant** (its instructions, fixed tools
and grants, and the run of one answer in a conversation). The command line, the MCP server and the desktop shell are thin over it. See
[the assistant](assistant.md), [ADR-0090](adr/0090-the-assistant-and-its-plans.md) and [ADR-0091](adr/0091-the-capability-catalogue.md).

## Work (ranzip-work)

`ranzip-core` holds the model (`work.rs`: `Work`, rounds, decisions, activities, the deliverable and the transitions; `envelope.rs`) and the `WorkStore` trait that `ranzip-store` implements (schema 27:
`works`, `work_events`). `ranzip-work` is the service: the built-in coordinator and its reserved tools (`work.progress|ask|deliver|lesson|organise`), the rule that decides what comes after a round (`next_step`),
the ticker that keeps rounds moving in the workflow host, and the lessons that wait in memory. It uses `ranzip-tools` (`copy`: the isolated clone, checkpoints, the patch and the delivery),
`ranzip-sandbox` (`exec.run`, `exec.fetch` and the confinement, moved here from `ranzip-mcp`), `ranzip-integrations` (`web.search`, `web.read`) and the policy of `ranzip-runtime` (the envelope's step).
The outbox (`outbox.rs` of `ranzip-core`, the `outbox` table of `ranzip-store`, `ranzip-work::outbox`) keeps what would leave the computer until a person releases it, the `Allowance` (`allowance.rs`) is the ceiling an envelope is held to, `access_request.rs` is how an agent above answers a
request from below, and `preflight.rs` checks what a work needs before it starts ([ADR-0103](adr/0103-permissions-without-interruption.md)).
See [work](work.md) and ADRs [0092](adr/0092-work-and-its-rounds.md) to [0095](adr/0095-looking-things-up-on-the-web.md).

## Allocation and the ledger (ranzip-core, ranzip-agents, ranzip-store)

The rules are pure functions in `ranzip-core`: `allocation.rs` (ranks, model classes, the policy, activity profiles), `allocate.rs` (the choice of a
model and the decision whether a failed task is tried again; the caller gathers the facts, so every rule is a table in the tests), `structure.rs`
(the arrangement of a piece of work and its balance) and `ledger.rs` (the types the reports read). `ranzip-agents` asks for the choice when it plans a
delegated child, and keeps it inside the lists of the agent and of the run above it (`delegation.rs`). The engine's `reconcile_children` and `escalate`
start a stronger attempt of a failed child through the same planner, under a key of its own, so a restart adopts it.

`ranzip-store` writes the ledger (`ledger.rs`, tables `model_usage` and `assignments`, schema 28): the rows are projected from the events inside the
transaction that commits them, so a run and its figures never disagree. Reads go through the `LedgerStore` trait. See [allocation](allocation.md),
[persistence](persistence.md#the-usage-ledger-schema-28) and ADRs [0097](adr/0097-ranks-classes-and-structures.md) to [0099](adr/0099-the-usage-ledger-and-quality.md).

## Quality tooling (ranzip-bench, fuzz, ranzip-sim)

Not part of the product, but part of how it is kept honest ([testing](testing.md), ADR-0042):

- **`ranzip-sim`** simulates models: scripted turns, streams that are cut, typed failures (`Failure::Kind`), malformed output, and seeded random faults (`Faulty`). The runtime's own tests use it for every model failure they cover.
- **`FaultyRepository`** (in `ranzip-runtime::testing`) wraps any repository and fails the Nth call of a method, before or after the write, so a crash in the middle of a commit can be replayed.
- **`ranzip-bench`** builds the scale data set (10,000 executions, about a million events, 200 agents, 5,000 facts, 50,000 pieces of documents) through the real stores and times the paths a person waits on, against `limits.json`.
- **`fuzz/`** is its own workspace with 14 targets for every parser and for the text that wraps untrusted data, with a committed corpus.
- **Error reasons.** A typed error is also a `Reason`: a stable code and the values of its sentence (`ranzip_core::Coded`). The command line prints the English; the desktop app sends `{code, args, message}` and the interface writes the sentence from its catalogue (ADR-0040).

## What comes next

| Phase | Plugs into |
|---|---|
| 33 Command Center | The full interface over events and queries: dashboards, logs, reports, settings and permissions |
| 34 Marketplace | Packaging of agents, skills and workflows |

Phases 1 to 26 are shipped, and Phases 27 to 32 test and stabilise them; each is a section of the [roadmap](roadmap.md).
