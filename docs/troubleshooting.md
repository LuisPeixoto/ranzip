# Troubleshooting

## "Another Ranzip program is using the data folder"

The command line and the desktop app lock the data folder while they work, so only one of them runs work at a time.
Close the other one (or run `ranzip list`, `show` and `events`, which never lock). If a program crashed, the lock is
released by the operating system; just try again.

## An execution is stuck in `running`, `waiting_for_model` or `waiting_for_tool`

The program that was running it stopped (a crash, a closed terminal, a second Ctrl-C). Run `ranzip recover`, or start the
desktop app, which recovers on start-up. It continues from the last checkpoint.

## "The disk is full, so Ranzip could not save"

The drive that holds the data folder has no room, so a write was refused. Nothing that was saved is lost or damaged (the database is checked for this in the
tests), and a run that was interrupted is not marked as failed: free some space and run `ranzip recover` (the desktop app recovers when it starts). The run
continues from where it stopped. If the disk is not full, the file may have reached a size limit set by the system or by a quota.

On the first start of 0.16 on an older data folder the database is rewritten once, which needs free room of about its size.
Without it Ranzip works as before and tries again at a later start.

## `ranzip recover` says an execution is waiting for a decision

A tool that cannot safely be repeated was running when the program stopped. Ranzip does not know whether it finished, so a
person decides: `ranzip approve <id>` runs it again, `ranzip deny <id>` skips it. The reason shown starts *"Ranzip stopped
while … was running"*.

## "This execution has no permission for: use_tool …"

Nothing is allowed by default. Add `--allow <tool>` (or tick the tool in the desktop app). For file tools also pass
`--workspace <dir>` and `--allow-read` / `--allow-write` patterns.

## "No workspace folder is configured for this execution"

File tools need `--workspace <dir>` (or a workspace in the desktop form).

## "The path may not go up with “..”" and similar

The file tools only accept relative paths with forward slashes, inside the workspace. Absolute paths, `..`, drive letters,
backslashes and Windows reserved names are refused on every operating system, by design.

## `ranzip run` exits with code 3

The execution is waiting for your approval. That is not an error. Answer with `ranzip approve <id>` or `ranzip deny <id>`,
or run with `--approve ask` to be asked on the terminal.

## An agent still asks before simple things

New agents read freely; **the agents you already had stay *careful***, which asks before every tool that asks on each call, reads
of an MCP server included. Open the agent, *Definition*, *What it may do*, and pick a level or let single tools run
(`ranzip agent permissions NAME --level read_freely`). Reads of a server run unasked only when the server says the tool only
reads. `git.push`, `memory.remember`, `tasks.move` and a rule of the policy ask at every level, and a hired worker is held to
the stricter of its level and the agent's ([permissions of an agent](agents.md#what-it-may-do-without-asking)).

## A run or a conversation cannot be deleted

A run that is still going is stopped first (*Stop and delete*, or `--stop`). A sub-run goes with the run at the top of its tree,
and a run that a running workflow, a task's run in progress or a report being written still needs is left, with the reason. A
deleted run keeps its date and cost, so spend does not go down ([deleting runs](persistence.md#deleting-runs)).

## Data from an earlier version is not read

Ranzip 0.20.0 changed the product's name and reads nothing written under the earlier one: no data folder, keychain entry, environment variable
or exported file ([ADR-0096](adr/0096-the-product-is-called-ranzip.md)). Your earlier data is where it was, untouched. Add your providers and
keys again, and follow the four steps in the [changelog](../CHANGELOG.md) so nothing is indexed or left behind by mistake.

## "This database was made by a newer version of Ranzip"

You opened a data folder with an older program. Update Ranzip; the database is left untouched.

## The notes file is damaged

`notes.json` is only used by the demo notes tools. Ranzip refuses to overwrite a damaged file. Fix or delete it.

## Linux: the desktop app does not build

Install the Tauri system packages (see [getting started](getting-started.md#requirements)).

## Windows: SmartScreen or macOS: "cannot be opened"

The first releases are **not signed or notarized**. See [distribution](distribution.md).

## I want to see exactly what happened

`ranzip events <id>` prints every event in order; `ranzip show <id> --json` has the summary and timings. Set
`RANZIP_LOG=debug` (command line and desktop app) for logs on stderr; prompts, arguments and results are never written to logs.

## "There is no default model" or runs use the demo model

No provider has a key and no `default` alias is set. In the app, choose one under **AI models › Default model**. On the command
line, store a key (`ranzip provider set-key anthropic`), set `default = "ollama/<model>"` under `[alias]` in `providers.toml`, or
pass `--model`.

## `authentication` or "no key" for a provider

`ranzip provider list` shows which providers have a key and `ranzip provider accounts` shows the accounts. Store a key with
`ranzip provider set-key <name>` or connect an account with `ranzip provider connect`; **a saved account is used before an
environment variable** such as `ANTHROPIC_API_KEY` (this changed in 0.15). On a server without a keychain set `RANZIP_SECRETS=env`.

## A provider I added is not used in the desktop app

What you change in the app is used from the next call on. If you edited `providers.toml` by hand or used `ranzip provider` while the
app was open, open **Providers**: the file is read again there. A message on that screen says what is wrong when the file cannot be
used; until it is fixed the app keeps the settings it had.

## A provider cannot be removed: the keychain is unavailable

Removing a provider deletes its key, and Ranzip does not claim to have done it when the keychain cannot be reached. Unlock the
keychain and try again. On a computer with no keychain service, start Ranzip with `RANZIP_SECRETS=env`, which keeps keys in
environment variables only.

## "The command … is not approved" or "needs approval"

An account that gets its key from a command (or Claude Code, which runs a program) works only while the exact arguments (the exact
path) are approved. Approving again is `ranzip provider connect … --yes` after reading what is shown. A command is never taken from a
file, so a changed command is a new approval.

## Bedrock says the single sign-on has expired, or the profile "runs a program"

Run `aws sso login --profile <name>` and try again. A profile that gets its keys from `credential_process`, or assumes a role from
another profile, is not used: connect with `--method aws-keys`, a Bedrock key, or a command that prints the keys.

## A service says "not in this version"

The catalogue lists it but Ranzip does not speak its protocol yet (Claude on Vertex AI, SAP AI Core, IBM watsonx.ai, GitLab Duo).
Use another way to reach the same model, or add it as a custom provider if it has an OpenAI-compatible address.

## "Is Ollama running?"

Start it with `ollama serve` and fetch a model that supports tools, for example `ollama pull qwen3:1.7b`. `ranzip provider test ollama`
checks the connection. A model without tool support is skipped by routes that need tools.

## Chinese shows empty boxes on Linux

Ranzip uses the fonts of the system for 简体中文 (PingFang SC on macOS, Microsoft YaHei on Windows, Noto Sans CJK SC elsewhere) and ships none. On a Linux with no Chinese font, install one (`sudo apt install fonts-noto-cjk`, or your distribution's `noto-cjk`) and restart the app.

## I changed the language and some words are still in English

Names you wrote (agents, projects, notes), what a model answered and what a program or the operating system said are shown as they are. An agent, team or workflow you made from a template before you changed language keeps the name it was given then. The command line and the logs are in English.

## Keychain unavailable

On Linux the keychain needs a running Secret Service (GNOME Keyring or KWallet). Without one, use an environment variable
and `RANZIP_SECRETS=env`.

## A run switched models

That is a fallback: the first candidate was unavailable, rate limited, refused or lacked the key. The `execution.model.fallback`
event says why; `ranzip show <id>` lists the models that served the run. A model named exactly (`provider/model`) never falls back.

## A task used a model I did not expect

Ranzip chose it from the worker's rank, class and preferred model, from the structure of a piece of work, and from what the record shows about
the model. The policy sets the most a task may reach. To see why:

- Run `ranzip show <ID> --json` and look at `execution.request.metadata`: `alloc.class` is the class and `alloc.reasons` lists the codes of the choice
  ([allocation](allocation.md#why-it-is-recorded)). A run with no `alloc.auto` was not chosen by allocation: it used its agent's own model.
- Look at the worker's page or `ranzip worker show W`, and at the policy (`ranzip org policy`, or Workforce › Allocation). A preferred model is used
  first when it is allowed and fits the task's money.
- For a piece of work, `ranzip work show` lists the organisation, which may set a class for an agent.
- A run you start with a model of your own keeps that model. To give every delegated task its agent's own model, turn allocation off with
  `ranzip org policy --off`.

## A task stepped up to a stronger model

A task that failed for want of capability (an answer its check kept rejecting, a tool that kept failing, or running out of steps or tool calls)
is tried again once on the next class. That is expected ([allocation](allocation.md#escalation)). The parent's result shows `attempts` of 2 or more
and `escalated_from`, and the event `execution.child.escalated` shows the classes it moved between. The cost of the failed attempt is in the parent's
total too.

To stop it, run `ranzip org policy --escalation off`. If a task stayed on a weaker model when you expected a stronger one, the result says why in
`not_escalated`: `tried_enough` (the tries are used up), `at_the_top` (the policy's highest class is reached), `no_room` (the tree has 32 runs
below its root) or `no_money` (nothing is left of its money, tokens or time).

## The usage report is short or says approximate

- A figure marked `~`, or a note that some figures are rebuilt from older records, comes from runs that existed before 0.21. Their rows were made
  from their events when the database was upgraded. A run whose events were removed before the upgrade has no rows at all, so it is not counted.
- A report holds at most 500 lines. At that limit its total is a lower bound. Try a shorter period, or a grouping with fewer lines.
- Evaluation runs are not in the usage or quality figures.
- A run deleted by retention in *Delete* mode takes its rows with it, so a period that held it is shorter now.
- A model with no known price records a cost of zero. Check its price in [providers](providers.md) before you read that as free.
- Quality and savings count first tries only, and a class or model with few tasks says little. The policy does not learn from fewer than five.

## A run did not use something I told it to remember

Look at `ranzip show <id> --context` (or **Context** in the run view). Memory is chosen once, when the run starts: a fact added
afterwards is not in a run that was already going. Check that the run was not started with `--no-memory`, that the fact's scope
reaches the run (a *project* fact needs a run whose workspace is that folder), and that it has not expired or been replaced.

## "Waiting for a person" after `--approve yes` on a memory proposal

Intended: `memory.remember` can only be approved by a person. Approve it from the desktop or with `ranzip approve <id>`.

## Documents are not found, or a file is "left out"

`ranzip knowledge files <folder> --failed` says why for each file: ignored by `.gitignore`, too big, binary, a scanned PDF with
no text, or private (`.env`, keys). Add patterns with `--include`. A watched folder syncs by itself after its files change; otherwise sync again after editing files.

### A scanned PDF is "not read"

*It is a scan, with no text to read*: turn on [reading scans](knowledge.md#reading-scans) (Documents › Reading scans, or `ranzip settings set knowledge.ocr on`).
*The scan could not be read (page 3: …)*: the reason names what was found (a compression that is not supported, a colour space, a picture that is too large); the other pages were read. A scan that failed is read
again only when the file changes. If Documents says **Models missing**, the files in `<home>/models/ocr/` are gone or are not the ones Ranzip expects: turn the switch off and on again to download them.

## Search by meaning does nothing, or "search was weaker than usual"

`ranzip embeddings show` names the model and how many texts have vectors; `ranzip embeddings test` tries it. With Ollama run
`ollama pull all-minilm` first. After choosing a model run `ranzip embeddings reembed`. When the model cannot be reached a run
continues with keyword search and its context says so.

## `ranzip memory` or `ranzip knowledge sync` says the data folder is in use

Writing commands need the data folder to themselves, so they fail while the desktop app is open. Close it, or use the app.

## A local MCP server stopped working after it was sandboxed

Its log usually says `EPERM` or `Operation not permitted`. Give it the folder it needs (`ranzip mcp sandbox <name> --folder-write
<dir>`), turn the network on if it talks to the internet (`--network on`), or, if you trust the program, `--mode off`. A server that
compiles something on first start (a Python package without a ready build, for example) may need to be started once with the
sandbox off. On Linux, "this Linux cannot confine the server" means the kernel has no Landlock (before 5.13, or switched off).

## An MCP server is "Starting" for a long time, or "Failed"

A server that ends before it answers says so, with the last lines it wrote on its error stream (secrets removed) and the status it
ended with. Open the server's **Logs** tab, or run `ranzip mcp logs <name>`, for all of it. Servers started with `npx` need Node installed and may download
their package the first time (the start waits up to 30 seconds). Remote servers need to be reachable over HTTPS.

## A Python MCP server (`uvx`) fails on a Mac with an Intel processor

The Python servers depend on a library (`cryptography`) whose recent versions are only published ready-built for Apple Silicon.
On an Intel Mac `uv` builds it from source, which needs Rust (`rustup`, then `rustup default stable`), and the first build can take
longer than Ranzip waits for a server to start. Run the server once in a terminal (the command is in `ranzip mcp show <name>`, end it
with Ctrl-C once it is waiting) so `uv` builds and keeps it, then start it again in Ranzip.

## A server says "Sign in"

`ranzip mcp login <name>` (or the **Sign in** button) opens your browser. If the browser cannot open, the address to open is
printed. Servers that need a client registered in advance take `--client-id`. If a sign-in keeps failing, `ranzip mcp logout
<name>` and try again.

## A tool I approved is gone from runs

Its description or schema changed on the server, so it is withdrawn until you review it (`ranzip mcp review <name>`, or the
server's drawer). This is deliberate: a changed description is a changed tool.

## A run says "There is no tool called mcp.…"

The run was not granted the server (`--allow 'mcp.<server>.*'`), the server was not running or not approved when the run
started, or the tool is off. Runs pin their tools when they start, so approving afterwards helps the next run.

## Git tools say the repository's configuration sets something

The repository's own `.git/config` (or a file it includes) names a program or redirects git, so Ranzip does not use it
([why](adr/0054-git-tool.md)). If the setting is yours, move it to your global configuration (`git config --global …`) and
remove it from the repository.

## Signing in to GitLab or Jira says port 53682 is in use

The app you registered accepts only `http://127.0.0.1:53682/callback`, so Ranzip must listen there. Close the program using the
port (another sign-in waiting in Ranzip, for example) and try again.

## `http.get` says a host is not allowed, or an address is refused

A run reaches only hosts it was granted (`--allow-http <host>`). Addresses on this computer or a private network (`localhost`,
`10.…`, `192.168.…`, `169.254.…`) are refused unless that exact host is granted.

## Python says it is not installed

`ranzip sandbox install python` (or **Install Python** under Integrations › Connections). JavaScript needs nothing.

## A connection test fails

The message says what the service answered, without secrets. Check the token's scopes (a GitHub token needs repository
access to write), the site address (Jira Cloud: `https://<name>.atlassian.net`), and for Postgres that the server offers TLS
(`sslmode disable` is only accepted for a database on this computer).

## An agent learns nothing, or everything waits

`ranzip agent learning NAME` (or the *Learning* card on its *Memory* tab) says how it learns, what the last 30 days did and why
the last attempt failed. Nothing is learned when learning is off, the agent has no memory of its own, the run did not complete,
or the run's model is `demo`. Everything waits when the agent *suggests*, when the run was not typed by you (a script, the API,
a workflow, a pipe), or when it read a file, a website or a server and the memory is not in your own words
([memory that learns](memory.md#memory-that-learns)).

## "There is no agent called …"

`ranzip agent list --all` shows every agent, archived ones included; an archived agent still runs by name. Names are lowercase letters, digits and dashes.

## "… did not answer with a draft"

The model answered, but not with the fields of an agent. Try again, or pick a stronger model; a small local model may not keep to a
shape. The simulated `demo` model cannot draft. A website you expected is missing when its host name is not written in the
description, and a server when it is off or has no approved tool: both are listed with the draft.

## "The skill … is not in the library"

An agent file pins skills by hash, and the files are not here. Import the folder (`ranzip skill import FOLDER`), or give the folder that came with the file:
`ranzip agent import FILE --skills DIR` (what `ranzip agent export … --with-skills DIR` wrote). `ranzip skill gc` deletes the files of skills no agent uses; an
agent that needs one again must import it.

## "… may not use the model …"

The agent's `models.allowed` does not include it. Change the list on the *Definition* tab, or ask for an allowed model with `--model`. A route or alias is
checked by the models it would use, so a fallback outside the list is skipped, not tried.

## A skill's script says a module is not found

Scripts run in the sandbox with the standard library only. A skill that needs a package from PyPI cannot run its scripts here; the instructions in its
`SKILL.md` still work.

## An evaluation case fails with "evaluations refuse approvals"

The agent tried a tool that asks first. Evaluations never approve by themselves: list the tool in the case's `approve`, or check that the agent did not need it.
`memory.remember` can never be approved this way.

## A run stays in `waiting_for_children`

It asked other agents and is waiting for them. Look at the tree (`ranzip tree RUN`, or the *Work tree* card): the run that is still working, or waiting for a person, is the reason. A sub-run that
needs an approval keeps the whole tree waiting: answer it with `ranzip approve ROOT` (or *Waiting in the tree* in the app). If Ranzip was closed while the children ran, `ranzip recover` settles
the parent when they are all finished.

## "…was refused" when an agent tries to ask another

The message says why. The usual causes: the lead's access has no `agent:NAME` entry (or the team does not list that member), the agent is already above in the chain (it would loop), it is
archived, the tree is already three levels deep, one call lists more than eight tasks, or the root already has 32 runs below it. A model the asked agent could use that the lead may not use is
refused too. Add the access or the member, and run again.

## A sub-run says "No default model is set"

A sub-run uses its own agent's model, not the lead's. A starter member such as `researcher` uses the app's default model, so set one (**AI models › Default model** in the app, or an alias named `default` in `providers.toml`, see [providers](providers.md);
or change the agent's model) before
running the team.

## "…is not an agent any more" when running a team

The team lists an agent that was deleted or archived. `ranzip team show NAME` names it; remove it with `ranzip team edit NAME --remove-member AGENT` or bring the agent back (`ranzip agent archive AGENT --undo` for an archived one).

## Work does not start or stops

- **"The coordinator cannot use …"**: work needs a model. Choose one in Settings › Assistant, or pass `--model`. Until then a round cannot start.
- **It waits for you with "the money is spent" (or the time, or the rounds)**: the envelope is used up. *Widen the envelope* in the Work screen (or `ranzip work extend`); a limit cannot go below what was used.
- **A command waits for approval**: in a `contained` work only where the system cannot confine commands (Windows today, or an old Linux kernel; the work's journal says so at the start), then every command asks. In another mode it is not in the envelope's commands, or it is a shell or an interpreter with inline code, which an envelope never holds.
- **The plan is refused before it starts**: it is past your ceiling (`ranzip allowance show`), or the check before starting found something missing (a program, a key, a model, a remote); the message lists everything at once.
- **A tool was refused with "could not be put in the outbox"**: the envelope's `outbox` does not name that target, the ceiling does not admit that kind of send, or the arguments held a secret. The agent is told what to do instead.
- **Items wait in the outbox**: that is the end of the work, not a fault. Read them with `ranzip work outbox list <ID>` or in the Review section, then send, discard or leave them. An item marked *may have been sent* was being sent when the program stopped: check at the destination, then say whether it went (`work outbox doubt`).
- **"Undo delivery" refuses**: the branch moved since it was delivered, or it is checked out in your repository or in another working tree of it; nothing is deleted then. A branch you already removed by hand is simply taken as taken back.
- **A new repository with no commit**: a work starts from an empty commit of its own in the copy, so a new project can begin in a folder that only had `git init`. The branch it delivers begins with that empty commit and has no history in common with anything of yours.
- **"The repository already has a branch called …"**: give the work another title, or remove that branch.
- **Software was not handed over**: it needs a command that ran in that round and exited 0 (`exec.run`). The coordinator is told, and goes on.
- **The copy cannot be used**: it has alternates, a nested `.git` or a config key Ranzip will not trust; delete the copy and continue.
- **A work is marked failed with "The run of this round is gone"**: the run was deleted (retention or a person) while the work was going. Continue it.
