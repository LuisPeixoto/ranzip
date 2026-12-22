# Persistence and recovery

State is saved after every step, so a stopped execution does not have to start again ([ADR-0004](adr/0004-sqlite-persistence.md)).

## Where the data lives

| Platform | Default folder |
|---|---|
| macOS | `~/Library/Application Support/ranzip` |
| Windows | `%APPDATA%\ranzip` |
| Linux | `~/.local/share/ranzip` |

Set `RANZIP_HOME` (or `--home`) to use another folder. Tests, demos and screenshots always do, so they never touch real data.
`ranzip data-dir` prints the folder in use.

| File | Holds |
|---|---|
| `ranzip.sqlite` (+ `-wal`, `-shm`) | Executions, events, checkpoints, tool calls, approvals, leases |
| `notes.json` | The built-in notebook (demo tool). Superseded by memory ([memory](memory.md)), kept for compatibility |
| `ranzip.lock` | The lock that keeps two Ranzip programs from using the folder at once |

## The database

SQLite through the `ExecutionRepository` trait, in WAL mode so a reader (the CLI looking around) works while the engine
writes. The schema is numbered (`PRAGMA user_version`); a database written by a *newer* Ranzip is refused rather than
risked.

| Table | Holds |
|---|---|
| `executions` | The execution as JSON, plus the columns queried (tenant, state, version, idempotency key) |
| `events` | The event log, with a global `seq` |
| `checkpoints` | The latest resumable state of each execution |
| `tool_calls` | One record per call: arguments, hash, status, result, attempts, whether it may be repeated |
| `approvals` | Requests and decisions |
| `leases` | Which worker is working on which execution |

**One transaction per change.** `ExecutionRepository::commit` writes the execution, its events, the checkpoint, and the
tool call and approval records together. Each commit names the version it read; if the stored version differs, it fails
with a conflict and changes nothing. That is what prevents two workers (or the UI and a worker) from overwriting each
other.

### Memory tables (schema 2)

| Table | Holds |
|---|---|
| `memory_items` (+ `memory_fts`) | Facts and preferences: scope, kind, subject, content, who proposed and who approved, dates, expiry |
| `knowledge_roots`, `knowledge_documents`, `knowledge_chunks` (+ `chunks_fts`) | Indexed folders, their files with a hash and a status, and the pieces |
| `operations` (+ `operations_fts`) | The record of every finished run |
| `vectors` | One L2-normalised vector per (model, text hash), so unchanged text is never embedded twice |
| `context_snapshots`, `snapshot_items` | What each run was given, frozen ([ADR-0015](adr/0015-frozen-recall-snapshot.md)) |
| `token_calibration`, `memory_settings` | The learned token factor per model; the embeddings model |

### Integration tables (schema 3)

| Table | Holds |
|---|---|
| `mcp_servers` | The servers a person added: name, transport (command, arguments, variable **names**, folder; or address and sign-in kind), whether it is on, the protocol era found |
| `mcp_tool_pins` | For each tool of a server: what it listed last, the definition and hash a person approved, its status (new, pinned, changed, disabled), whether it asks, who approved it and when |
| `connections` | Name, kind, settings that are not secret, whether a secret is kept, the last test |

No table holds a secret. They live in the system keychain under names such as `mcp.<id>.env.<variable>`, `mcp.<id>.token`,
`mcp.<id>.oauth` and `mcp.<id>.access` (OAuth), and `conn.<id>`; removing a server or connection removes its entries.
Opening a 0.3 database upgrades it in one transaction.

### Agent tables (schema 4)

| Table | Holds |
|---|---|
| `agents` | One row per agent: its id, slug, newest version, whether it is archived |
| `agent_versions` | Every version, never edited: the definition (JSON), its SHA-256, a note, the time |
| `skills`, `skill_versions` | What was imported: name, description, the files with sizes and hashes, license, source, and which version is current. The files themselves are in `<data>/skills/<sha256>/` |
| `eval_cases` | An agent's cases |
| `eval_runs` | One row per evaluation run, with its results |

`executions` gains an `agent` column (the agent, version and hash a run was made by) with an index, so the run list can be filtered by agent. Opening a
0.4 database upgrades it in one transaction; a 0.4 program refuses a schema-4 database instead of guessing. The agent scope of memory needs no table:
it is a scope value in the existing memory tables. Live text (the words of an answer while it is written) is never stored.

### Orchestration (schema 5)

| Change | Holds |
|---|---|
| `executions.parent`, `executions.root` | The run that asked and the run at the top of the tree, with indexes, so children, whole trees and root-only lists are queries. Filled for existing rows from the stored document |
| `teams` | One row per team: slug, name, description, avatar, lead, members and the time. A plain record, not versioned |

A call to `agents.delegate` is stored with the status `delegated` and, once the children finish, their results. Opening a 0.5 database upgrades it in one transaction; a 0.5
program refuses a schema-5 database instead of guessing.

**Recovery** also looks at `waiting_for_children`: a parent whose children are all finished is settled and queued; otherwise it is left waiting and each child recovers by itself.
A call is delegated at most once (the children's idempotency keys), so a restart never doubles the work.

### Workforce (schema 8)

| Table | What it holds |
|---|---|
| `org_settings` | One record per tenant: the weekly budget, the level new workers start at, the departments and when notices were last read |
| `workers` | One row per worker, keyed by its agent, with a `revision` for optimistic writes and the record (role, department, who it reports to, level, budget, time for a task, what always asks, schedule) |
| `org_reports` | The plans and reports a manager wrote, with their week, run and answer |
| `org_events` | The history of the organisation, numbered per tenant, with the worker it concerns |

Opening a schema-7 database upgrades it in one transaction; a 0.8 program refuses a schema-8 database. Spend is not stored: it is read from the cost of the runs.

### Settings (schema 13)

`app_settings` holds one record per tenant, written whole: whether long conversations are summarised, how long finished runs are kept and what retention does to them, the address of a telemetry collector, and whether scanned pages are read. A setting missing from a record reads with its default, so adding one needs no migration. Nothing in it is a secret (the headers a collector may need go to the system keychain). Both programs read it through the same store; the desktop app also keeps the current value in memory, so a change takes effect at once. Opening a schema-12 database adds the table, empty; a 0.10 program refuses a schema-13 database.

### The sandbox of a local server (schema 17)

`mcp_servers` has a `sandbox` column (JSON: mode, network, folders), empty for remote servers and for local ones added before, which
run as before until a person chooses. Every new local server gets one when it is added. The version bump also keeps an older Ranzip,
which would not read the column, from opening data whose servers are meant to be confined: a 0.11 program refuses a schema-17 database.

### Watched folders (schema 16)

`knowledge_roots` gains `watch` (0 or 1): the folder is kept up to date while the app runs ([ADR-0048](adr/0048-watching-folders-and-reading-scans.md)). Folders that were there before are 0. Opening a schema-15 database adds it; a 0.10 program refuses a schema-16 database.

### Scans and the OCR models (no schema change)

A document read from the pictures of its pages has the kind `pdf-ocr` in `knowledge_documents.kind`, and a scan that is left out has the status `skipped` with a reason that starts *it is a scan* (nothing could read it) or *the scan* (reading it failed); the screens count both from those two facts, so nothing was added to the schema.
The two OCR models are files in `models/ocr/` next to the database ([ADR-0048](adr/0048-watching-folders-and-reading-scans.md)): they are used only when their size and SHA-256 are the ones fixed in the program, and deleting the folder loses nothing (turn *Reading scans* off and on to fetch them again).

### The vector index (schema 15)

`vector_generation` is a one-row counter that triggers raise whenever a piece of a document or a vector is added or removed. The index of document vectors ([ADR-0047](adr/0047-index-of-document-vectors.md)) is a cache in
`index/` next to the database, one file per tenant and model, made again whenever it was made at another number or is damaged; deleting the folder loses nothing. Opening a schema-14 database adds the counter; a 0.10 program refuses a schema-15 database.

### Past work belongs to its agent (schema 11)

`operations` gains an `agent` column: the agent whose memory the record belongs to, set when the run was an agent's with memory of its own and empty otherwise ([memory](memory.md#agent-memory)). Opening a schema-10 database fills it for the records already stored from the run each came from, by the same rule; a 0.10 program refuses a schema-11 database.

### Skill approvals (schema 20)

`skill_approvals` records which version of a skill a person approved the packages of, and by whom. The package files are kept in
`packages/` next to the database, named by their SHA-256 ([skills](skills.md#packages)); `ranzip skill gc` removes the ones no skill
needs. Opening a schema-19 database adds the table; a 0.13 program refuses a schema-20 database.

### Connections to model providers (schema 22)

Migration 22 adds `provider_accounts` (a provider, a label, how it signs in and what that needs besides a secret; **never a secret**, one
active account per provider and one label per provider), `provider_models_cache` (the last good list of a local server, for while it is off)
and `approved_commands` (the SHA-256 of the exact arguments of a command or of the path of a program that a person approved). See
[ADR-0073](adr/0073-accounts-of-model-providers.md). A test upgrades a schema-21 database.

### Agents under your control (schema 23)

`executions` gains `erased` (0 or 1): a run a person deleted keeps a row with its date, its agent, its usage and its cost and
none of its content, so spend and budgets stay as they were; lists leave it out. `avatar_images` holds the pictures of agents
and teams, by hash. `conversation_titles` holds the name a person gave a conversation. `memory_links` says which memories are
related, `memory_changes` when each was learned, reinforced or corrected and by which run, and `learning_runs` what each
learning pass did and what it cost. Opening a schema-22 database upgrades it in one transaction; a 0.15 program refuses a
schema-23 database.

### Deleted workflow runs (schema 24)

`workflow_runs` gains `erased` (0 or 1): a run of a workflow a person deleted keeps a row with its times, its state, what each
step cost and the identity of the event that started it, and none of what it held. The budget of a period still counts it, and
its trigger does not start it a second time; lists leave it out. Opening a schema-23 database upgrades it; a program older than
0.16 refuses the database.

### Nothing deleted stays in free space (schema 25)

Every connection to the database now overwrites what it frees. Before this, the one that writes runs did not, so earlier copies
of a run could stay in the file's free space after the run was deleted. Opening a database from an earlier version therefore
rewrites the file once (`VACUUM`), builds the two search indexes that point at rows by number again, and truncates the log. It
needs free room of about the size of the file, and no other program holding it; when that is not so, the task stays and the next
start tries again. A program older than 0.16 refuses the database. A test upgrades a schema-24 database.

### Plans of the assistant (schema 26)

| Table | Holds |
|---|---|
| `plans` | One row per plan the [assistant](assistant.md) proposed: its id, tenant, conversation, the run that proposed it, status, when, a `revision` for optimistic writes and the whole plan as JSON (steps, their answers, hash, results) |

Three indexes serve the lists by time, by conversation and by the run. A plan holds text from the conversation it came from, so it goes with
it: deleting a conversation or the run that proposed a plan [deletes the plan too](#deleting-runs), and a plan that looks like it holds a secret
is not stored. A tenant keeps at most 2,000 plans: past that the oldest plan that is over is dropped, and with 2,000 open a new one is refused.
A write goes through only for the revision it read, so a plan stopped in one place is not overwritten by another. Opening a schema-25 database
upgrades it in one transaction, a test does it from the committed `schema25.sql`, and a program older than 0.18 refuses the database, because it
would delete a run and leave its plans behind.

### Work (schema 27)

| Table | Holds |
|---|---|
| `works` | One row per piece of work: its id, tenant, the conversation it came from, status, when it was made, a `revision` for optimistic writes and the whole work as JSON |
| `work_events` | The journal of a work, in order: its sequence, time, kind and text. Only ever added to |

A piece of work outlives the conversation that started it. Opening a schema-26 database upgrades it in one transaction, and a program older than 0.19
refuses the database, because it would not know to wait for a round.

### Images (schema 31)

| Table | Holds |
|---|---|
| `images` | The pictures messages and attachments refer to, by tenant and SHA-256: media type, size and the bytes. A message keeps only the reference ([ADR-0107](adr/0107-images-in-messages.md)) |

A work now also keeps its proofs, the criteria a person accepted by name and the reviews of what it built, inside the work's JSON
([verified quality](verification.md)); a record written before has none. A program older than 0.25 refuses the database.

### Requirements and screens (schema 30)

No table changes. A work may now be in a stage before its build (`requirements`, `screens`, `awaiting_approval`), with the summary of its interview, the
envelope proposed for the build, the review that Start is bound to and the changes the person asked for, all inside the work's JSON
([requirements and screens](requirements-and-screens.md)). A work written before has none of them and reads as `building`. A program older than 0.24
refuses the database, because it would run a work in design as an ordinary one. The link between a work and a project's tasks moves to schema 32.

### The outbox (schema 29)

| Table | Holds |
|---|---|
| `outbox` | One row for each call of a work that would leave the computer and was kept: the work, the run and call that asked (unique together), the agent, the tool, the exact arguments, their hash, a one-line preview, its state (`pending`, `releasing`, `sent`, `failed`, `discarded`), who decided and when, and what the tool answered (cut to 2000 characters) |

At most 200 items and 64 KB of arguments for each work. A state changes only in one conditional step, so an item is sent once; one found in `releasing` after a crash may have gone out and is never sent again by itself. Deleting a work deletes its items.
A program older than 0.23 refuses the database.

### The usage ledger (schema 28)

| Table | Holds |
|---|---|
| `model_usage` | One row for each model response: the run and its sequence, the root of its tree, the agent, team, project, work and activity it belonged to, the model and provider that answered, its class, tokens, cost and time |
| `assignments` | One row for each delegated task: its root, parent, agent, team, kind, complexity, risk, class, model, attempt, outcome, the kind of failure, where it was escalated from, cost and times |

Both hold numbers and ids, never text. The rows are written in the same transaction as the events they come from, and a response is counted once.
Erasing a run takes away what says what the run was part of (its work, project, activity and kind) and keeps its numbers, so spend and budgets
do not move; deleting a run entirely, by retention, deletes its rows. When the database is opened by 0.21, the rows of runs that already exist are
made from their events and marked approximate: a run whose events were removed before the upgrade has none. A program older than 0.21 refuses the
database, because it would delete a run and leave its rows behind. See [allocation](allocation.md#costs-and-reports).

### Records an older program cannot read (schema 21)

No table changes. Projects may now have their own lanes, tasks the run that made them, and workflows period budgets and steps that make
tasks or run workflows. A 0.13 program would fail on those records, so it refuses a schema-21 database instead.

### Past work is written again (schema 12)

Opening a schema-11 database empties `operations`; the program writes a record again for every finished run when it starts, so the records made before 0.11, which kept argument values that redaction now replaces, are made with the current rules. Nothing else is touched, and a record is made from its run, so none is lost; a run that was deleted had no record to write. A 0.10 program refuses a schema-12 database.

### List indexes (schema 10)

The run list is shown newest first, and each filter now has an index that ends in that order: the agent's, the conversation's and the state's, each with the tie-break, so a filter reads only the rows it shows instead of reading and sorting every match. Opening a
schema-9 database builds them in one transaction (the larger the history, the longer: a database of 10,000 runs takes well under a second); a 0.9 program refuses a schema-10 database.

### Webhook deliveries (schema 9)

`workflow_deliveries` holds the id each sender gave a delivery, per tenant and workflow, with the time it arrived. An id is remembered for 24 hours and at most the newest 10,000 of
a workflow are kept, so a repeat is recognised and the table cannot grow without bound ([workflows](workflows.md#webhooks)). Opening a schema-8 database upgrades it in one
transaction; a 0.9 program refuses a schema-9 database.

### Tasks that mirror a work (schema 32)

A task's record may hold the work and task it mirrors (`work`), and a work's record holds its architects, the plan of its build, the plan
before the last change and a change that waits ([architects and the plan](planning.md)). The tables do not change: the version keeps an older
Ranzip, which would not read the link, from opening them. Opening a schema-31 database upgrades it in one transaction.

### Projects (schema 7)

| Table | What it holds |
|---|---|
| `projects` | One row per project: key, whether it is archived, the counter that numbers its tasks (never goes down, so keys are not reused) and the record (`doc`) |
| `tasks` | One row per task: key, lane, place in the lane, a `revision` for optimistic writes and the record (its runs, deliverables, links and dependencies) |
| `project_events` | The history of a project, numbered from 1, with the task it concerns |

Writes begin immediate transactions, so two programs writing at once wait for each other instead of failing. Opening a schema-6 database upgrades it in one transaction; a 0.7 program refuses a
schema-7 database. Deleting a project removes its tasks and history.

### Workflows (schema 6)

| Table | Holds |
|---|---|
| `workflows` | One row per workflow: slug, whether it is on, the newest published version and the draft (`doc`) |
| `workflow_versions` | Published versions: number, hash, note, and the definition with the confirmations given for unattended actions. Never changed after they are written |
| `workflow_runs` | One row per run: state, start time, a `revision` for optimistic writes, and the whole record (the frozen definition, what started it, every step) |
| `workflow_waits` | The people and timers a run is stopped for: status, due time, and what the person was shown with its fingerprint |
| `workflow_triggers` | When each schedule fires next, when it last fired, and the fires missed while nothing was running |
| `workflow_meta` | Small values the host keeps, such as how far it has read the events |

Opening a schema-5 database upgrades it in one transaction; a 0.6 program refuses a schema-6 database instead of guessing. Deleting a workflow removes its versions,
triggers and runs; what the runs cost stays ([deleted workflow runs](#deleted-workflow-runs-schema-24)).

Each search index is its own FTS5 table, kept in step by triggers. Opening a 0.2 database upgrades it in one transaction. Deleting a
memory or a folder removes its rows, search entries and vectors, scrubs the snapshots and overwrites the freed pages
(`secure_delete`).

## What a checkpoint holds

The conversation so far (assistant messages and tool results) and the tool calls from the last answer that are still
pending. To continue, the loop only needs to ask: *is a call pending? run it. Otherwise ask the model.*

## Recovery

`recover()` runs when a program starts (the CLI's `ranzip recover` and the desktop app do it for you).

| Found | What happens |
|---|---|
| `queued` | Put in the queue again |
| `running`, `waiting_for_model` | Re-queued; continues from the last checkpoint. The model call is repeated (it has no side effect) |
| `waiting_for_tool`, call is **idempotent** | Re-queued; the tool runs again |
| `waiting_for_tool`, call is **not** idempotent | **A person decides.** It becomes `waiting_for_approval` with the reason *"…it is not known whether it finished"*. Approve to run it again; refuse to skip it |
| `waiting_for_approval`, `paused` | Left as they are |
| `waiting_for_children` | If every child is finished, the results are written and the parent is queued. Otherwise left waiting |

A tool that finished before the crash is **not** run again: its result is in the checkpoint.

## When storage fails

A failure of the storage (a full disk, a dropped connection, a process that dies at the wrong moment) leaves a state a restart continues from: every change is one atomic commit, so
a run is either at the step before the change or after it. This is tested by breaking each commit of a run in turn, before and after it is written, and recovering with a new engine over
what is stored: the run always completes, and a tool that cannot be repeated safely (not read-only, not idempotent) runs a second time only after a person is asked and says yes. A full
disk is made with SQLite's own size limit; the error says what to do ("The disk is full, so Ranzip could not save…") and the data is intact when there is room again. A real `kill -9` of the
command line during a model call is tested too. Several connections writing at once (the engine and the other stores share the file) lose no update and number every event once.

## Leases, duplicates and idempotency

- **Leases.** A worker takes a lease (with a time limit and a heartbeat) before working on an execution. Another worker
  or process cannot take it. `recover()` skips executions whose lease a live engine holds.
- **Sole owner.** The CLI and the desktop app lock the data folder, so they know no other process is using it. They run
  recovery with `sole_owner`, which drops leases a crashed process left behind and takes over at once. Without it,
  recovery waits for those leases to expire.
- **Create is idempotent.** Sending the same `idempotency_key` for the same tenant returns the same execution and stores
  nothing new (`ranzip run … --idempotency-key invoice-42`).
- **Start is idempotent.** Starting an execution that already started changes nothing.
- **Approvals once.** An approval can be answered once.
- **Queues dedupe.** Asking for the same execution to run twice while it waits queues it once.

## Retention

Off until a number of days is set (**Settings › History › Keep runs**, or `ranzip settings set retention.days 90`). A finished run older than that, whose whole
tree has finished, is then **compacted** (the default) or **deleted** ([ADR-0044](adr/0044-retention-of-finished-runs.md)):

| | Compact | Delete |
|---|---|---|
| Events, checkpoints, tool calls, approvals, recall | Removed | Removed |
| The run: request, answer, usage, cost, times | **Kept**, marked `compacted` | Removed, unless a task, a workflow run, a report or an organisation event refers to it (then it is compacted) |
| The past work recorded from it | Kept | Removed |

Lists and spend figures do not change after a compaction. A pass runs ten minutes after the app or `ranzip serve` starts and then once a day, and on demand
(`ranzip retention show` says what a pass would do; `ranzip retention run` does it; the Settings card shows what is old enough as soon as you choose a period, and asks before it turns deleting on or shortens it). It handles 200 runs at a
time, so it never holds the database for long. Schema 14 adds the `compacted` flag; a 0.10 program refuses a schema-14 database.

The files a person attached to a run are stored with its request, as text with the name and the size ([ADR-0049](adr/0049-files-attached-to-a-run.md)). **Compacting** a run drops that text and keeps the name, the size and the fact that the file was given
(the preview counts those bytes); **deleting** the run removes everything. An older run has no attachments and is read as before: the field is absent from its stored request.

## Deleting runs

A person can delete any finished run: from **Runs** (one, several selected, or *Delete all finished*), from a run's page, or with
`ranzip delete` ([ADR-0086](adr/0086-deleting-what-a-person-chooses.md)). It is not the same as retention's *delete*, which removes rows by age.

| | |
|---|---|
| Removed | The request, instructions, attached files, answer and failure text; events, checkpoints, tool calls, approvals and recall; the record of past work; the tree's shared notes; the run's text inside what later runs recalled; and, when a conversation loses its last run, what was remembered for that conversation and its name |
| Kept | A row with the ids of the tree, the state, the times, the usage and cost, the agent or team and the model, so spend and budgets do not change. Deliverables a task took, and memories of an agent, a project or everything |
| Left whole, with the reason | A run that is still going (*Stop and delete* cancels it first), a sub-run, and a run that a running workflow, a task's run in progress or a report being written still needs |

**Conversations** are deleted the same way, one run at a time, from an agent's *Chat* tab or with `ranzip conversation delete`. A
person may also ask to forget what was remembered from those runs (the memories they approved while the agent worked), wherever it
applies.

The text leaves the database file too: freed pages are overwritten, the search indexes are optimised and the write-ahead log is
truncated. Copies elsewhere are out of reach: a backup of the data folder, what a model provider or a service received, and exported files.

## Backups

Copy the data folder while Ranzip is closed. SQLite files are ordinary files.

## Going back to an earlier version

An upgrade changes the database for good, and an older Ranzip refuses a newer one. So before the first step of an upgrade Ranzip copies the
database beside itself, as `ranzip.sqlite.schema-<N>.bak`, where `<N>` is the schema it had ([ADR-0115](adr/0115-a-copy-before-an-upgrade.md)).
The copy is checked and only its owner can read it. **If it cannot be made, nothing is upgraded** and Ranzip says why: free some space or fix
the permissions of the data folder. The two newest copies are kept.

To go back:

1. Close Ranzip, and `ranzip serve` if it runs.
2. Install the earlier version.
3. In the data folder, delete `ranzip.sqlite`, `ranzip.sqlite-wal` and `ranzip.sqlite-shm`, and rename the copy to `ranzip.sqlite`.

What was done after the upgrade is not in the copy. And what you delete after it, or what retention removes, **is** still in the copy: delete
the copies in **Settings › Your data**, or with `ranzip backups delete`, when you no longer need the way back.

## Limits

- One machine, one process at a time (enforced by the folder lock). A shared store for teams is a later backend behind
  the same trait.
- Secrets are never stored in the database: keys and tokens live in the system keychain, or in the environment variable you name
  ([providers](providers.md), [integrations](integrations.md)). Prompts, tool arguments and results **are** stored, as they are
  the record of what happened: treat the data folder as sensitive.
- Nothing is removed unless you set a retention: see [Retention](#retention) below.
