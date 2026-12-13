# Security policy

Ranzip runs AI models that can ask to use tools on your computer, so security is part of the design, not an add-on.

## Supported versions

Only the latest release receives security fixes while the project is below 1.0.

## Reporting a vulnerability

**Please do not open a public issue.** Use GitHub's private reporting instead:

<https://github.com/LuisPeixoto/ranzip/security/advisories/new>

Include, where possible: a description and impact, steps to reproduce or a proof of concept, and the affected versions
and operating systems. You will get an acknowledgement as soon as the maintainer can review it, and credit in the
release notes unless you prefer to stay anonymous.

## What is in scope

- A model request (including text injected through tool output or files) that gets around a permission, a policy or a
  required approval
- An approval that can be forged, replayed, or applied to a different tool call than the one shown to the user
- A built-in tool reaching files outside its workspace root
- A piece of work doing something outside the envelope a person approved, escaping its copy of the repository or the operating system's confinement,
  getting a model's text accepted as a person's answer, or proving itself with something other than a command that ran
- Something a file, a website or a server said being saved as a memory without a person's review
- The text of something a person deleted still readable in the database file
- Secrets (API keys, tokens) appearing in logs, events, traces, the database, `providers.toml` or the interface
- A provider call that sends a key or a conversation somewhere other than the configured host, or ignores `--local-only`
- Data from one tenant or execution becoming visible to another
- Memory safety or parsing flaws in the persistence layer

## Dependencies and releases

CI audits the dependencies on every change (`cargo deny check` with the policy in `deny.toml`, `npm audit` for the
interface) and runs CodeQL weekly. A release is not tagged while an advisory that affects Ranzip is open; an advisory that
does not affect it is accepted in `deny.toml` with the reason.

## Design notes

These notes grow with each feature that handles data, files, network or permissions. The long form is in
[docs/permissions.md](docs/permissions.md), [docs/tools.md](docs/tools.md) and [docs/persistence.md](docs/persistence.md).

- **Deny by default.** An execution only has the permissions it was created with. Tools are checked when they are
  *run*, not only when they are offered to the model, and the policy is evaluated again after an approval.
- **The application and a browser run inside the sandbox, with one port of the loopback** ([ADR-0108](docs/adr/0108-loopback-sandbox-and-browser.md)): a right of its own
  (`exec:browser`), the same confinement as every command plus `localhost:P` and nothing else of the network, a browser reached only through a pipe and held to the application by the sandbox, a dead proxy, resolver
  rules and a request guard, and the model never sends script. Offered only where the confinement can enforce it. `--no-sandbox` is used inside our sandbox; the residual risks are written in the ADR.
- **What a work is handed over with was proved and reviewed by Ranzip** ([ADR-0109](docs/adr/0109-proof-at-hand-over.md), [ADR-0110](docs/adr/0110-reviewer-is-not-the-author.md)): a model cannot write a proof's result, a proof that cannot fail is refused, proofs run again on the tree
  handed over, a criterion is accepted only by a person, and the reviewer is read from the record of the runs and refused if it wrote any of the work.
- **Images are data** ([ADR-0107](docs/adr/0107-images-in-messages.md)): kind read from the bytes, 5 MB and 8 000 px, bounded per message and request, shown to a model as untrusted data, kept by hash outside the messages.
- **The assistant reads and proposes; a person approves; the platform applies** ([ADR-0090](docs/adr/0090-the-assistant-and-its-plans.md)): it has no tool that
  writes, so no text it reads can change anything. A plan is a list of typed steps with a SHA-256; only a person approves it, bound to that hash
  (never automatic, never from a pipe or a flag, through MCP only with `--allow-approvals` and the whole plan put to the person), and steps that
  delete, widen access, connect, spend, run unattended or give a worker autonomy or budget ask again on their own, as decided by a table in code and
  worked out again when the step is applied. A step is written as being applied before it is, so a restart never does it twice. Text is bounded,
  secrets never pass through it, and what could hide or draw text in a terminal is written out.
- **Work runs inside an envelope a person approved once** ([ADR-0092](docs/adr/0092-work-and-its-rounds.md), [ADR-0093](docs/adr/0093-the-envelope-and-the-policy.md),
  [ADR-0094](docs/adr/0094-commands-and-the-isolated-copy.md), [ADR-0095](docs/adr/0095-looking-things-up-on-the-web.md)). The envelope is frozen with a hash, carried on every run and
  only ever narrowed by children; the policy lifts the approval of a few listed tools inside it, and never one that reaches the world, that only a person may call or that a rule always asks
  about. Pushing, pull requests, messages, deleting, connecting and fetching dependencies are outside every envelope. Commands are a program and arguments, never a shell, run in the
  operating system's confinement with the network off, in a clone of the repository (no shared config, hooks or objects, and refused when it has alternates, grafts, a nested `.git` or a
  dangerous key), with a cleared environment and a process group that dies with them. The proof of a deliverable is read from the record of the commands that ran, never from the model's text.
  Questions and widening are answered only by a person, bound to a fingerprint, never through a tool, MCP or a plan step; what a model wrote into the record is shown on one line and is
  never part of the prompt as if it were a section of its own. Lessons a model proposes wait in memory, used nowhere until a person approves them. On Windows the confinement cannot limit files or the
  network, so a command always asks; the limits that remain are listed in the ADRs and tracked in issues.
- **A work can run without questions, and what leaves the computer waits for a person** ([ADR-0103](docs/adr/0103-permissions-without-interruption.md), with its security review; Windows: [ADR-0104](docs/adr/0104-isolating-commands-on-windows.md)).
  In a `contained` work any command runs, but only where the operating system's confinement is *seen to work* (it is tried once per process, never assumed from the system's name); elsewhere commands ask. A call to a tool that would
  send, publish, post, pay or delete outside the copy is stored exactly as asked, bound to the SHA-256 of the call, and never run by an agent: only a person releases it, from the desktop app or at a terminal, once (the state moves in one
  conditional step; one found being sent after a crash is "may have gone out" and is never resent by itself). The standing refusals, the envelope's outbox and the tool's own check of its target are read again at release; a call whose arguments
  hold a secret is refused, never kept. A ceiling a person sets once bounds every envelope and only a person changes it. An agent above may give an agent below an access it holds (by rule, recorded, never to itself, never outside the
  envelope or the copy, never a send or `exec:fetch`), and the engine refuses any outside answer that signs as an agent. Undoing a delivery removes the new branch only while it is still the delivered commit. A command can still read what the copy
  holds, a secret committed there included; the network being off is what keeps it from leaving.
- **No code before the person approves what will be built** ([ADR-0105](docs/adr/0105-requirements-and-screens-before-code.md), with its security review). A new system's rounds before
  the build run on an envelope Ranzip writes (read, write under `docs/` only, no command, host or outbox, a cost limit from the settings), and the round is cut down to that from the stage in
  the record whatever the record's envelope says, so an edited record cannot widen it; `work.deliver` is not offered. Start is called only by a person (the app or a terminal; never an agent,
  a model, an automatic decision, a plan step or MCP), bound to the SHA-256 of every reviewed file, the proposed build envelope and the criteria, recomputed from the copy at that moment; the
  proposed envelope is held to the ceiling. Files a person attaches are copied as text into `docs/sources/` under safe names. A new project folder must not exist or be empty and is made with
  `git init --template=` (no hooks).
- **The preview of screens runs nothing** ([ADR-0106](docs/adr/0106-an-isolated-preview-of-the-screens.md)). The app serves `ranzip-preview:` only from `docs/screens/` of the work's copy:
  every part of the path is a plain name with no link, `..` or hidden part, only page, style, image and Markdown types, at most 5 MB, each page checked again as it is served; every answer
  carries a CSP with `script-src 'none'`, `default-src 'none'` and `sandbox`, and the frame has an empty `sandbox` attribute, so a screen cannot run a script, reach the network, submit a form or
  touch the app's origin and its commands.
- **A drafted agent is built by the code, not by the model** ([ADR-0087](docs/adr/0087-drafting-an-agent.md)): from a closed list
  that can read, run sandboxed Python, use MCP servers that are on and reach websites the person named; never trusted, never a write.
  The description leaves for the chosen model after redaction, and nothing is saved until a person creates the agent.
- **A picture of an agent or a team is untrusted input** ([ADR-0084](docs/adr/0084-pictures-of-agents-and-teams.md)): PNG, JPEG or
  still WebP, never SVG, checked from its bytes for kind, wholeness, size and pixels, also when it arrives inside an imported file,
  which may name no address and no path. It is shown only as a `data:` address the app builds, and it changes no permission.
- **Removing a provider removes its secrets** ([ADR-0086](docs/adr/0086-deleting-what-a-person-chooses.md#removing-a-provider)):
  accounts, keys under its name and command approvals go with it, only after a person confirms, and the policy's allow and deny lists
  are never edited by it.
- **Deleting a run empties it** ([ADR-0086](docs/adr/0086-deleting-what-a-person-chooses.md)): its text is removed from every table, the
  search indexes, the database file and its log, and a row with its date and cost stays. Only a person can ask for it; no tool, agent
  or server can. It cannot reach backups, what a provider or an outside service already received, or exported files.
- **Deleting agents, workflows, evaluations and memories is the person's alone** ([ADR-0086](docs/adr/0086-deleting-what-a-person-chooses.md)):
  no tool, agent or server can ask for it, every screen and command says first what goes and what stays, and references to a
  deleted agent are never rewritten, so nothing gains or loses access without anyone saying so. Deleted workflow runs keep their
  cost and what their trigger had handled, so a budget cannot be reset and an event cannot start a second run.
- **"Approve and don't ask again" frees one tool by name, whatever its next arguments**, saves it to the agent as a version
  that says which run asked, and is refused from automatic answers and wherever a rule, a level, a bound or a person-only tool
  would still ask.
- **An agent's permissions only say when to ask** ([ADR-0083](docs/adr/0083-agent-permissions.md)): they never add access, never
  loosen a rule or a tool only a person may approve, are frozen on the run, bound delegated work and evaluations, and an imported
  file that loosens them is refused unless accepted. At *reads freely* and *trusted* a server's claim that a tool only reads is
  relied upon, and a trusted agent fed by a webhook acts on untrusted text without asking.
- **The model is untrusted.** Its output cannot change grants, policy or approvals. Tool results are added to the
  context labelled as untrusted data, wrapped so they cannot close their own wrapper.
- **Approvals are bound to one call.** An approval names the runtime-issued id and the hash of the tool and its exact
  arguments. Only the engine's `decide` can resolve one; it can be answered once, by the right tenant, for the call that
  is waiting, and an answer that does not name the call's hash is refused (before 0.10.0 it was accepted). If the stored
  call is edited while it waits, the altered call does not run on the answer given to the original: it asks again with its own hash. A call that was running when the process stopped and cannot be repeated safely asks a person.
- **File tools are confined to a workspace folder, per execution.** Paths must be relative, with forward slashes, no
  `..`, no drive letters, no control characters, no Windows reserved names and nothing in `.ranzip`; nothing is written inside a `.git` folder. The real path,
  after following links, must stay inside the root; links that point outside are not followed and files are not written
  through a link, and a link inside the workspace needs a grant for the place it leads to and cannot lead into `.ranzip`. Writes go through a temporary file that is created new, with a name of its own, and a rename. Reads, listings and writes are size-limited. The check and the open are two steps, so a program that can change
  the workspace at that very moment could redirect one call; this is stated in the [tools guide](docs/tools.md), and a workspace should not be a
  folder another program writes to. This is
  *path* confinement. Code runs only in the [WebAssembly sandbox](docs/sandbox.md); a stdio MCP server is a separate program, sandboxed by default (below).
- **Bounded everything.** Iterations, tool calls, tokens, cost, working time, model and tool time, tool output size,
  context size, note count and size, file sizes, calculator length and depth all have limits, listed in the docs.
- **Secrets stay out.** Event payloads pass through a redaction filter (secret-looking keys, and words that look like
  API keys, GitHub, GitLab, Google, Stripe and AWS keys, JWTs and `Bearer` tokens, `password=…` pairs and PEM private keys). Trace spans and logs carry identifiers and names only,
  never prompts, arguments or results, and a test fails if they do. Redaction is **best effort**: a secret in free text
  with no recognisable shape can slip through, so do not paste secrets into prompts. The arguments of a call are kept
  as they are in the local database, because the tool must receive them.
- **Local data.** The database and the notes live in the data folder (`RANZIP_HOME`, or the platform default). They hold
  prompts, tool arguments and results: treat the folder as sensitive. Ranzip sends no telemetry unless you give it a collector address
  (off by default; see below). It connects only to the providers you configure, and only when a run uses them; the desktop interface itself can make no network request (its
  content security policy allows none), so every call goes through the Rust side.
- **Telemetry is yours to turn on, and says what leaves.** With a collector address set ([ADR-0046](docs/adr/0046-opentelemetry-export.md)), the spans of
  each run go to it: the model, token counts, cost, tool names, how a call or run ended, and ids. A prompt, an answer, a tool's arguments or its result never do,
  and a test checks the bytes sent. The address must be `https` (or a collector on this computer) and cannot hold a password; the header a collector needs is kept in the
  system keychain. Export failures are not reported.
- **MCP servers are third parties.** A server you add is added **off** and needs your confirmation; a stdio server is a program
  started without a shell, with a clean environment plus the variables you named, and **sandboxed by default** on macOS and Linux
  (its own folder and the folders you give it, no credential folders, no other programs' services, network only where chosen; Windows
  confines processes and memory only; [ADR-0050](docs/adr/0050-sandbox-of-local-mcp-servers.md)). A server added before sandboxes keeps
  running as you until you choose. Its
  tools are pinned: nothing is offered until you approve what it says, a changed description withdraws the tool until you
  review it, and a run keeps the definitions it started with. An MCP tool asks first unless you chose otherwise for it, or an
  agent's permissions let it run (at *reads freely*, the server's word that a tool only reads decides whether you are asked);
  the server's own hints never grant access.
  What a server returns is data. During a tool call a server may ask to use your model or ask you something; every such request
  waits for your answer, bound to exactly what you saw, is refused when nobody is watching, and a model call has no tools and is
  charged to the run ([ADR-0051](docs/adr/0051-sampling-and-elicitation.md)). Roots are refused. OAuth uses PKCE, a state value, the resource
  indicator and issuer checks, only the answer that carries its `state` ends a sign-in, and a server on the internet cannot send a sign-in to a private address; tokens are in the keychain, sent only to their server, and never logged. GitHub, GitLab and Jira connections can be signed in to under the same rules ([ADR-0053](docs/adr/0053-sign-in-for-native-integrations.md)). Details in
  [docs/mcp.md](docs/mcp.md).
- **Native integrations are bounded by grants.** A tool needs `use_tool` and a permission on the resource, and writes ask. Web
  requests are HTTPS-only, resolve and check every address (SSRF and DNS rebinding), follow granted redirects only, use no
  proxy, and the model cannot supply credentials. Jira searches are always confined to the granted project; Slack and Discord
  mass mentions are refused; SQLite opens read-only; Postgres uses verified TLS (never falling back to plain text) and
  read-only transactions for queries. See [docs/integrations.md](docs/integrations.md).
- **The code sandbox has no network and hard limits.** WebAssembly (wasmtime): 256 MB, 10 s, 1 MB of output, 50 MB of scratch
  files, no sockets; workspace files are visible only if granted and then read-only. The Python runtime is downloaded on request
  and checked against a fixed SHA-256. See [docs/sandbox.md](docs/sandbox.md).
- **`ranzip mcp serve` is read-only by default** and holds no lock; with `--allow-runs` approvals still need a person in Ranzip, and a client follows and stops only the runs that server started (`--allow-read-runs` lets it follow, never stop, the others). `--allow-assistant` also offers the assistant, which reads everything in Ranzip and answers to the client; a client continues and answers only the conversations it started, a plan is approved through it only after you were shown the whole of it and said yes, and its sensitive steps only in Ranzip. `--allow-approvals` lets a client pass your answer on: each one is first asked of you through the client, with the exact call, and a client that cannot ask is refused. Ranzip cannot see whether the client really asks, so give the flag only to one you trust ([ADR-0052](docs/adr/0052-runs-and-approvals-over-mcp.md)).
- **Git is run deaf to the repository** ([ADR-0054](docs/adr/0054-git-tool.md)): hooks and drivers off, a repository whose
  configuration could run a program refused, only the repository kept in the workspace, files filtered by the run's grants, and a
  push of one approved commit, never forced, that a person must approve.
- **Pull requests and new tickets** ([ADR-0055](docs/adr/0055-pull-requests.md), [ADR-0056](docs/adr/0056-new-ticket-trigger.md)):
  opening a pull or merge request needs a grant on the repository and asks, or is confirmed when its workflow is published; the
  repository and base branch are never filled from run data. A ticket that starts a workflow was written by someone else: it
  arrives as untrusted data, only tickets created after the trigger was first seen fire, and each fires once.
- **Data leaves the computer when a cloud provider is used.** The conversation, including tool results, is sent to that
  provider. `--local-only` (or `local_only = true` in `providers.toml`) restricts routing to servers on loopback addresses.
  Choosing a provider is a decision about where data goes; read the provider's terms.
- **API keys** live in the operating system's keychain or an environment variable, are read when a call is made, and are
  held in a type that prints as `[redacted]`. They are sent only in an authentication header, never in a URL or a log.
  `providers.toml` is refused if it holds anything key-shaped. Provider error text is redacted before it reaches an event.
  Base URLs must be `https://` unless they are loopback; redirects are not followed, so a key cannot be bounced to
  another host. Response bodies and streams have size and idle limits.
- **A run cannot write memory by itself.** A model can only propose a fact with `memory.remember`; the approval cannot be
  automatic (the engine refuses it), shows the exact text, and credential-shaped text is refused. What an agent you let learn
  keeps after a run is a second way in, with its own checks (the note on learning). Approved facts are labelled to the
  model as possibly out of date. Memory is scoped per tenant, and a project's memory is visible only to runs in that folder.
- **Text from triggers and tasks is untrusted data too.** A webhook body, a step's output, a request's input and the text of a task
  reach a model wrapped in `<data … untrusted="true">`, with Ranzip's own tags defused in any case and spacing. (Before 0.10.0
  a prompt template put such values in as the author's own words; this is fixed.)
- **A webhook delivery is started once.** An id the sender gives a delivery is remembered for 24 hours, so a retry of it starts nothing. The id is outside the signature,
  so a signed delivery that names itself is also remembered by its signature, and a captured copy sent with another id starts nothing either. (Before 0.14.0 changing the
  id was enough to replay it.) A sender that gives no id cannot be told apart from a new delivery, and a captured signed request can then be replayed until the signing
  secret is replaced; the same holds after 24 hours. Say so to anyone who exposes the listener.
- **Retrieved documents and past work are untrusted data.** They are wrapped, their closing tags defused, and never placed in the
  system prompt. Indexing reads files only: `.gitignore`, hidden files, links and credential-like files (`.env*`, keys,
  `credentials*`) are skipped, text that looks like a secret is removed from pieces before storage, and PDFs are parsed on an
  isolated thread with size, page and time limits.
- **Reading scans runs on this computer, from models that are checked.** It is off until you turn it on ([ADR-0048](docs/adr/0048-watching-folders-and-reading-scans.md)).
  The two model files (about 12 MB) are downloaded once over `https` and used only when their size and SHA-256 match the values fixed in the program, at download and at every load, so a swapped or
  changed file is never given to the model parser. The pictures in a PDF are decoded with the pages, pixels, characters and time bounded before anything is allocated, on a thread whose crash
  leaves the file out and nothing else. Nothing is sent anywhere but the one download, which carries no data of yours. The text it reads is as untrusted as any document's.
- **A file attached to a run is data the person chose, and nothing more.** It is checked before anything is read (a regular file, no private name even through a link, not under a folder of credentials, at most 1 MB of text or a 25 MB PDF, at most ten files),
  cleaned of secret-looking text, stored with the run, and given to the model after the task as an untrusted `<document>` that cannot close its wrapper or speak as the person ([ADR-0049](docs/adr/0049-files-attached-to-a-run.md)). It adds no permission.
  Compacting a run drops its text. A cloud model receives the text, like any other part of the conversation.
- **What an agent learns is checked by the program** ([ADR-0085](docs/adr/0085-memory-that-learns.md)). Learning is chosen per agent.
  The model that learns is never given what tools returned. Something is saved without a person only in a run a person asked for,
  and, once the run read anything from outside, only when it says no more than words found in that person's message; the rest
  waits and is used by no run. It writes only to the agent's own memory, never replaces what a person wrote or approved, drops
  what looks like a credential, is counted against limits, and can be undone. Memories nobody reviewed are marked so to the
  model. Text pasted into a short message without a fence or a quote mark counts as the person's words.
- **A cloud embeddings model receives text.** The pieces of your documents, your facts and the questions of runs are sent to it,
  so it needs an explicit opt-in, is never used by a `--local-only` run, and never replaces another model silently.
- **Deleting is real, with limits.** Forgetting a fact or a folder deletes its rows, search entries and vectors, scrubs saved
  run contexts, and overwrites freed pages (a database from before 0.16 is rewritten once, so old copies in its free space go
  too). It cannot reach the transcript of a run that already used it, a backup you made, or
  what a cloud provider received.
- **One program per data folder.** The command line and the desktop app lock the folder. A database written by a newer
  version is refused rather than risked.
- **Tenants never mix.** Every read, event stream, approval and note is scoped to a tenant; another tenant gets "not found".
- **The command line validates before it acts.** Every argument is checked by a value parser before the data folder is
  touched. Nothing is sent through a shell.
- **Desktop shell.** The interface holds no rules; it calls commands that return plain errors. Permissions are limited to
  the window's core capabilities and the folder-picker dialog.
- **Delegation only shrinks.** A sub-run gets the models, permissions, skills and agents that both its own agent and the run that
  asked it allow, at every depth; what a tree may spend, how long it works and how many sub-runs it has are bounded for the tree.
- **Files that grant ask first.** Importing an agent or team file that would give an existing one more is refused until accepted.
- **Reasoning is a record, not an input** ([ADR-0057](docs/adr/0057-reasoning-shown-and-kept.md)): redacted, bounded, shown as
  plain text, never sent back to a model.
- **Shared notes stay in their tree** ([ADR-0059](docs/adr/0059-a-notebook-for-a-tree.md)): found by the stored root, redacted,
  bounded, shown as plain text, marked untrusted for the model that reads them.
- **A recorded replay runs nothing** ([ADR-0061](docs/adr/0061-replaying-a-run.md)): no tool, server, sandbox or approval.
- **Workflows spend and start only within what was agreed** ([ADR-0065](docs/adr/0065-workflow-period-budgets.md) to
  [ADR-0067](docs/adr/0067-workflow-tasks.md)): every unattended step (an action that runs alone, a reminder, a task that puts an agent to
  work) is confirmed at publishing and checked again when it runs, a test run asks before all of them, a worker's restrictions hold a
  workflow's runs and only narrow them, parallel steps and sub-workflows share one budget, a period budget caps all runs, and no chain of
  workflows, sub-workflows or tasks goes past four or starts itself. Task steps never take the project, assignee or lane from data.
- **Imported files are untrusted** ([ADR-0070](docs/adr/0070-project-files.md), [ADR-0072](docs/adr/0072-org-chart-import.md)): project
  and org files are size-limited and checked whole before anything is written, nothing in them starts a run, agents are never created,
  and an org import shows every change of level, budget or *still asks* list and applies exactly what was shown.
- **A repeating task starts nothing by itself**, and a team hired as a worker keeps its lead's *still asks* list
  ([ADR-0069](docs/adr/0069-repeating-tasks.md), [ADR-0071](docs/adr/0071-teams-as-workers.md)).
- **Batches only talk to the configured provider** ([ADR-0063](docs/adr/0063-judging-in-batches.md)): addresses are built from the
  provider's own, never taken from a response.
- **A skill's packages are pinned and agreed to** ([ADR-0064](docs/adr/0064-skills-with-packages.md)): exact files from the
  Python Package Index or npm by size and SHA-256, approved by a person for one version of the skill, checked at every use,
  unpacked per run, run in the sandbox without network (native code only in a container). A skill's own files are checked at
  every use too.
- **Connecting to model providers** ([connections](docs/connections.md), [ADR-0073](docs/adr/0073-accounts-of-model-providers.md) to
  [ADR-0080](docs/adr/0080-no-sign-in-with-a-subscription-of-another-service.md)):
  - *Accounts hold no secret.* A secret is in the keychain under the account's id; the database, `providers.toml`, events and errors
    never hold one. A saved account beats the environment, and a chosen account that fails does not fall through to another credential.
  - *A key printed by a command runs code*, so the command is shown and approved by the hash of its **exact arguments**, per provider;
    it runs without a shell, with no input, a minimal environment, a 10-second limit and 4 KiB of output, and is never read from a file
    or a project. The same holds for the Claude Code program, which is approved by its path and run alone in an empty folder with its
    own tools, plugins, settings and servers switched off, and none of Ranzip's keys in its environment.
  - *The catalogue of services is untrusted input:* pinned by size and SHA-256 and checked every time it is loaded, with a strict schema
    and limits; an update is fetched only when asked, refused if it fails its checks or is older, and shown as a diff before it is kept.
    Every value that becomes part of an address (a resource, region, project, account, gateway, host) is checked against a shape first.
  - *Cloud credentials:* Amazon Bedrock requests are signed with AWS Signature Version 4 written in Ranzip and checked against AWS's own
    vectors; its event-stream parser verifies every length and checksum and never panics on hostile bytes. The files of the AWS tools
    are read only after that method is chosen, only the one profile, and nothing is scanned for. A Google service-account key is read
    once, kept in the keychain and exchanged for a short-lived token; tokens are kept in memory and never written. Token endpoints are
    held to the rules of the sign-in code (HTTPS or loopback, no private address named by a remote server, no redirects).
  - *No sign-in with another company's app:* Ranzip does not present the client id of a service's own app to sign in with a consumer
    subscription.
  - *Extra headers and body fields* of a provider cannot hold a credential in plain text, cannot replace what Ranzip sets, and a missing
    `{env:}` or `{secret:}` fails that provider's calls without printing a value. `acct-`, `conn.` and `mcp.` are reserved in the keychain.
