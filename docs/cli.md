# Command line reference

```
ranzip [--home DIR] [--tenant NAME] [--json] <command>
```

Arguments are checked before anything touches the data folder: a bad command line exits with code 2 and creates nothing.

## Global options

| Option | Meaning |
|---|---|
| `--home <DIR>` | The data folder. Also read from `RANZIP_HOME`. Default: the platform's application data folder |
| `--tenant <NAME>` | Whose work to use (letters, digits, `-`, `_`, `.`, `:`; up to 64). Default `local`. Other tenants cannot see it |
| `--json` | Machine-readable output. `run`, `approve`, `deny` and `resume` print one JSON event per line on stdout and end with `{"type":"result","execution":…}` |

Progress and messages go to **stderr**; the answer goes to **stdout**, so `ranzip run … | next-command` receives only the answer.

## Commands

### `ranzip run <PROMPT>`

Starts an activity and follows it until it finishes, needs you, or you press Ctrl-C.

| Option | Meaning |
|---|---|
| `--model <MODEL>` | `provider/model` (`anthropic/claude-opus-5-5`), `route:<name>`, an alias, `demo` or `script:<file>`. Default: the `default` alias, else Anthropic when it has a key, else `demo`. See [providers](providers.md#naming-a-model). A `script` is a JSON list of turns, for tests |
| `--local-only` | Use only providers on this computer. Nothing is sent to the cloud |
| `--instructions <TEXT>` | Standing instructions for the model |
| `--allow <TOOL>` | Let the run use a tool (an id, or a prefix ending in `*`). Repeat for more |
| `--allow-all-tools` | Let the run use every built-in tool. Tools that change things still ask first |
| `--allow 'mcp.<server>.*'` | Let the run use the tools of an MCP server (each tool still asks first; see [MCP](mcp.md)) |
| `--allow-http HOST`, `--allow-repo REPO[:write]`, `--allow-jira KEY[:write]`, `--allow-chat CHANNEL[:write]`, `--allow-db NAME[:write]`, `--allow-code LANGUAGE` | What the run may reach beyond its own tools: each gives the permission on the resource **and** the right to use the tools that reach it ([integrations](integrations.md)). Writes ask, unless the agent's permissions let them run |
| `--workspace <DIR>` | The folder file tools are confined to |
| `--allow-git BRANCH[:write]`, `--allow-git-push REMOTE/BRANCH` | The [git tools](tools.md#git) on the workspace's repository. Every push asks |
| `--allow-read <PATTERN>`, `--allow-write <PATTERN>` | Paths file tools may read or write, relative to the workspace (`*`, `docs/*`) |
| `--approve ask\|never\|yes\|no` | What to do when a call needs approval. `ask` prompts on the terminal; `never` leaves it waiting and exits; `yes` and `no` answer automatically (for demos and tests). Default: `ask` on a terminal, `never` otherwise. Only `ask` can answer what an MCP server asks while its tool runs ([MCP](mcp.md#what-a-server-may-ask-while-its-tool-runs)) |
| `--max-iterations N` (1–1000), `--max-tool-calls N`, `--max-seconds N` | Limits |
| `--conversation ID` | The conversation this run belongs to. Earlier runs of the same conversation are given to the model ([memory](memory.md)) |
| `--no-memory`, `--no-knowledge`, `--no-conversation` | Do not give this run facts and past work, indexed documents, or the earlier runs of the conversation |
| `--idempotency-key KEY` | Running again with the same key returns the same execution instead of making a new one |
| `--attach FILE` | Give the run a file to read: text, code, HTML, a PDF (a scan too, when [reading scans](knowledge.md#reading-scans) is on) or a picture (PNG, JPEG, WebP or GIF, up to 5 MB; a model that can read images sees it, the others are told it is there, [ADR-0107](adr/0107-images-in-messages.md)). Repeat for more, up to ten. The file is data, adds no permission, and is read before the run exists: a private name (`.env`, keys), a credentials folder, more than 1 MB of text (25 MB for a PDF, 5 MB for a picture), a picture that is not the picture its name says, or a file that cannot be read stops it with the file named ([ADR-0049](adr/0049-files-attached-to-a-run.md)) |

Ctrl-C **pauses** at the next step (continue with `ranzip resume`). A second Ctrl-C stops at once; continue later with `ranzip recover`.

**As an agent.** `--agent NAME` runs the prompt as an [agent](agents.md): it brings its instructions, skills, tools, access and memory.
The other flags only **narrow** it: an `--allow…` flag keeps what both the agent and the flag allow, `--max-…` flags take the smaller limit,
`--no-memory` and friends switch memory off. `--agent-version N` picks a version, `--input JSON` sends data with the prompt, and `--model`
must be one the agent may use. `--instructions` cannot be combined with it. The version is printed (`ranzip: calc v2`) and shown by `ranzip show`.

**As a team.** `--team NAME` runs the team's lead and lets it ask the members (not together with `--agent`). While the run waits for the agents it asked, `--approve ask` answers
their approvals in the same terminal, and the progress of each sub-run is printed under its agent with `↳`. Without `ask`, a run whose sub-run needs a person exits with code 3 and says
`ranzip approve ROOT`.

### `ranzip assistant <PROMPT> [--conversation ID] [--model M] [--local-only] [--attach FILE]`

Asks the built-in assistant. It reads your Ranzip (agents, teams, workflows, projects, tasks, workers, integrations,
runs and memory) and cannot change anything: what would change something comes back as a **plan**, printed after the
answer, that waits for you. The answer goes to standard output; progress and the plan go to standard error. With
`--json` each line is one value, and a proposed plan is a line of type `plan`. `--conversation` goes on with an earlier
question, to ask for changes to a plan, for example. The model is `--model`, else the `assistant.model` setting, else the
`default` alias. `--attach` and `--idempotency-key` work as for `run`.

### `ranzip plan list [--conversation ID] [--open]` and `ranzip plan show <ID>`

`list` shows plans, newest first. `show` prints everything a plan would do, to standard output: every field of every step, with a step that
points at another named by the number on the screen; the whole definition a ready-made agent or workflow brings, skills
included; the stored definition of a workflow a step publishes, turns on or runs; why a step asks again; and which steps
of a published workflow act without asking. Ranzip breaks the lines itself, writes out the characters that could draw on
the terminal, hide or reorder text, and counts long runs of blanks and of one repeated line instead of printing them (it
writes for a terminal of 80 columns or more). Both commands only read, so
they work while the app is open.

### `ranzip plan approve <ID> [--no-wait]`, `reject <ID>` and `stop <ID>`

`approve` shows the plan, then a line for each step and any plan of the same conversation that approving it would end,
asks, and applies what you approved, bound to the fingerprint of exactly what was shown. It needs **you at a terminal**,
reading and typing: there is no `--yes`, and a pipe or a script is refused. The runs this answer starts are followed
until they end, unless `--no-wait` is given; those still going afterwards continue with `ranzip recover`. `reject` refuses
a proposed plan and `stop` ends one that is being applied; neither needs a terminal. Like every command that writes, they
need the data folder to themselves: while the app is open, answer or stop the plan there.

### `ranzip plan step approve <ID> <STEP>` and `ranzip plan step refuse <ID> <STEP>`

Approving a plan does not cover its sensitive steps: deleting, widening what an agent may reach or do, connecting,
spending, unattended triggers, a worker's autonomy or budget. Each waits for its own answer, numbered as `plan show`
writes it. Approving one needs a terminal; refusing one does not, and the plan goes on without it and without what
depends on it.

`approve` and the `step` commands exit 0 when the plan is done, 3 while something waits for you, 1 when the plan or a run
it started failed or the command was refused, 4 when it was stopped while being applied, and 5 when you paused a run
it was following (Ctrl-C). `reject` and `stop` exit 0
when they did what you asked.

### `ranzip work`

Work the agents do in rounds, inside an envelope a person approved ([work](work.md)). Work starts from a plan step the [assistant](assistant.md) proposes; these commands read it and
keep it going.

| Command | What it does |
|---|---|
| `ranzip work list [--open] [--conversation ID]` | Work, newest first, with state, rounds and money spent. |
| `ranzip work show <ID>` | Where it stands, what it spent and what is left, the envelope, its organisation (each agent's rank, class of model and who it reports to), rounds, activities, problems, questions and what it handed over. What a model wrote is shown on one line. |
| `ranzip work continue <ID> [--wait] [--model M]` | Goes on from where it stopped, also after a pause, a stop or a failure. `--wait` keeps the rounds moving here until it is over or needs you (exit 0 done, 1 failed, 3 waiting for you, 4 stopped, 5 paused). When a round waits for an approval (a command outside the envelope, say) it prints who asked for what and the `ranzip approve` line to answer, and exits 3, so the data folder is free for the answer; then `work continue --wait` again. |
| `ranzip work pause <ID>` and `ranzip work stop <ID>` | End the round that is going. A stop keeps the copy. |
| `ranzip work extend <ID> --envelope FILE [--wait]` | Widens the envelope from a JSON file, after showing the one it has and the one it would have. **Needs you at a terminal**; no `--yes`. |
| `ranzip work mode <ID> manual\|automatic\|bypass [--wait]` | Changes what happens to a call the envelope does not allow: a person decides it (`manual`), the coordinator decides it (`automatic`, the default) or nobody is asked (`bypass`). Shows the change and asks you first. |
| `ranzip work answer <ID> <QUESTION> "<TEXT>"` | Answers a question the work asked, after showing it. **Needs you at a terminal**; no `--yes`. |
| `ranzip work review <ID> [--json]` | What a new system's requirements, screens and plan say now, the cost so far, the proposed build envelope, the problems that block Start and the review hash `work start` needs ([requirements and screens](requirements-and-screens.md)). |
| `ranzip work start <ID> --hash <HASH>` | Starts the build of a new system after showing its review: the only approval of the build. A hash that is not the current review's is refused. **Needs you at a terminal**; no `--yes`. |
| `ranzip work revise <ID> "<TEXT>" [--plan]` | Asks the team to change the requirements, screens or plan of a new system you are reviewing; a new review follows. With `--plan` only the architects plan it again. **Needs you at a terminal**. |
| `ranzip work plan <ID> [--json]` | The plan of a build: each task with its owner, what it waits for, when it is done, its state and its task on the project's board; a change that waits, with its hash ([architects and the plan](planning.md)). |
| `ranzip work replan <ID> "<TEXT>"` | Asks for a change to what is being built. The architects plan it; only the tasks it touches wait. **Needs you at a terminal**. |
| `ranzip work replan-approve <ID> --hash <HASH>` | Approves exactly the change `work plan` shows. **Needs you at a terminal**; no `--yes`. |
| `ranzip work replan-drop <ID>` | Drops the change: the plan and its files stay as they were. **Needs you at a terminal**. |
| `ranzip work diff <ID> [FILE]` | The files it changed, or the patch of one. |
| `ranzip work calls <ID> [--failed]` | The calls the work made to models, oldest first: each answer with the model and provider that gave it, its tokens and cost; each retry and why; each run that failed. `--failed` keeps only the retries and failures. Read from the events of the runs. |
| `ranzip work report <ID> [--out FILE]` | The report of the work in Markdown, made only from records: goal, organisation, rounds, problems and how each ended, the commands that proved it, cost by agent, model and provider, tries and escalations, and the journal. |
| `ranzip work problem <ID> "<TEXT>" [--severity S] [--owner AGENT] [--cause TEXT] [--set-aside N]` | Report a problem found in what the work made (by a person, or by a check made from outside). The team cannot set it aside or call it less serious; with `--set-aside N` you leave problem N as it is, the text being your reason (**needs you at a terminal**). It starts open; `work continue` gives it to the next round, which has to fix it and prove the fix with a command that ended with exit code 0. |
| `ranzip work outbox list <ID>` | What the agents asked to send and did not: pushes, pull requests, messages, calls to a web address. Free to read. |
| `ranzip work outbox send <ID> (--item ID… \| --all)` | Sends what you choose, each item after you read the exact call, once. **Needs you at a terminal.** |
| `ranzip work outbox discard <ID> (--item ID… \| --all)` and `work outbox doubt <ID> <ITEM> [--sent]` | Throws an item away; or says whether an item that was being sent when the program stopped had gone out. **Needs you at a terminal.** |
| `ranzip work undo <ID>` | Takes back a delivery: removes the branch `work deliver` added, only if it is still what was delivered and you are not on it. **Needs you at a terminal.** |
| `ranzip allowance show` and `ranzip allowance set <KEY> <VALUE>` | The ceiling every work is held to. `set` needs you at a terminal. |
| `ranzip work proofs <ID> [--run] [--accept R3.2\|PATH]` | How each acceptance criterion and approved screen stands on proof. `--run` runs every proof again on the copy as it stands; `--accept` accepts, by your name, a criterion no machine can prove, or a file that is held back as test data (**needs you at a terminal**). Exits 0 only when everything holds and nothing is held back. See [verified quality](verification.md). |
| `ranzip work deliver <ID>` | Adds its branch to your repository as a new branch, after showing what was handed over and what proved it. Nothing is merged or pushed. **Needs you at a terminal.** |
| `ranzip work discard <ID>` | Deletes the copy of the repository and what builds made there; the record stays. **Needs you at a terminal.** |

### `ranzip list [--state STATE] [--agent NAME] [--all] [--limit N]`

Executions, newest first. Only **root** runs are listed; `--all` adds the sub-runs (marked `↳`).

### `ranzip tree <ID>`

The tree the run belongs to, drawn from its top (any run in the tree will do): agent and version, state, steps, cost and the task. `--json` prints the executions.

### `ranzip team …`

`team list`, `show NAME`, `create NAME --lead AGENT [--member AGENT]… [--name N] [--description D]`, `edit NAME [--lead A] [--add-member A]… [--remove-member A]…`, `remove NAME --yes`, `export NAME [--version N] [-o FILE]`, `import FILE [--as NAME] [--accept-wider] [--note T]`, `versions NAME`, `diff NAME FROM TO`, `rollback NAME N`,
`add --template research-desk` and `templates` ([teams](teams.md)). `approve` and `deny` take the root of a tree and answer the approval that waits anywhere below it.

### `ranzip replay <ID> --model MODEL [--tools recorded|live] [--then never|ask|yes|no]`

Runs a **finished** execution again on another model: the same request, agent version, permissions, limits and recall. With
`--tools recorded` (the default) tool results come from the original's record and nothing runs; `--tools live` runs them, asking
again. Ends with a comparison of the two (model, state, steps, tool calls, tokens, cost; with `--json`, their answers too)
([ADR-0061](adr/0061-replaying-a-run.md)).

### `ranzip eval collect <RUN> [--wait]`

Fetches the verdicts of a run judged in a batch ([evals](evals.md#judging-in-a-batch)); `eval run --batch` makes such a run.

### `ranzip eval suite <FILE> [--model M] [--baseline F] [--write-baseline F] [--max-drop D]`

Runs the cases of the agents a suite file names, and with a baseline fails only for what got worse ([evals](evals.md#suites-and-regressions)).

### `ranzip show <ID> [--context]`

Model, steps, tool calls with timings, usage, pending approvals, failure or result. `--context` adds what memory put into the run (facts, earlier exchanges, document pieces with their sources, which search found each) and what each part of the first request cost in tokens. `--json` prints `{summary, execution, approvals, context}` (`context` is `null` without `--context`).

### `ranzip events <ID> [--follow] [--after SEQ]`

The recorded events. `--follow` keeps printing until the execution finishes, waits for approval or pauses. It only reads
the store, so it works while another Ranzip program is running.

### `ranzip approve <ID> [APPROVAL] [--note TEXT] [--remember]` and `ranzip deny …`

Answer the pending approval (the id is optional when there is exactly one), then follow the execution. They show what is
being decided. `--then ask|never|yes|no` says what to do if the run asks for something else afterwards (default `never`).
`--remember` (`approve` only) also [stops asking about that tool](permissions.md#approve-and-do-not-ask-again) and saves it to
the agent; when a run asks on the terminal, answering `a` does the same. It is refused where it would change nothing.

### `ranzip cancel <ID> [--reason TEXT]`

### `ranzip conversation list --agent NAME | rename ID [NAME] [--reset] | delete …`

`list` shows an agent's conversations, newest first (`--limit`, 1 to 500). `rename` gives one a name of at most 80 characters on
one line; `--reset` shows its first message again. `delete ID…` deletes every run of the conversations (with `--agent`, only what
that agent ran in them), and `delete --all --agent NAME --yes` every conversation of the agent. `--stop` cancels what is still
going first, and `--forget-learned` also forgets what was remembered from those runs. Runs are deleted as `ranzip delete` does it.

### `ranzip delete <ID>… [--stop]` and `ranzip delete --finished --yes`

Deletes runs, each with everything it started: what they asked, read and answered goes for good, and only when they were and what they
cost stay, so spend and budgets do not change ([deleting runs](persistence.md#deleting-runs)). A run that is still going is left unless
you add `--stop`, which cancels it first. `--finished` deletes every finished run and needs `--yes`. A run that is left is named with
the reason, and the command then exits 1. `--json` prints what was deleted and what was kept.

### `ranzip resume <ID>`

Continue a paused execution and follow it.

### `ranzip recover [--no-wait]`

Continue executions that a crash or a closed terminal left in the middle of a step. Executions whose last tool call may
not be repeated are put in `waiting_for_approval` with an explanation. Plans of the assistant that a person approved and
that were being applied are taken up again; a step that may already have happened is not repeated without being checked.
A plan that only waits for you is left as it is. The command exits 1 when a plan fails or cannot be taken up, and says
which; `--json` lists them under `plans` and `plans_not_taken_up`. See [persistence](persistence.md#recovery).

### `ranzip models [--available] [enable <PROVIDER/MODEL> | disable <PROVIDER/MODEL>]`

Lists the models Ranzip knows, with context window, capabilities and price. `--available` first asks each provider that has
a key (or runs here) what it offers. `disable` keeps a model out of routes and out of reach by name; `enable` allows it again.

### `ranzip provider connect <SERVICE> …`

Connects to a service by name: builds the provider from the [catalogue](connections.md#what-is-in-the-catalogue-and-what-is-not), makes an
account by the method chosen and writes the provider to `providers.toml`. Nothing is written if anything is refused. The secret is
read from a hidden prompt or from the first line of standard input (`--stdin`), never from an argument.

| Option | Meaning |
|---|---|
| `<SERVICE>` | An id from `ranzip provider catalogue`, or `claude-code`, `ollama`, `lmstudio`, `vllm` |
| `--name <NAME>` | The provider's name in model names (default: the service's id) |
| `--label <LABEL>` | The account's label (default `default`) |
| `--method <M>` | `key` (default), `env`, `command`, `entra`, `azure-cli`, `aws-keys`, `aws-profile`, `aws-sso`, `aws-web-identity`, `google` |
| `--set <KEY=VALUE>` | What the service asks for besides a credential, repeatable (`region=eu-west-1`) |
| `--variable <NAME>` | With `env`: the variable that holds the key |
| `--entra-tenant <T>`, `--client-id <ID>` | With `entra` |
| `--profile <P>` | With `aws-profile` and `aws-sso` |
| `--role-arn <ARN>`, `--token-file <FILE>` | With `aws-web-identity` (the region is `--set region=…`) |
| `--file <PATH>` | With `google`: the credentials file; it is read now and kept in the keychain |
| `--activate` | Make the account the one in use |
| `--yes` | Approve the command or the program that was shown, without asking |
| `-- <COMMAND…>` | With `command`: the command that prints the key |

A command or a program is **shown and approved first**; with no terminal and no `--yes` the answer is no.

### `ranzip provider accounts [PROVIDER] | use <ACCOUNT> | rename <ACCOUNT> <LABEL> | disconnect <ACCOUNT>`

`accounts` lists them (`*` marks the one in use; `--json` for scripts). An account is named by its id or as `provider/label`.
`disconnect` removes the account and its secret.

### `ranzip provider catalogue [SEARCH] [--update [--check] [--yes]]`

Lists the services of the catalogue whose id or name contains the search, with their protocol, how many models they have and
whether this version can connect to them. `--update` downloads a newer catalogue, checks it and shows what changes; `--check` stops
there, `--yes` keeps it without asking.

### `ranzip provider remove <NAME> [--yes]`

Removes a provider with its accounts, keys and the routes and aliases that only pointed at it, after saying what goes and which
agents use it. With no terminal to ask on, nothing is removed without `--yes`. See [removing a provider](connections.md#removing-a-provider).

### `ranzip provider enable <NAME> | disable <NAME> | detect [--add]`

`enable` and `disable` turn a provider on and off; `enable` also brings back a built-in provider that was removed. `detect` asks the usual ports of Ollama, LM Studio and vLLM on this computer and
`--add` writes what answered to `providers.toml`.

### `ranzip provider list | set-key <NAME> [--stdin] | remove-key <NAME> | test <NAME>`

`list` shows each provider, cloud or local, and whether it has a key. `set-key` stores a key in the system keychain, read
from a hidden prompt (or one line of stdin with `--stdin`); it is never taken from an argument and never printed.
`test` asks the provider for its models: it checks the key and the connection and sends no conversation. See
[credentials](providers.md#credentials).

### `ranzip route list`

Shows the aliases and routes from `providers.toml`.

### `ranzip memory …`

`list [--scope global|project:<folder>|conversation:<id>] [--all]`, `add <TEXT> [--kind fact|preference|learning] [--scope …] [--subject S] [--until YYYY-MM-DD]`,
`edit <ID> [--text T] [--subject S] [--until D | --no-until] [--scope …]`, `confirm <ID>`, `forget <ID>… [--yes]`,
`forget-work <RUN> --yes` (the record of past work a run left; the run stays),
`waiting` (what agents [learned](memory.md#memory-that-learns) that waits for you), `approve <ID>… | --all`, `refuse <ID>… | --all`,
`undo <ID>` (takes back something learned; what it had replaced returns), `forget-learned <AGENT> --since YYYY-MM-DD [--yes]`,
`graph [AGENT]` (the [memory graph](memory.md#the-memory-graph) as an outline, or every node and edge with `--json`),
`search <QUERY> [--in memory|knowledge|history] [--project <folder>]` and `export [--out FILE]`. Ids look like `m:<id>`; the bare id works too.
Text that looks like a credential is refused. `forget` asks unless `--yes` is given, and refuses to run without a terminal; with
several ids, one that does not exist means nothing is deleted. See [memory](memory.md).

### `ranzip agent …`, `ranzip skill …`, `ranzip eval …`

Agents ([agents](agents.md)): `agent list [--all]`, `show NAME [--version N]`, `create NAME [--from-file F | --instructions T …]` (also `new`; a name that is taken is refused),
`draft "WHAT IT IS FOR" [--model M] [--local-only]` (a model [drafts an agent](agents.md#make-one) and prints it as an agent file;
nothing is saved, and `--json` gives the file, what was left out and the cost),
`avatar NAME [--image FILE] [--no-image] [--emoji E] [--color C]` (shows or changes [how it looks](agents.md#its-picture); a
change is a new version),
`duplicate NAME NEW [--name T]` (a copy with its evaluation cases; conversations and memory stay with the original), `edit NAME`
(opens `$VISUAL` or `$EDITOR`; a saved change is a new version), `import FILE [--as NAME] [--skills DIR] [--accept-wider] [--note T]`,
`export NAME [--version N] [-o FILE] [--with-skills DIR]`, `versions NAME`, `diff NAME A B`, `rollback NAME N`, `archive NAME [--undo]`,
`remove NAME --yes [--conversations] [--memory]` (says where the agent is used before it asks for `--yes`),
`permissions NAME [--level suggest|careful|read_freely|trusted] [--always-ask T]… [--always-allow T]… [--never T]… [--forget T]… [--reset]`
(shows or changes [what it may do without asking](agents.md#what-it-may-do-without-asking); `create` takes `--level` too),
`learning NAME [--mode automatic|suggest|off] [--model M | --run-model]` (shows or changes [whether it learns](memory.md#memory-that-learns),
with the last 30 days; `create` takes `--learning`, automatic by default), `add --template NAME [--as NAME]` and `templates` (the [ready-made agents](agents.md#ready-made-agents), under their kinds of work).
Skills ([skills](skills.md)): `skill list`, `show NAME`, `import <folder|zip>`, `lock <folder>` (pins its packages), `approve NAME [--yes]`,
`remove NAME`, `gc`.
Evaluations ([evals](evals.md)): `eval add AGENT FILE.json`, `list AGENT`, `remove AGENT CASE`, `run AGENT [--version N] [--model M]… [--tag T]… [--offline] [--concurrency N]`
(exit code 1 when a case fails), `runs AGENT`, `show RUN`, `compare A B` (exit code 1 when something broke) and
`run-delete RUN --yes` (the evaluation run and the runs its cases made; what they cost stays).
These take the data-folder lock only for `eval run` and `eval run-delete`; the rest work while the desktop app is open.

### `ranzip knowledge …`

`add <DIR> [--project <folder> | --global] [--include GLOB] [--exclude GLOB] [--auto-sync] [--no-sync]`, `list`, `sync [<FOLDER>]`,
`files <FOLDER> [--failed]`, `remove <FOLDER>`, `search <QUERY>` and `watch [<FOLDER>]` (keeps the folders marked with `add --watch` up to date until Ctrl-C). A folder is named by its path or the start of its id. Ctrl-C during a sync
stops it between files and exits with code 4; what was done stays indexed. See [knowledge](knowledge.md).

### `ranzip run --estimate`

Say what the run would probably cost and how long it would take, without starting it: the median of your last similar runs (same agent and model), or a rough guess when there are fewer than three.
`--json` prints the numbers. With `--attach` it counts the files too (by their size; nothing is read). It needs no lock, so it works while the app is open. `--max-cost USD` limits what a run may spend (a model with no known price cannot keep it, and the run is refused).

### `ranzip embeddings …`

`show`, `models`, `set <PROVIDER/MODEL> [--dims N] [--cloud]`, `off`, `test` and `reembed`. A cloud provider needs `--cloud`: your text is sent to it.

### `ranzip settings …`

`show` and `set <KEY> <VALUE>`. The keys are `context.summaries` (on or off), `retention.days` (a number of days from 1 to 3650, or `off` to keep runs for ever), `retention.mode` (`compact` or `delete`), `telemetry.endpoint` (an `https://` address, or `http://` for a collector on this computer, or `off`), `telemetry.header` (`Name: value`, kept in the system keychain, or `off`), `knowledge.ocr` (on or off; turning it on downloads the two OCR models once and checks them before the setting is saved, see [reading scans](knowledge.md#reading-scans)), `assistant.model` (a model, or `off` for the default), `assistant.max_steps` (1 to 100 model steps for one answer of the assistant), `assistant.max_cost` (dollars for one answer, or `off` for no limit; until set, $0.50 on a model whose price is known) and `design.max_cost` (dollars the requirements and screens of one new system may spend before its build, more than 0 and at most 50; $1.00 unless you change it, see [requirements and screens](requirements-and-screens.md#what-it-costs)). A value that makes no sense is refused with a sentence and changes nothing. `--json` on `show` prints the whole record.

### `ranzip retention …`

`show` says what a pass would do with the current settings; `run [--dry-run]` does it now (without `--dry-run` it holds the data-folder lock). Retention is off until `retention.days` is set. See [persistence](persistence.md#retention).

### `ranzip backups …`

`list` shows the copies of the database made before an upgrade, newest first, with `--json` for a script; `delete` removes them all and **needs you at a terminal**, because they are the way back to an earlier version. See [persistence](persistence.md#going-back-to-an-earlier-version).

### `ranzip workflow …`, `ranzip serve`

Workflows: list, show, create, edit, import, export, versions, diff, publish, rollback, enable, disable, remove, run, runs, run-show, cancel, run-delete, waits, answer, webhook, templates and add.

`workflow remove NAME --yes [--stop]` deletes a workflow with its versions and runs and what they ran; `workflow run-delete RUN --yes [--stop]` deletes one run. What they cost stays counted. Nothing goes while a run is still going unless `--stop` cancels it first.
`serve` runs schedules, events and (with `--webhooks` or `--bind`) webhooks until Ctrl-C. See [workflows](workflows.md#the-command-line).

### `ranzip project …`, `ranzip task …`

Projects: list, create, show, edit, lanes, export, import, archive, restore, remove and ask. Tasks: list, add, show, edit, move, restart, comment, link, deliver, remove and history. `task move` to *In progress*,
`task restart` and `project ask` start a run and follow it (exit 3 when it waits for a person); the rest needs no engine. See [projects](projects.md#the-command-line).

### `ranzip org …`, `ranzip worker …`

The workforce: `org show`, `settings`, `policy`, `dept add|edit|remove`, `export [--out FILE]`, `import FILE [--apply]`, `activity` and `notices`;
`worker list`, `hire` (`--team` for a team), `show`, `edit`, `level`, `fire`, `schedule`, `plan` and `report`. `worker hire` and `worker edit` take
`--rank`, `--class` and `--model` (`none` clears one). `worker plan` and `report` start a run and follow it (exit 3 when it waits for a person);
the rest needs no engine. See [workforce](workforce.md#the-command-line).

`ranzip org policy` shows how models are chosen for delegated work, or changes it. Only what you give changes:

| Option | What it does |
|---|---|
| `--on` / `--off` | Choose models by the work, or use each agent's own model |
| `--class CLASS=MODELS` | The models of a class, best first, comma-separated. Repeat for several classes. `economy=none` goes back to the connected models |
| `--max-class CLASS` | The most capable class a choice may reach: `economy`, `standard` or `advanced` |
| `--advanced-cap USD` | The most the advanced models may cost in the last seven days; `none` removes the cap |
| `--escalation on\|off` | Whether a task that fails for want of capability is tried again on a stronger class |
| `--max-escalations N` | How many times one task may be tried again, 0 to 4 |

See [allocation](allocation.md).

### `ranzip usage …`

What was spent, and how the models did. It reads the ledger and needs no engine, so it works while the app is open.

| Command | What it does |
|---|---|
| `ranzip usage [--by BY] [--days N]` | Spend, grouped by `agent`, `team`, `project`, `work`, `activity`, `model` (the default) or `provider`, for the last `N` days (7 by default; 1 to 365) |
| `ranzip usage quality [--days N]` | How each model did on each kind of task: tasks, the share right the first time, tasks tried again and the average cost (30 days by default) |
| `ranzip usage savings [--days N]` | Where the advanced class was used and a cheaper class did as well, and what that would have saved (30 days) |
| `ranzip usage estimate KIND [--complexity low\|medium\|high] [--days N]` | What a task of `KIND` (`plan`, `research`, `code`, `review`, `write`, `operate` or `other`) costs on each class (30 days) |

The subcommands take their own `--days`. `--json` prints the figures. The figures are described in [allocation](allocation.md#costs-and-reports).

### `ranzip mcp …`

Connect Ranzip to [MCP servers](mcp.md), or serve Ranzip over MCP.

| Command | What it does |
|---|---|
| `mcp catalog [SEARCH]` | The reviewed list of servers that can be added |
| `mcp add <NAME> (--catalog ID [--input NAME=VALUE] \| --command PROGRAM [--arg ARG] [--env NAME] [--set NAME=VALUE] [--cwd DIR] \| --url URL [--auth none\|bearer\|oauth] [--client-id ID] [--scope S])` | Add a server, **off**. `--env NAME` reads a secret from this command's environment variable of the same name (or asks); it goes to the keychain |
| `mcp list`, `mcp show <NAME>` | The servers, and one in full (secrets are never shown) |
| `mcp enable <NAME> [--yes]` | Turn it on. Shows what it will run and asks, unless `--yes`; without a terminal `--yes` is required |
| `mcp disable <NAME>`, `mcp remove <NAME>` | Turn off, or delete with every secret kept for it |
| `mcp tools <NAME>` | Start the server briefly and list its tools: *new*, *pinned*, *changed*, *disabled* |
| `mcp review <NAME> [--approve TOOL] [--approve-all] [--disable TOOL]` | Without flags, show what is new or changed (a changed description shows was and now) |
| `mcp trust <NAME> --tool TOOL (--read-only-without-asking [--even-if-it-reaches-outside] \| --ask)` | Whether calls ask first; the first only for a tool the server reports as read-only and as staying inside the server, or, with `--even-if-it-reaches-outside`, as read-only alone ([ADR-0082](adr/0082-skip-asking-for-a-read-that-reaches-outside.md)) |
| `mcp login <NAME>`, `mcp logout <NAME>` | Browser sign-in (OAuth) and forgetting it |
| `mcp import [--from claude\|vscode\|cursor] [--path FILE] [--yes]` | Shows what another program has configured; adds it (off) only with `--yes` |
| `mcp logs <NAME>` | Start briefly and show what the server wrote on its error stream |
| `mcp sandbox <name> [--mode native\|off] [--network on\|off] [--folder DIR] [--folder-write DIR] [--clear-folders]` | Show or choose how a local server is sandboxed ([MCP](mcp.md#the-sandbox-of-a-local-server)) |
| `mcp doctor` | What a sandboxed server is kept from on this computer |
| `mcp serve [--allow-runs] [--allow-approvals] [--allow-read-runs] [--allow-assistant] [--project DIR] [--model M] [--allow TOOL] [--allow-read P] [--allow-write P]` | Serve Ranzip over MCP on standard input and output. Read-only unless `--allow-runs` |

`mcp serve` and the commands that only read (`mcp list`, `show`, `catalog`) take no lock.

### `ranzip connect …`

`connect add github|gitlab|jira|slack|discord|postgres|sqlite|http|webhook <NAME> …`, `connect list`, `connect test <NAME>`,
`connect remove <NAME>`. See [integrations](integrations.md) for each kind's options. `github`, `gitlab` and `jira` also take `--oauth [--client-id ID] [--client-secret-env VAR]` to [sign in](integrations.md#signing-in-instead-of-pasting-a-token). Secrets come from `--secret-env VAR`,
`--secret-stdin` or a hidden prompt, never from an argument. A webhook without a key gets one, shown once.

### `ranzip sandbox status | install python`

What the [code sandbox](sandbox.md) can run, and downloading CPython for it (about 26 MB, checked against a fixed checksum).

### `ranzip calibration`

Shows the factor learned for each model (how many real tokens an estimated token is worth) and how many samples it rests on.

### `ranzip tools`

Lists the tools Ranzip has (built in, memory, the native integrations and the sandbox), where each comes from and how careful it is. MCP tools appear in the app and in a run once a server is running. `ranzip data-dir` prints the data folder.

## Exit codes

| Code | Meaning |
|---|---|
| 0 | Completed |
| 1 | Failed, or the command could not be carried out (the reason is printed) |
| 2 | The command line was not valid |
| 3 | Waiting for a person's approval |
| 4 | Cancelled |
| 5 | Paused |
| 130 | Stopped by a second Ctrl-C |

## One program at a time

Commands that run work (`run`, `approve`, `deny`, `resume`, `cancel`, `recover`, `assistant`, `plan approve`, `plan reject`,
`plan stop`, `plan step …`) lock the data folder. If another
Ranzip program (the desktop app, another terminal) holds it, they fail with *"Another Ranzip program is using the data
folder"*. Commands that change integrations (`mcp add`, `enable`, `review`, `tools`, `login`, `connect add`, `sandbox install`…) lock it too. Reading commands (`list`, `show`, `events`, `tools`, `mcp list`, `mcp catalog`, `connect list`, `plan list`, `plan show`) and `mcp serve` without `--allow-runs` never lock.
