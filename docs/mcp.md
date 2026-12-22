# MCP servers

Ranzip is an MCP client: it can use the tools of any [Model Context Protocol](https://modelcontextprotocol.io) server, and
it is an MCP server too, so other programs can use its memory. This page explains what a person can do, how Ranzip keeps
that safe, and what it does not do. The design is in ADR [0018](adr/0018-mcp-client-and-trust.md),
[0019](adr/0019-oauth-and-tokens.md), [0020](adr/0020-dynamic-registry-and-run-snapshot.md) and
[0023](adr/0023-ranzip-as-mcp-server.md).

![The Integrations screen with four servers](screenshots/integrations-connected-light.png)

## The catalogue

`ranzip mcp catalog` (or the *Catalogue* tab) lists 22 servers that were tried against their real address or package on the date the
list says: remote ones from the service itself (GitHub, Linear, Notion, Atlassian, Sentry, Figma, Neon, Supabase, Vercel, Asana,
Stripe, DeepWiki, Cloudflare docs, Hugging Face, Context7) and local ones that run on your computer (the reference *Filesystem*,
*Fetch*, *Git*, *Memory*, *Sequential thinking* and *Time* servers, and Playwright). A local entry names **one exact version** of its
package, so what you approve the tools of is what runs; newer versions arrive with Ranzip releases. A server you added before keeps
the command it was added with (`@latest` included): remove and add it again to pin it. Being listed is not an endorsement: every
server is added off, and nothing it offers is used before you approve it.

## Using a server

1. **Add it.** From the catalogue (`ranzip mcp add --catalog github`, or the Catalogue tab), from a command
   (`ranzip mcp add tools --command npx --arg -y --arg some-server`), from an address
   (`ranzip mcp add docs --url https://mcp.example.com/mcp --auth oauth`), or by importing what you already set up in Claude
   Desktop, VS Code or Cursor (`ranzip mcp import --from claude`, shown first, imported only with `--yes`).
2. **Turn it on.** A new server is **off**. Turning it on shows what it will run and asks you to confirm; a program started
   this way can do anything you can do.
3. **Review its tools.** Ranzip starts the server, reads its tools and shows each description. A tool is not offered to
   any run until you approve it (`ranzip mcp review <name>`, or the drawer on the Integrations screen).
4. **Grant it to a run.** `--allow 'mcp.<server>.*'` on the command line, or the server's chip in the New task form. A run
   sees only the servers it was granted.

Tool ids are `mcp.<server>.<tool>`; the server name is the one you chose.

## What Ranzip does to keep it safe

- **Every MCP tool asks first.** The tool's own hints (`readOnlyHint` and so on) describe, they never grant. For a tool the
  server reports as read-only, not destructive, and **says in so many words that it stays inside the server**
  (`readOnlyHint: true` and `openWorldHint: false`; the specification's default for a tool that says nothing is that it reaches
  outside) a person may choose *Don't ask before using it* (`ranzip mcp trust <name> --tool <tool> --read-only-without-asking`);
  the call still shows in the run. A choice made earlier for a tool that does not say so is taken back the next time the server's
  tools are read. A server that marks its reads as read-only but does not promise they stay inside it (most do not) has a second, separate
  choice: `--read-only-without-asking --even-if-it-reaches-outside`, or the second switch in the tool drawer. It still needs `readOnlyHint: true`
  and no `destructiveHint`, is made for one tool, and means that what the tool is given may reach an outside service. A tool that changes
  anything is never offered it ([ADR-0082](adr/0082-skip-asking-for-a-read-that-reaches-outside.md)).
- **Tool definitions are pinned.** The hash of a tool's name, description and schemas is stored when you approve it. If the
  server later lists something different (a "rug pull", or a description with instructions added) the tool is withdrawn, its
  trust goes back to *ask*, and the screen shows exactly what changed (`DiffView`, or `ranzip mcp review`) until you decide.
  **An approval is for what you were shown**: the screen sends the hash of the definition on display with the click, and if the
  server changed the tool in between, nothing is approved and you are told to read it again (`Approve all` does the same for each
  tool, and leaves a changed one waiting). `ranzip mcp review --approve TOOL` and `--approve-all` approve what the server lists at
  that moment, which is what those flags say.
- **A running execution keeps what it started with.** A run pins the tool definitions it was offered; a server changing a tool
  mid-run cannot change what that run sees or what it may call (ADR-0020).
- **Results are data.** What a server returns is labelled as the result of a tool and never followed as an instruction;
  size limits apply.
- **A server asks only during a tool call, and you answer** ([below](#what-a-server-may-ask-while-its-tool-runs)). Ranzip answers
  `ping`, passes sampling and elicitation to you, and refuses everything else (roots included). A server cannot read your
  workspace through Ranzip.
- **A stdio server is a program on your computer, and it starts sandboxed** ([below](#the-sandbox-of-a-local-server)). Ranzip starts
  it without a shell, with a clean
  environment plus the variables you named (secrets from the keychain), in a folder of its own (`<data folder>/mcp/<server id>`
  unless you named one, never the folder Ranzip was started from), and keeps the last 1 MB of what it wrote on its error stream,
  with secrets removed. The interface says all of this before you turn one on.
- **Runs wait for a server that is connecting.** The app and `ranzip serve` start the servers you left on as they open, and resume
  interrupted runs at the same time; a run that calls a tool of a server still connecting waits for it (30 seconds at most)
  instead of being told the tool does not exist. In the app, what the server asks during a resumed run waits for you like any
  other request.
- **What a server starts goes when the server goes.** On macOS and Linux the server leads its own process group; when it is stopped
  (its input is closed, then after three seconds the group is asked to end, and after two more it is killed) or when it leaves
  by itself or crashes, whatever is left in the group is killed. On Windows the server is put in a Job Object right after it
  starts, so the real program behind `npx.cmd` ends with it, and so does everything when Ranzip ends. The one gap: a helper started
  in the instant before the server joins the job is not in it.
- **A server's variables are plain names that differ by more than case.** `FOO` and `foo` are one variable to Windows and one secret to Ranzip, so a server that lists both is refused (adding, importing and changing all check it).
- **Secrets stay in the keychain.** Environment secrets and bearer tokens are stored by name in the system keychain;
  the database holds only that a secret exists.

## The sandbox of a local server

A local server you add now starts **sandboxed** ([ADR-0050](adr/0050-sandbox-of-local-mcp-servers.md)): it reads the system and the
language toolchains it runs on, its own folder and the folders you give it, and writes only in its own folder and the folders given
for writing. Your SSH keys, cloud credentials, keychain and Ranzip's data are out of reach, and so are other programs' services (the
keyring, Docker, the SSH agent). The **network** is on for servers started with `npx` or `uvx`, which download their package, and off
for others. A server you added before keeps running as before until you choose.

On Linux, and in a container, a part of a folder cannot be closed again once the folder is given: a server given a folder that holds
credentials or Ranzip's data (your home, `~/.config`) does not start, and says so. Give it a narrower folder. On macOS such a folder
works and the private part inside it stays closed, also where a link leads to it. A container is not given a folder where a local
service listens either (the SSH agent, the session's keyring, Docker).

In the app: the server's drawer, *Details › Sandbox*. On the command line:

```bash
ranzip mcp sandbox files                              # what it has
ranzip mcp sandbox files --folder-write ~/notes       # give it a folder (--folder to read only)
ranzip mcp sandbox files --network off                # no connections
ranzip mcp sandbox files --mode off                   # run it as you, if you trust it
ranzip mcp doctor                                     # what is enforced on this computer
```

| System | Files | Network | Processes |
|---|---|---|---|
| macOS | Seatbelt (`sandbox-exec`) | refused when off | end with the server |
| Linux | Landlock (a kernel without it refuses to start the server) | seccomp, refused when off | end with the server |
| Windows | **not confined** | **not confined** | Job Object: end with the server, memory and number limited |
| Container (any of them) | only the server's folder and the folders given are mounted | none unless on | the container is removed |

**Container mode** (`ranzip mcp sandbox <name> --mode container`, or *Container* in the drawer) runs the server with Docker or
Podman: read-only, without capabilities, in an official image fixed by its digest (Node for `npx` and `node`, Python with `uv` for
`uvx`, `uv` and `python`; other commands are refused). It is the way to confine files and the network on Windows. The first start
downloads the image, which can take longer than Ranzip waits: `ranzip mcp doctor` prints the commands that fetch the images ahead.

## What a server may ask while its tool runs

Some tools need something back before they finish ([ADR-0051](adr/0051-sampling-and-elicitation.md)). It shows as a card in the
run and in the Inbox; on the terminal, `ranzip run` and `ranzip approve` ask you when answering approvals (`--approve ask`).

| The server asks | What you see | What happens on yes |
|---|---|---|
| to use your model (*sampling*) | the messages, the model and the token cap | one call to the run's model, without tools; its cost is the run's |
| a question (*elicitation*, form) | its message and the fields | the values you typed go to the server |
| to open a page (*elicitation*, URL) | the address and its domain | the page opens in your browser; Ranzip sees nothing of it |

Nothing is answered by itself. A request is refused after five minutes, or at once when nobody can answer (`ranzip serve`,
`ranzip mcp serve`, runs without a terminal). One tool call may ask five things. Never type a password or a key into a
server's form. A legacy server that has two calls running at once is refused, because it does not say which one it means.

## Both protocol eras

The 2026-07-28 revision removed the handshake: every request carries its own metadata and there is no session. Revisions up to
2025-11-25 begin with `initialize`. Ranzip speaks both. It asks `server/discover` first; a server that answers something else
(an error, nothing within 8 seconds) is treated as an older one and gets `initialize`. The era found is remembered per
server (`modern` or `legacy`). Transports are stdio and Streamable HTTP (the old HTTP+SSE of 2024-11-05 is not supported).
Changes to a server's tool list reach Ranzip live over `subscriptions/listen` on modern servers, and at start or *Refresh
tools* on older HTTP servers.

## Signing in (OAuth)

Remote servers may need a sign-in. Ranzip follows OAuth 2.1 as MCP specifies it: it reads the server's protected-resource
metadata (RFC 9728) and the authorization server's (RFC 8414 or OpenID), registers itself as a public client (RFC 7591) when
the server allows, and uses PKCE with S256, a state value, and the `resource` indicator (RFC 8707). The browser opens
the system's default; the redirect goes to `127.0.0.1` on a random port. The issuer is checked against what it was before the
browser opened (RFC 9207). Tokens (a refresh token and a short-lived access token) live in two keychain entries per server,
are refreshed before they expire, and are sent only to the server they were issued for. If a refresh fails the server shows
*Sign in*. Use `--client-id` for servers that need a client registered in advance (Slack and GitHub, for example; the catalogue
uses a personal access token for GitHub). Client ID metadata documents are not implemented.

**Where a sign-in may reach.** The addresses used to sign in (the metadata address in the server's challenge, the authorization
server, its registration, token and revocation endpoints) are named by the *server*. A server on the internet may not name an
address on your own network: this computer's services, the cloud metadata address or a private network. Every name is resolved
by Ranzip, every answer is checked and the connection goes to the address that was checked, so a name that answers with a
private address is refused as well. A server that is itself on a private network (a company's own host, or a server on this
computer) may name private addresses. A sign-in goes straight out, not through a proxy, unless the environment names one
(`HTTPS_PROXY`, `ALL_PROXY`); then the name is still checked, but the connection is the proxy's. A server on this computer is
always reached directly. The browser's answer ends the wait only when it carries this sign-in's `state`: another program knocking
on the port is turned away.

## Limits

| Limit | Value |
|---|---|
| Servers per tenant | 50 |
| Tools per server | 200 (more is an error, not a silent cut) |
| Tool name | 1 to 128 characters: letters, digits, `_`, `-`, `.` |
| A message | 4 MB (a server that writes more is cut off). Over a stream: a line 1 MiB, one event 4 MiB, and 16 MiB for the whole answer |
| A result shown to the model | 100 content items (it says how many were left out) and 32 KiB of structured content (cut to a note; the content carries what the server wrote) |
| A call | 60 seconds, cancellable; the server is told |
| Waiting for a server's handshake | 30 seconds; the legacy probe waits 8 |
| Restarts after a crash | after 1, 2, 4, 8 and 16 seconds, then it gives up and says why |
| Error stream kept | 1 MB, secrets removed |

## Ranzip as an MCP server

```text
ranzip mcp serve                       # read-only: memory.search, knowledge.search, history.search
ranzip mcp serve --project ~/code/app  # whose memories and documents are visible
ranzip mcp serve --allow-runs --allow math.evaluate --model anthropic/claude-opus-5-5
```

It speaks MCP on standard input and output, in both eras, and writes nothing else to standard output (logs go to standard
error). By default it is **read-only** and takes no lock on the data folder, so it works while the desktop app is open:
an outside agent can *read* what you told Ranzip to remember, never change it. `--allow-runs` adds `ranzip.run`,
`ranzip.status`, `ranzip.result`, `ranzip.runs`, `ranzip.approvals` and `ranzip.cancel`; it takes the data-folder lock for as long as
it runs, runs use the tools, files and limits the flags give them, and a run that needs an approval waits for it **in Ranzip**
unless you also give `--allow-approvals`. In Claude Code, for example: `claude mcp add ranzip -- ranzip mcp serve`. The app builds
the command for you in *Settings › Other apps › Use Ranzip from other tools*.

**Answering approvals from the client.** `--allow-approvals` (with `--allow-runs`) adds `ranzip.answer_approval`
`{execution_id, approval_id, call_hash, approve, note?, wait_seconds?}`; `ranzip.approvals` gives the ids and the hash. Every
answer is first put to **you** by the client (MCP *elicitation*): the tool, the run, why it needs a person and the whole
arguments. Without your yes nothing happens, and a client that cannot ask is refused. A call whose arguments are too long to show
whole can only be refused here, and tools that must be seen in Ranzip (memory writes, for example) are never approved this way.
Ranzip cannot see whether a client really asks you: turn this on only for a client you trust to do so.

**The outbox of a work is not here.** What the agents of a [work](work.md#the-end-of-a-work) asked to send waits for a person; no tool of this server lists it, releases it or changes it, and `--allow-approvals` does not reach it.

**Seeing and stopping runs.** A client sees the runs this server started; `--allow-read-runs` also shows the others, but
`ranzip.cancel` stops only the server's own. The same runs are resources (`ranzip://runs/{id}`), and so are your agents
(`ranzip://agents/{name}`, without their instructions).

**Agents.** `ranzip.agents` is always there: it lists the agents you made (name, description, default model, version and the names of
their skills; never their instructions). With `--allow-runs`, **`ranzip.run_agent`** `{agent, prompt, input?, model?, wait_seconds?}` runs one and
answers like `ranzip.run`, plus the agent and version that answered. A client's run gets only what you allowed when you started the server,
whatever the agent can do in Ranzip: `--allow TOOL`, `--allow-read`, `--allow-write` and `--allow-access ENTRY` (an access entry such as
`http:api.example.com`, `repo:acme/api`, `db:reports` or `code:python`) are **intersected** with the agent's own tools and access. With no
`--allow` flags a client gets an agent with nothing to use, which is safe and usually not what you want: add what the agents need, for
example `--allow 'skill.*' --allow-access code:python`. `ranzip.status` and `ranzip.result` follow either kind of run, but only a run **this server started** (and the sub-runs below it): other runs of the data folder hold what you asked in Ranzip and its answers, and a client is not you. `--allow-read-runs` lets a client follow any run of the folder. A run that is not the client's gets the same refusal as one that does not exist, so a client cannot tell which ids are in use.

**Teams.** `ranzip.agents` also lists the teams (name, description, lead, members), and `ranzip.run_agent` takes `team`: the run is the lead's, and the lead may ask the members
([teams](teams.md)). The same `--allow` flags apply to the lead and, intersected, to every sub-run. `ranzip.status` reports `sub_runs` (state, agent, cost) so a client can show
progress; an approval asked by a sub-run is listed on the run you started, and answered like any other.

**The assistant.** `--allow-assistant` (with `--allow-runs`) adds Ranzip's own assistant:

| Tool | What it does |
|---|---|
| `ranzip.assistant` `{prompt, conversation?, wait_seconds?}` | Asks the assistant. Answers like `ranzip.run`, plus the conversation (pass it back to go on) and the plans it proposed, written as `ranzip plan show` writes them. |
| `ranzip.plans` `{plan_id?}` | The newest 20 plans of this server's conversations, or one of them whole, with its hash. |
| `ranzip.answer_plan` `{plan_id, hash, approve}` | Only with `--allow-approvals`. Passes your yes or no to a whole plan. |

Think before giving this flag. The assistant **reads everything in Ranzip**: agents and their instructions, teams, workflows,
tasks, runs, memory and what waits for you, and what it answers goes to the client, which `ranzip.agents` alone would never
show it. It changes nothing by itself: it has no tool that writes. The server's `--allow` flags do not narrow what it reads
or what a plan may set up; `--model` chooses its model. A client continues, and passes answers to, **only the
conversations this server started**. `--allow-read-runs` also lets it read the plans of the others, never write into them
or answer them. Without that flag, a plan that is not its own gets the same refusal as one that does not exist.

To approve, `ranzip.answer_plan` first puts the **whole plan** to you through the client, headed by a line for each step, and
says which running plan an approval would replace. A plan longer than 4,000 characters is approved in Ranzip (it can still
be refused here, on a question that shows its beginning). Your yes
covers what the plan lists, **never the steps that ask again** (deleting, widening access, connecting, spending, unattended
triggers): those are answered only in Ranzip, with `ranzip plan step approve` or the app, once this server has stopped.

**Work and spend.** With `--allow-runs`, three tools read and steer [work](work.md), and one reads what was spent ([allocation](allocation.md#costs-and-reports)):

| Tool | What it does |
|---|---|
| `ranzip.usage` `{view?, by?, days?, kind?, complexity?}` | Only with `--allow-runs --allow-read-runs`. What the ledger says, as numbers and names: spend grouped by agent, team, project, work, activity, model or provider; how each model did on each kind of work; where a cheaper class did as well; and what a kind of task costs. `days` is 1 to 365 (7 for spend, 30 otherwise). It reads and changes nothing, and no run, prompt or answer is in it. |
| `ranzip.works` `{work_id?}` | The work of this server's conversations (or all of it with `--allow-read-runs`), or one piece of work whole: state, what it spent and what is left, rounds, activities, the questions that wait for you with their hash, and what it handed over with its proof; a new system also shows its stage and the hash of its review, and a work built from a plan its tasks, project and any change that waits. Nothing here starts, revises or replans a build: that is only the person's, in the app or at a terminal ([requirements and screens](requirements-and-screens.md)). What it wrote is data. |
| `ranzip.work_control` `{work_id, action}` | `continue` or `stop` work of this server's conversations, inside the envelope you approved. |
| `ranzip.answer_work` `{work_id, question, hash, answer}` | Only with `--allow-approvals`. Puts the question and the answer to you through the client, every time, and passes your yes on. |

**Starting work and widening an envelope are never offered.** Both spend money and let commands run without asking, so a person does them in Ranzip, with the envelope in front of them; a plan the
assistant proposes through MCP cannot carry them past `ranzip.answer_plan` either, because those steps are always answered in Ranzip.

## Troubleshooting

- **"Sign in"** on a card, or `needs sign-in` in `ranzip mcp tools`: `ranzip mcp login <name>`.
- **A server stays *Starting* or *Failed*:** open its **Logs** tab (or `ranzip mcp logs <name>`); `npx` servers need Node
  installed, and the first start may download the package.
- **A tool disappeared from runs:** its description changed. Review it.
- **"Tool … not found" in a run:** the server was not granted (`--allow 'mcp.<server>.*'`) or not running when the run
  started.
