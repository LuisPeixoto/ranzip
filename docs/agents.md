# Agents

An **agent** is a reusable AI worker: a name and a face, instructions, skills, the tools and resources it may use, its own
memory, the models it may run on, and limits. You make it once, talk to it, change it over time, and check that a change did not
make it worse. Agents create ordinary [executions](runtime.md): everything that holds for a run (permissions, approvals, limits,
events) holds for a run made by an agent. The design is in ADRs [0024](adr/0024-agents-and-versions.md) to
[0028](adr/0028-evals.md).

![The Agents gallery](screenshots/agents-light.png)

## Make one

In the app, **New agent** on the Agents screen asks how to start.

![Starting a new agent](screenshots/agents-new-light.png)

- **From scratch.** The creation page is the [definition form](#choosing-what-it-may-do-in-the-app) with an empty agent: nothing
  written, nothing given, and [reading freely](#what-it-may-do-without-asking). The **short name** is suggested from the name as
  you type; it never changes afterwards. Nothing is saved until **Create agent**.
- **Describing it.** Say what you need in your own words and pick a model; one call drafts the name, the instructions and what it
  may do, and the draft opens on the same creation page. A draft is careful by construction: it can read the files of the
  workspace, run Python in the sandbox, use MCP servers that are on, and reach only websites **whose name you wrote**. It never
  writes, pushes or sends, uses no skill or other agent, and is never *trusted*. What the model asked for and did not get is listed,
  and so is what it says the job also needs, for you to give by hand. The description is sent to the model with the names of your
  MCP servers and their tools, after anything that looks like a key is removed. The cost of the call is shown; it is not a run, so
  it is not part of the day's spend. The simulated `demo` model cannot draft
  ([ADR-0087](adr/0087-drafting-an-agent.md)).
  In the terminal, `ranzip agent draft "…" --model MODEL > helper.md` prints the draft as an agent file; read it, then
  `ranzip agent create helper --from-file helper.md`.
- **From a template.** *From a template* in the same dialog (or *Add from templates* under the gallery, or
  `ranzip agent add --template translator`) installs one of the [ready-made agents](#ready-made-agents) with its evaluation cases,
  and its skill when it has one. Once added they are ordinary agents.
- **From another agent.** **Duplicate** on an agent's page, or `ranzip agent duplicate writer writer-two`, copies its newest
  version and its evaluation cases under another name. Conversations and memory stay with the original.
- **From options.** `ranzip agent create calc --name Calculator --model demo --tool math.evaluate --instructions "You calculate carefully."`
  (also `ranzip agent new`). A short name that is taken, by an archived agent too, is refused everywhere: making an agent never
  changes one you have.
- **From a file.** `ranzip agent import agent.md`, or paste a file in the app (*Import a file*). A file over an agent you already have is not
  allowed to give it more without a word: new tools or access, more models, new skill content or higher limits are listed, and nothing is
  saved until you accept them (`--accept-wider`, or *Accept and import*). A file over 768 KB is refused.

Afterwards the *Definition* tab is the whole agent as a form, and [what it may do](#choosing-what-it-may-do-in-the-app) is chosen
there, not typed.

## Ready-made agents

Twenty-five, by kind of work. `ranzip agent templates` lists them; the app has a search and a filter for each kind.

| Kind | Templates |
|---|---|
| Engineering | `software-engineer`, `code-reviewer`, `qa-engineer`, `bug-triage`, `devops`, and the architects: `chief-architect`, `product-architect`, `data-architect`, `backend-architect`, `frontend-architect`, `security-architect` |
| Product | `product-manager`, `requirements-analyst`, `ux-designer`, `project-planner`, `meeting-notes` |
| Data | `data-analyst`, `sql-analyst`, `finance` |
| Writing | `writer`, `translator`, `marketing` |
| Research and support | `researcher`, `research-lead` (asks the researcher and the writer), `support` |

The architects close the design of a new system before its code ([architects and the plan](planning.md)). The requirements analyst and the UX designer are the team of the design stages of a new system ([requirements and screens](requirements-and-screens.md)): Ranzip adds them by itself when a work needs them and you do not have them. In those stages they write under `docs/` only because the work's envelope lets them, not because of their own access.

None of them can write files, push or send anything when it arrives: they read, some run code in the
[sandbox](tools.md), and they ask before changing anything. To let one work with your tracker, database or repository, give it the
MCP server, connection or `write:` access on its *Definition* tab. Each comes with three [evaluation cases](evals.md), so you can
see how it does with the model you chose (`ranzip eval run translator`). The cases check for words and patterns: a pass is a
sign, not a proof.

## What an agent is made of

| Part | Meaning |
|---|---|
| `slug` | Its short name: lowercase letters, digits and dashes, up to 48. Never changes |
| `name`, `description`, `avatar` | What people see: an emoji and a colour, and [a picture](#its-picture) when you give one. The description (280 characters) is also what MCP clients see |
| `instructions` | Markdown, up to 50,000 characters. What it is told |
| `skills` | [Skills](skills.md) it can load, pinned by content hash |
| `tools` | Tool patterns it may use (`memory.search`, `math.*`) |
| `access` | Resources it may reach: `http:HOST`, `repo:OWNER/REPO[:write]`, `jira:KEY`, `chat:slack:#channel`, `db:NAME[:write]`, `code:python`, `mcp:SERVER`, `git:BRANCH[:write]`, `git-push:REMOTE/BRANCH`, `read:PATTERN`, `write:PATTERN`. The same words as the `--allow-…` flags. An entry brings the tools that use it: `read:` the `workspace.read`, `list` and `search` tools, `write:` `workspace.write` and `edit`, `exec:workspace` `exec.run`, `agent:` `agents.delegate` |
| `models` | `default` (a model, route, alias or `demo`) and `allowed` (`provider/model`, `provider/*`, `demo` or `*`; empty means any) |
| `limits`, `memory`, `agent_memory`, `params`, `expected_output`, `metadata` | Run limits, what memory it uses, whether it has memory of its own, output size and effort, a JSON Schema for the answer, free labels |

## Its picture

On the *Definition* tab (or while making an agent, or in the team dialog), under **Who it is**:

- **Choose a picture** takes a PNG, JPEG or WebP of up to 20 MB. You move and zoom it, and the app cuts a square and saves it
  256 pixels wide. **Use the emoji** takes the picture away again.
- Search the emoji by a word (*bug*, *money*, *write*), or paste any other into *Or type one*.
- The colour is the background of the emoji.

On the command line: `ranzip agent avatar writer --image face.png`, `--no-image`, `--emoji 🦊`, `--color ok`. Here the file is kept
as it is, so it must already be a PNG, JPEG or WebP of at most 256 KB and 1024 pixels on a side.

SVG is not accepted. What is inside the file decides what it is, not its name. An exported file carries the picture with it, as
`image: "data:image/png;base64,…"` under `avatar`; the app shortens that line on screen and copies it whole. Why it works this way,
and the limits, are in [ADR-0084](adr/0084-pictures-of-agents-and-teams.md).

## The agent file

An agent exports to one Markdown file: the definition as a header, the instructions as the body. The format is strict and
the output is deterministic, so a file can live in git and diffs are meaningful. `parse(render(x)) == x`.

```markdown
---
ranzip: agent/1
slug: calc
name: "Calculator"
description: "Does arithmetic."
avatar:
  emoji: "🧮"
  color: "info"
models:
  default: "demo"
  allowed: []
tools:
  - "math.evaluate"
access: []
skills:
  - "checklist@sha256:9d41…"
limits: {}
agent_memory: true
---

You calculate carefully.
```

`ranzip agent export calc [--version N] [-o FILE] [--with-skills DIR]` writes it. A skill named without a hash takes the library's
current version; a pinned skill must be in the library, which `ranzip agent import FILE --skills DIR` does for you from the folders
that `--with-skills` wrote. Unknown keys are refused, so a typo is not silently ignored.

## What it may do without asking

An agent's **access** says what it can reach. Its **permissions** say how often it stops to ask you before using it.

| Level | What happens |
|---|---|
| Only suggests (`suggest`) | Nothing that changes something runs: it is recorded as a proposal and the model is told. A read that would ask still asks |
| Careful (`careful`) | Asks before a tool that asks on every call or can change or remove data. What an agent without permissions does |
| Reads freely (`read_freely`) | Reads run without asking, those of a server too when it says they only read; changes still ask. What a new agent gets |
| Trusted (`trusted`) | Runs everything its access reaches without asking |

Exceptions name a tool or a prefix (`mcp.tickets.*`): `always_allow` runs without asking, `always_ask` asks every time, `never`
turns the tool off, so the model is not even told about it. `never` wins over `always_ask`, which wins over `always_allow`.

```
ranzip agent permissions calc                          show them
ranzip agent permissions calc --level trusted --never git.push --always-ask "mcp.tickets.*"
ranzip agent permissions calc --forget git.push        take a tool out of the exceptions
ranzip agent permissions calc --reset                  careful again, with no exceptions
```

In the agent file:

```yaml
permissions:
  level: read_freely
  always_ask:
    - "mcp.tickets.comment"
```

When an approval would not have been needed, [*approve and don't ask again*](permissions.md#approve-and-do-not-ask-again) writes
the exception for you, as a new version.

They apply wherever the agent runs: chat, *New task*, a task and a workflow. Some things no level loosens: a tool only a person may
approve (such as `memory.remember`), an approval rule of the policy, and the agent's access, which a level never widens. A hired
worker is held to the stricter of its level and the agent's; an agent asked by another is never freer than the one that asked; and
an [evaluation](evals.md) stays careful whatever the agent says.

**Think before you trust.** A *trusted* agent started by a webhook or a new ticket acts on text somebody else wrote, and nobody is
asked. *Reads freely* relies on what a server says about its own tools; ask for that server with `always_ask` if you would rather
check ([ADR-0083](adr/0083-agent-permissions.md)).

## Choosing what it may do in the app

On the *Definition* tab you give an agent what it needs without writing any of the words above:

- **How freely it works:** the four levels.
- **What this agent can do:** a few sentences, kept up to date while you change things: how many tools it reaches and how many run,
  ask, are only proposed or are turned off, with its servers, websites and folders. The answers come from the same policy that
  decides during a run, so the screen cannot promise something else.
- **Entries that will not work:** a server, an agent, a project or a connection that is not there, a server that is off, a tool
  still waiting for review, or text that cannot be read, each with the reason and **Remove**. What points at nothing gives nothing.
- **MCP servers:** a switch gives all of a server's tools, those added later too. **Choose tools** picks some of them and sets
  what each does: *as the level says*, *always allow*, *always ask* or *never*. Only tools you approved in
  [Integrations](mcp.md#using-a-server) are offered.
- **Ranzip tools:** click to give or take. **What happens with each** lists them with their exceptions, those a connection gives
  too.
- **Connections and resources:** websites, folders of the workspace, repositories, databases, other agents, code, Jira, chat
  channels, projects, git and the organisation. What you type is checked before it is added.
- **Advanced:** the same lists as text, one entry per line.

Opening a definition and saving it without a change makes no new version.

![How freely an agent works and what it can do](screenshots/agent-access-light.png)

## Versions

Saving never edits anything. It writes **version N+1**, and only when the content changed (the version's hash is the SHA-256 of
its canonical JSON). `ranzip agent versions calc`, `diff calc 1 2` and `rollback calc 1` show, compare and go back: a rollback
writes a **new** version that copies the old one, so nothing is lost. Every run records the agent, the version and the hash it
used, so you can always say which definition produced an answer.

An **archived** agent keeps its history and memory but does not run: not by name, not from a workflow or the MCP server, and not
through a team that lists it.

![Versions and what changed](screenshots/agent-versions-light.png)

## How an agent becomes a run

`ranzip run --agent calc "What is 17*23?"` (or the chat, or `ranzip.run_agent` over MCP) builds an execution:

1. **Model.** The one asked for, else the agent's default. It must match `models.allowed`. The router drops candidates outside the
   list, so a fallback can never leave it, and the runtime checks the model that actually answered.
2. **Instructions.** The agent's, plus an index of its skills (names and descriptions only).
3. **Grants.** The agent's tools and access, plus the skill tools. Flags on `run` and the New task form can only **narrow** this:
   what is allowed is allowed by both sides.
4. **Limits** are the smaller of the agent's and the request's; **memory** switches are on only if both are.
5. **Approvals** follow the agent's [permissions](#what-it-may-do-without-asking): without any, anything that changes something
   asks a person.

## Memory of its own

An agent has an **agent scope**: facts only that agent sees (`ranzip memory add "…" --scope agent:calc`, or the *Memory* tab). It
still sees global, project and conversation memory. *See it as a graph*, on that tab, draws it
([the memory graph](memory.md#the-memory-graph)). A run proposes a fact for itself with `memory.remember` and
`scope: "agent"`; a person approves every such proposal ([memory](memory.md)). Other agents and plain runs never see it.

### Learning from runs

*Learning from runs*, under *Limits and memory* on the *Definition* tab, chooses whether the agent also learns after its runs:
**Off**, **Suggests** (everything waits for you) or **On its own** (your own words are saved, what may come from outside waits),
and which model does it. New agents, drafts and templates learn on their own; an agent you already had stays as it was. In an
agent file it is `"learning": {"mode": "automatic", "model": "provider/model"}`, and importing a file that turns it on or
changes its model asks for `--accept-wider`. How it is protected, what it costs and how to take it back:
[memory that learns](memory.md#memory-that-learns).

## Chat

The *Chat* tab is a conversation with the agent: your messages, its answers as Markdown, each tool call as a card in the flow, and
an approval right where it is asked. While a model is still writing, the text appears as it arrives; when the step is stored it
replaces the draft. A conversation is a normal conversation, so *Continue* on a run opens it here.

![Chat with an agent](screenshots/agent-chat-light.png)

The list beside the chat is yours to tidy. The conversation in view (and any row under the pointer or the keyboard) can be
**renamed** (an empty name goes back to the first message) or **deleted**, and *Delete all conversations* clears the list.
Deleting a conversation deletes each of its runs as [any run is deleted](persistence.md#deleting-runs): the text goes, the cost
stays. What the agent had remembered from those runs stays too, unless you tick the box that forgets it.

## Archive or delete

**Archive** hides an agent from lists and pickers and keeps everything; the *Archived* filter of the gallery brings it back.
**Delete** removes the agent with its versions and evaluations, and first says where it is used: teams, workflows, agents that may
ask it and its place in the organisation (it is let go; while others answer to it, or it leads a department, deleting is
refused). Two boxes, off until you tick them, also delete its conversations (cancelling those still going) and forget what it
remembers. What its runs cost stays counted.

## Start a run from New task

The New task form has a **Run as** picker. With an agent chosen the form shows what the agent keeps (tools, access, skills,
limits) and the sections that can still be narrowed: the model (it must be allowed) and the memory switches. The run view shows
an **agent · vN** chip that opens the agent's chat.

## Agents that ask agents

An agent whose access has `agent:researcher` (or `agent:*`) can hand part of its work to that agent with the `agents.delegate` tool, several at once, and a **team** (a lead plus the agents it
may ask) is the shortcut for that. A child run gets only what both it and its parent may do, and what it spends counts against the parent. See [orchestration](orchestration.md) and [teams](teams.md).

## From the command line

```
ranzip agent list [--all] | show NAME [--version N] | create NAME … | duplicate NAME NEW [--name T] | edit NAME
ranzip agent draft "WHAT IT IS FOR" [--model M] [--local-only]
ranzip agent import FILE [--as NAME] [--skills DIR] [--accept-wider]
ranzip agent export NAME [-o FILE] [--with-skills DIR] | versions NAME | diff NAME A B | rollback NAME N
ranzip agent archive NAME [--undo] | remove NAME --yes [--conversations] [--memory] | add --template NAME [--as NAME] | templates
ranzip agent permissions NAME [--level L] [--always-ask T]… [--always-allow T]… [--never T]… [--forget T]… [--reset]
ranzip skill list | show NAME | import PATH | remove NAME | gc
ranzip eval add AGENT FILE.json | list AGENT | remove AGENT CASE | run AGENT [--model M]… | runs AGENT | show RUN | compare A B
ranzip run --agent NAME [--agent-version N] [--input JSON] [narrowing flags] "…"
ranzip list --agent NAME
ranzip conversation list --agent NAME | rename ID "New name" | rename ID --reset
ranzip conversation delete ID… [--agent NAME] [--stop] [--forget-learned] | delete --all --agent NAME --yes
```

`edit` opens the agent file in `$VISUAL` or `$EDITOR`; saving makes a new version, an unchanged file makes none.

## Over MCP

`ranzip mcp serve` always lists agents (`ranzip.agents`: name, description, default model, version, skills; never the
instructions). With `--allow-runs` it also offers `ranzip.run_agent {agent, prompt, input?, model?, wait_seconds?}`. A client's run
gets **only what the person allowed when starting the server**: `--allow TOOL`, `--allow-read`, `--allow-write` and
`--allow-access http:HOST` (any access entry), intersected with what the agent has. Approvals still wait in Ranzip; see [mcp](mcp.md).
