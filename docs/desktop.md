# The desktop app

![The approval card](images/ui-approval.png)

The desktop app is a Tauri 2 shell around the same engine the command line uses. The interface (Svelte 5) decides
nothing: it asks the engine and shows what comes back. Permissions, approvals and state live in Rust.

## What is in this version

| Area | What you can do |
|---|---|
| **Runs list** | Every execution, newest first, with its state and age. Updates on its own. [Delete](persistence.md#deleting-runs) one, several or every finished one |
| **New task** | Describe the activity, choose the tools it may use, optionally a workspace folder with read and write patterns, set a **budget**, a **time** and the most **steps** (an agent's limits can only be narrowed), and see what it will **probably cost and how long it will take** before you start |
| **Run view** | State, steps, tool calls, tokens and work time; the result or the failure; the timeline of events live |
| **Approval card** | The tool, the exact arguments, why you are asked, and a fingerprint of the call. Approve or refuse, with an optional note |
| **Controls** | Pause, resume and cancel |
| **AI models** | *Choose your AI*: a card for each provider with a button to connect it, and under it the steps for the one picked (open its keys page, paste the key, which goes straight to the system keychain, test and connect) beside three of its models with their prices per million tokens. The full list, with each model turned on or off, opens from there. **Other provider** connects to any service of the catalogue (a key, a variable, a command, or a cloud's own sign-in). Under *Advanced*: more than one account, backup routes, local servers, search by meaning, local models only and **Update catalogue**. A change is used from the next call on, without starting again |
| **Model picker** | In New task: the default, a route, an alias or a model, with a note when the conversation will be sent to the cloud |
| **Models used** | In the run view: the provider and model of every step, and any switch |
| **Memory** | What agents [learned](memory.md#memory-that-learns) and waits for you; [the graph](memory.md#the-memory-graph); facts and preferences (search, add, edit, *still true*, forget with the runs that used it listed); **Documents** (folders, sync with progress and Stop, files that failed, try a question); **Past work** (search, open the run) |
| **Context** | In the run view: the facts, earlier exchanges and document pieces the run was given, which search found each, and what each part of the request cost |
| **Continue** | On a finished run: start another run in the same conversation |
| **Embeddings** | In AI models, under *Advanced*, *Search by meaning*: choose the model, test it, see how much is embedded, embed everything, turn off. A cloud model needs a checkbox: your text is sent to it |

![The new run form](images/ui-new-run.png)

![Providers](screenshots/providers-light.png)

The same screen in the dark theme: [providers-dark.png](screenshots/providers-dark.png).

Memory, documents and embeddings (version 0.3) are shown in the [memory](memory.md) and [documents](knowledge.md) guides.

A proposal from a run to remember something has its own approval card: the sentence, where it applies and what it would replace. No
automatic mode approves it ([memory](memory.md)). New task has three switches (earlier runs of the conversation, remembered things and
past work, documents); every desktop run belongs to a conversation, and **Continue** reuses it.

## Integrations (version 0.4)

The **Integrations** screen has three tabs: **Connected** (your MCP servers, each card showing its live state, how many tools
are ready and how many wait for your review), **Catalogue** (a reviewed list with search and categories) and **Services and accounts**
(GitHub, GitLab, Jira, Slack, Discord, Postgres, SQLite, web APIs and webhooks, plus the code sandbox). Cards update as servers
start, stop and fail. A server's **drawer** has its tools (approve, turn off, and for a read-only tool *Ask first* or *Don't ask before using
it*), what changed since you approved a tool, its details and its logs; a server that needs a sign-in has a **Sign in**
button. Adding a server, connecting a service and importing from Claude Desktop, VS Code or Cursor are short guided flows; a
secret you type goes straight to the keychain.

![A server's drawer, with tools to review](screenshots/integrations-server-light.png)

**Files** can be given to a run (and to a message to an agent): the *Attach* button, `@` in the prompt (a menu of indexed documents and files of the workspace folder) or dropping them on the window. Each shows as a chip with its size,
and a file outside the workspace folder says so. They are checked when chosen (a private name, a credentials folder, more than 1 MB of text, 25 MB of PDF or 5 MB of picture, more than ten files; a PNG, JPEG, WebP or GIF is attached as a picture, [ADR-0107](adr/0107-images-in-messages.md)) and read again when the run starts; the run gets them as data, never as instructions, and gains no permission by it ([ADR-0049](adr/0049-files-attached-to-a-run.md)).
New run has a **Servers and services** card: pick MCP servers, databases (read-only unless you allow writes), code, and name
hosts, repositories, Jira projects and channels. Approval cards show what each kind of call would do: an MCP tool shows its
server and pinned definition, a database change shows highlighted SQL, a message looks like the message, a web request shows
its method, address and body, and code shows its source.

![An MCP tool waiting for approval](screenshots/approval-mcp-light.png)

Since 0.12 a local server's drawer shows its [sandbox](mcp.md#the-sandbox-of-a-local-server); what a server
[asks while its tool runs](mcp.md#what-a-server-may-ask-while-its-tool-runs) shows as a card in the run and in the Inbox; GitHub,
GitLab and Jira connections can be [signed in to](integrations.md#signing-in-instead-of-pasting-a-token); New task grants
[git](tools.md#git) in the workspace folder, and the approval of a commit or a push shows the diff; the workflow editor has the
*New ticket* trigger and the *Pull request* step; and *Settings › Other apps* builds the command that serves Ranzip to other MCP
clients.

<kbd>⌘</kbd>/<kbd>Ctrl</kbd> + <kbd>K</kbd> opens the search: it jumps to a screen, any task you asked for (old ones too) or a server, and
its first line, *Ask*, puts what you typed in a new task without starting it. See [MCP](mcp.md) and
[integrations](integrations.md).

Nothing is allowed by default. The form preselects the demo tools that need only a tool permission; the file tools start
off because they need a workspace. Tools that change things say **asks you first**.

Without a provider the app uses the built-in **demo model**. With a key under **AI models** the default becomes Anthropic's model; routes and extra servers come from `providers.toml` ([providers](providers.md)). The rest of the interface (agents, teams, workflows,
projects, the workforce, memory, documents, integrations and settings) is described in its own guide.

The look of the app is described in the [design system](design-system.md): Light (default), Dark and System themes, bundled
fonts and a component kit, shown on a Design system screen (<kbd>Ctrl</kbd>/<kbd>⌘</kbd> + <kbd>⇧</kbd> + <kbd>D</kbd>).

## Running it

```bash
cd apps/desktop
npm install
RANZIP_HOME=/some/throwaway/folder npm run tauri dev     # hot reload for the interface
```

Build an installer for your platform with `npm run tauri build`.

## Good to know

- **One program at a time.** The app locks the data folder, like the command line does. If the command line holds it, the
  app shows *"Ranzip could not start"* with the reason. Close the other program and start again.
- **Runs started elsewhere show up.** A run left waiting by `ranzip run … --approve never` appears in the list, and you can
  approve it here. It continues from its checkpoint.
- **Closing the window is not cancelling.** Work stops at its last checkpoint. It continues the next time Ranzip starts
  (the app runs recovery at start-up). A call that was running and cannot safely be repeated asks you first.
- **Data stays on your computer.** The app makes no network connections of its own. It uses a strict content security
  policy and only the dialog permission (to choose the workspace folder).

## How it is built

```
Svelte (src/)  ──invoke / Channel──►  Tauri commands (src-tauri/src/commands.rs)  ──►  Engine (ranzip-runtime)
```

- `src/lib/api.ts` is the only file that talks to Rust; its types mirror what the engine sends.
- `src/lib/stores/runs.svelte.ts` holds state as a rune-based class. Effects follow ids, not objects, because objects are
  replaced on every refresh.
- `src/lib/format.ts` turns states and events into words (pure, tested with `npm test`).
- Live events arrive through a Tauri `Channel`: first what is stored, then what happens, without gaps or repeats.

## Agents (version 0.5)

The **Agents** screen is a gallery of cards (face, name, what it does, version, model, skills) with **New agent** ([from scratch or
from a template](agents.md#make-one)), **Import a file** and **Add from templates** below. An agent has **Duplicate** in its header and a
page with six tabs:

| Tab | What it is for |
|---|---|
| **Chat** | Conversations on the left, the thread on the right: your messages, the agent's answers as Markdown, each tool call as a card, an approval right where it is asked, text that appears as it is written, and a composer (Enter sends, Shift+Enter starts a line) |
| **Definition** | The whole agent as a form: face or [picture](agents.md#its-picture), name, instructions, models, [what it may do](agents.md#choosing-what-it-may-do-in-the-app) (chosen, not typed), limits and memory. *Save* writes a new version, with an optional note |
| **Skills** | The skills it has (open any file), the library, import a folder, attach, detach, use a newer version |
| **Versions** | A timeline, what changed in each version, and *Roll back* |
| **Evals** | A cases-by-runs matrix (Pass or Fail in words), the checks and the grader's reasons for a cell, run and stop, and how many cases the last run fixed or broke |
| **Memory** | What only this agent sees, how it [learns](memory.md#memory-that-learns), what waits for you and its [graph](memory.md#the-memory-graph) |

![An agent's definition](screenshots/agent-definition-light.png)

**New task** has a *Run as* picker. With an agent chosen the form shows what the agent keeps and offers only narrowing: the model (it must be allowed) and the memory
switches. The run view shows an **agent · vN** chip that opens the agent's chat, and **Continue** on an agent's run goes back to that chat. The Memory screen can filter by
**Agent**, and ⌘K finds agents by name. Links in an answer open in your browser; only web and mail addresses open.

![The agent page in dark](screenshots/agent-chat-dark.png)

See [agents](agents.md), [skills](skills.md) and [evals](evals.md).

## Teams and trees (version 0.6)

**Teams** is its own place in the sidebar. The **Teams** gallery shows each team with the faces of its lead and members, and *Add from templates* installs the research desk.
A team page shows *How it works* (the lead, the agents it asks at the same time), the rule that members only get what the lead has, and the team's recent work; *Chat with the team* opens the
lead's chat in team mode, and the pencil edits the lead and members.

![The Teams gallery](screenshots/teams-light.png)

When an agent delegates, the chat shows a **delegation card**: "Asked 2 agents", a row per agent with its task, state, steps and a bar for its share of the cost, the live text of those
that are working, the answer of those that are done, and an approval inline when one needs you. The arrow opens that sub-run.

In the run view, a run that asked others (or was asked) has a **Work tree** card with state, steps, time and cost for each run; click one to open it. An approval asked below shows as
**Waiting in the tree** above it, answered with the same buttons. A sub-run has a *sub-run · level N* chip that goes back up. The run list shows root runs only, with a small
count of sub-runs, and **New task** lists the teams under *Run as*. ⌘K finds teams.

![The team page in dark](screenshots/team-page-dark.png)

For reviews: `RANZIP_START_VIEW` accepts `teams`, `teams:SLUG` and `teams:SLUG/chat[/CONVERSATION]` (and `@light` or `@dark`) besides the earlier screens.

See [orchestration](orchestration.md) and [teams](teams.md).

## The shell and the design system

The top bar says where you are (the screen, and inside something, what it is part of) and moves the window when dragged. For that the
window is granted `core:window:allow-start-dragging`, which lets the interface start moving its own window and nothing else.

The app follows the [design system](design-system.md) ([ADR-0113](adr/0113-a-guided-interface.md)). The sidebar starts with **New task**
(⌘N) and holds **Activity** and the **Assistant**, then **Automate** (Workflows, Projects), **AI team** (Agents, Teams, Workforce),
**Connect** (AI models, Integrations, Memory, Documents) and **Settings**, and shows only what has shipped. Its foot has the mark and the
version. The top bar has back and forward arrows (⌘[ and ⌘]), where you are when something is open, the search, *Connect an AI* or how many
tasks are running, the bell (what waits for you; nothing is approved from it) and the theme menu. **Activity** has three tabs: the *Inbox*,
*Work* and every run.

**Settings are chosen, not typed.** Models, costs, steps, periods, ports and limits are cards, pills, steppers and switches, and most are saved
as you choose them. Two things still ask first: the **Permissions** ceiling is saved only with *Save*, because it decides what runs without
asking, and turning on the deletion of old runs (or shortening its period) asks for confirmation, because `ranzip serve` applies it once a day.
The assistant's model cards offer only models that can be used now: *Free* and *Cheapest* come from the known price, *Most capable* from the
catalogue's tier.

**Home** is where the app opens. Write your request, choose who does it, the AI and how much it may spend, **attach** files if you like, and
press **Start**: the task gets the built-in tools that read, calculate and remember; files, git and everything connected stay off until you
allow them with **Permissions**, which opens **New task** with what you wrote and attached. Before the first task, Home offers ideas, a few
ready-made agents and three steps to get ready (an AI, an agent, your tools). After it, Home shows what waits for you (with the exact call),
the figures of the period (tasks, completed, average time, spend), the recent tasks and the spend per day.

**New task** is a form in numbered steps: what to do, who does it (when you have agents or saved workflows), what it may use, and the model
with its limits. Tools are switched by group or one by one; the folder is chosen with the system's dialog. The summary beside the form lists what
will ask for your approval, and holds **Start task** (⌘↵).

![The Inbox](screenshots/inbox-light.png)

- **Inbox** lists everything waiting for you, oldest first: tool approvals anywhere in a tree of runs (*Review* opens the run you started), what an [MCP server asks](mcp.md#what-a-server-may-ask-while-its-tool-runs) while a tool runs and servers whose tools or sign-in need a review.
- **Runs** is the list of runs you started, with filters and the cost of what agents started for them. **A run** has the stat row, the tabs *Work tree*, *Steps*, *Events*, *Context* and
  *Cost*, approvals on the right above a *This run* panel. **New task** starts from *Run as* (plain run, agent or team), shows what the run may use with a mark on what asks, says which
  provider receives the conversation, and summarises it under *Before you start*; ⌘↵ starts it.
- **Providers** lists providers with their state; one shows its key, its models and its routes. **Memory** has *To approve* (what runs proposed to remember), *Facts and preferences* and
  *Past work*; **Documents** is the folders Ranzip searches. **Settings** has General (theme, language, your data and the assistant),
  Permissions, History (how long finished runs are kept), Other apps (the MCP command and webhooks), Advanced (telemetry, web search) and
  About, with a box that finds a setting by name.

![A run and its tree](screenshots/run-tree-light.png)

For reviews, `RANZIP_START_VIEW` also accepts `inbox`, `runs`, `new`, `documents` and `settings`, and `memory:approve`. Where the app differs from the design system's screens, and why, is
listed in [design system](design-system.md#known-differences).

## Agents under your control (version 0.16)

**New agent** starts one [from scratch, from a description or from a template](agents.md#make-one). Runs, conversations, agents,
providers and workflows can be [deleted](persistence.md#deleting-runs); the dialog says what goes for good and what is kept.

![Starting a new agent](screenshots/agents-new-light.png)

![Deleting runs](screenshots/runs-delete-dark.png)

An agent's definition says [how freely it works](agents.md#what-it-may-do-without-asking), and the Memory screen draws
[the graph](memory.md#the-memory-graph) of what was learned.

![What an agent can do](screenshots/agent-access-light.png)

![The memory graph](screenshots/memory-graph-dark.png)

## Work (version 0.19)

**Work**, under Assistant in the sidebar, lists the work the agents do in rounds and opens one: its goal, money, time and rounds used, activities, rounds, journal, what it made and its envelope
([the guide](work.md)). A question or a spent envelope waits in a dialog, bound to the fingerprint that was shown; the Inbox and the bell count them. *See changes* shows the files and the patch
of one; **Deliver**, in the Review of a work, adds the branch to your repository after you read what was handed over and what proved it, and sends what you ticked from the outbox. Work started from a conversation also has a card under it. **Settings › Web search**
connects Brave Search or Tavily, with the key in the keychain. Conversations with the assistant can be renamed and deleted. A piece of work also has an
**Organisation** card: each agent's rank, class of model, responsibility and activities, and the last changes to the arrangement ([allocation](allocation.md#work-and-structures)).

## Requirements and screens (version 0.24)

- A **new system** shows a **Requirements and screens** card at the top of its work while it is not building ([the design](../design/components/ScreenWorkDesign/README.md),
  [the guide](requirements-and-screens.md)): the stages, what the team is writing and what it spent, and then the review, in tabs: the requirements, the screens with the index that links each
  requirement to its screens and a preview of the chosen one, the plan with the envelope proposed for the build, and the cost. **Ask for this change** sends your words to the team; **Start the build**
  is the only approval of the build, bound to the hash shown under it, and the text beside it says why it is not available.
- The **preview** runs no script and loads nothing from the internet: the app serves the screens itself, from `docs/screens/` of that work's copy only, through `ranzip-preview:`, into a frame with
  no access to the app ([ADR-0106](adr/0106-an-isolated-preview-of-the-screens.md)).
- **Attach**, under the assistant's message box, gives the next message files to read, such as notes for a new system.
- The plan card shows a `design_work` step as the summary of the interview, and a `start_work` marked as a small change says so.

## Review and permissions (version 0.23)

- **Review** is the card at the top of a piece of work, and the one place that decides what leaves the computer ([the design](../design/components/ScreenWorkReview/README.md)). It lists what changed, the problems found with their severity,
  the decisions agents above took when an agent asked them for access, and the **outbox**: the pushes, messages and calls that the work asked for and that were not made, each shown as plain text with the exact call behind a toggle.
  Tick what you want sent, then press **Deliver**. The confirmation says what will happen: the branch it adds to your repository, that nothing is merged, and how many items go out (none is fine). Each item then shows *Sent* or
  *Failed* with what the tool said. **Undo delivery** removes the branch again while it is still what was delivered; what was already sent is not taken back. An item that was being sent when the program stopped may already have gone out:
  it asks you, and is never sent again by itself. An Inbox item opens the Review for a finished work that still has something to send.
- The **envelope** card shows the mode (contained, manual, automatic or bypass), the crew's access and what may wait in the outbox. A plan that starts a work also shows the proposed **ceiling** under it.
- **Settings › Permissions** edits the ceiling: the most money, time, rounds, agents and disk, which kinds of access and which outgoing actions may be named, the websites, and whether dependencies may be fetched. Nothing is saved until
  you press *Save*; *Reset to defaults* only refills the form. While no ceiling is saved, the first plan that starts a work proposes one, and approving that plan saves it. A figure that the backend refuses is shown with its sentence.
- Limits: the Review reads the outbox when it opens and after each action, not live; the Inbox learns of an outbox from the twenty newest finished works. The guide is [orchestration](orchestration.md).

## The assistant (version 0.18)

The app starts on **Assistant**, a conversation that knows Ranzip and proposes **plans** you approve ([the guide](assistant.md)). The list of your
conversations is on the left, the thread in the middle, and each plan is a card: numbered steps in the order they will be applied, what it reuses,
what it cannot do, what it will ask you again and what you have to do yourself. **Approve plan**, **Refuse** and **Stop** answer the plan; a
step that asks again has its own buttons. An answer carries the fingerprint of the plan you are looking at, so a plan that changed meanwhile is
refused instead of approved.

![The assistant with a plan waiting for you](screenshots/assistant-plan-dark.png)

**⌘J** (Ctrl+J on Windows and Linux) opens the same conversation in a panel over any screen, and tells the assistant the name of the screen and
what is open on it, nothing more. The plans and steps that wait for you are also in the **Inbox** and in its count, and **Settings › Assistant**
chooses the model and the limits of one answer. The assistant has an entry in the command palette (⌘K).

For reviews, `RANZIP_START_VIEW` accepts `assistant`, `assistant:CONVERSATION` and a `+panel` ending that opens the panel (`assistant+panel`,
`runs+panel`), with `@light` or `@dark`.

## Text and languages

Every sentence a person reads is in one catalogue, `apps/desktop/src/lib/i18n/messages.en.ts`, and reaches the screen through `t("key")`; no component holds a sentence of its own. English is the source, and the fallback for any key
another language lacks. The app speaks **English, Português (Brasil), Español and 简体中文**, and follows the system's language until you choose one in **Settings › General**. A message is a sentence with `{placeholders}`, or its plural forms for a message that counts something (`{ one: "{count} task", other: "{count} tasks" }`, chosen by the language's own plural rules, so a language with three
forms only needs its own). Money, numbers, percentages, dates, times, weekdays, lists and sizes go through `fmt` (`Intl` in the active language), never through a hand-written helper, and a duration or a relative time is a message too (`format.min`, `format.hMin`).

```svelte
<script lang="ts">
  import { fmt, t } from "../i18n/index.ts";
</script>
<p>{t("runs.count", { count: runs.length })} · {fmt.usd(run.cost_micros)}</p>
```

- **Adding text:** add the key to `messages.en.ts` (a key that does not exist is a type error), use it, and run `node tools/check-text.mjs`, which fails on any sentence written in a component or a helper: text between tags, the attributes a person reads (`aria-label`, `title`,
  `placeholder`, `label`, `hint`...), the text of a toast in a handler, and prose in a script. A real exception goes in the lint's `ALLOW` list with its reason (the catalogue itself, SVG path data, the design-system showcase).
- **A test keeps the catalogue honest:** every message is used somewhere (no dead sentences), a message with plural forms has `other` and only plural categories, and the pseudo-locale touches every message.
- **The pseudo-locale `en-XA`** shows each sentence accented and about 40 % longer (`[Çáñçél···]`), so a layout that cuts a longer language, and any text that skipped the catalogue, is plain to see. Turn it on with `localStorage.setItem("ranzip.locale", "en-XA")`
  and reload, or build with `VITE_START_LOCALE=en-XA`.
- **The language is read once, when the app starts,** and a change reloads the window (runs carry on: the engine is in the program, not the window); nothing is reactive, so any module may call `t` while it is being set up. The system's language is answered with the closest the app has (`pt-PT` with Português (Brasil), `es-MX` with Español, `zh-Hans-SG` with 简体中文), and Traditional Chinese is not answered with Simplified.
- **Languages** ([ADR-0089](adr/0089-languages.md), [translating](translating.md)): each is two files, `messages.<code>.ts` and `backend.<code>.ts`, typed so that a missing key does not compile, and `node tools/check-translations.mjs` (CI) checks the same keys, placeholders, plural forms, copied `` `commands` ``, the glossary and that a translation was not made from older English. Portuguese counts nothing in the plural (`0 tarefas`).
- **Chinese uses the system's fonts** (PingFang SC, Microsoft YaHei, Noto Sans CJK SC); none is shipped. Text is never slanted for it.
- **On macOS** the menu bar is written in the language, and file dialogs and the menu of a text field follow it the next time the app opens (it writes its own language preference, only for a bundled app, and only removes one it wrote).
- **Errors have codes.** A failed command rejects with `{ code, args, message }`; `errorText` writes the sentence from `reason.<code>` and shows the English `message` for a code it does not know. The list of codes is generated from the backend (`crates/ranzip-core/reasons.json`) and a test compares it with the catalogue. Validation sentences travel as English under the codes `invalid`, `missing` and `message`, and the interface writes them in the person's language where it shows them.
- **What the backend says** (validation, why a call waits for approval, what it would do, why a run failed) is recognised in `lib/i18n/backend.en.ts`, a table generated from the Rust sources, and written again by `said()`; English stays exactly as it came ([ADR-0088](adr/0088-translating-what-the-backend-says.md)). After writing or changing such a sentence, run `node tools/backend-sentences.mjs`; CI fails when the table is stale.
- **The text was moved by a program** ([ADR-0040](adr/0040-interface-text-and-error-reasons.md)), so its keys and some placeholder names (`value`, `value2`) are mechanical. Phase 17 read every message with its context, turned the pieces of a sentence into whole sentences with named values (`Rich` draws the marked parts), and put what was not text (classes, selectors, key names) back in the code.

## Projects (version 0.8)

*Projects* sits in the Work group of the sidebar: the projects as cards, and in a project the board (drag with the pointer or the keyboard), the list, the timeline, the deliverables and the
history, with the task in a drawer. Tasks that need you appear in the Inbox, a run a task started links back to it, and ⌘K finds tasks by key and title. The app keeps tasks moving while it is
open. See [projects](projects.md). `RANZIP_START_VIEW=projects` also accepts `projects:KEY`, `projects:KEY/list|timeline|deliverables|history` and
`projects:KEY/OPS-38`.

## Workforce (version 0.9)

*Workforce* sits in the Organisation group of the sidebar: the org chart (you at the top, who answers to you below), a list and the activity of the workers, with the selected worker's panel (figures, autonomy
dial, what it did this week, its budget). A worker has a page with its figures, autonomy, schedule, open tasks and week; *Hire a worker* and *Org settings* are modals. The Inbox lists what the workers did
that is worth a look. See [workforce](workforce.md). `RANZIP_START_VIEW=workforce` also accepts `workforce:list`, `workforce:activity`, `workforce:SLUG` and
`workforce:SLUG/page`.

## Allocation (version 0.21)

- **Workforce › Allocation** is a tab of the Workforce screen. At the top, *Choosing models* holds the policy: whether models are chosen by the work,
  the models of each class (Economy, Standard, Advanced), the most a task may reach, the advanced cap for a week, and whether a task is tried again on a
  stronger model and how many times. Each setting has a short hint.
- Below it, the usage ledger for a period of 1, 7 or 30 days, grouped by agent, team, project, work, activity, model or provider: spend and calls,
  how each model did on each kind of work (right the first time, tried again, average cost), and where a cheaper class did as well, with an estimate of
  what that would have saved.
- **Rank and class badges** show on the org chart and on the worker's page and panel. On a worker's page, **Rank and models** sets its rank, class of
  model and preferred model. *Automatic* means Ranzip decides from the rank, and a preferred model must be one its agent allows.
- **The plan card** of a policy change shows the change as a step that asks you, like any other plan step ([assistant](assistant.md)).
- The guide is [allocation](allocation.md). Its limits apply here too: a proxy for quality, averages for savings, and translations that have not been read by
  native speakers.

## Workflows (version 0.7)

*Workflows* sits in the Work group of the sidebar. It has the list (what starts each workflow, its last 14 runs, version, state and an On switch), the editor (palette, canvas,
inspector, versions, runs, test run and publish) and the run view (the canvas with the state of every step and the card of the step that waits). Waits for a person also appear in the Inbox, New
run can run a workflow (*Run as › Workflow*) or save a run as one (*Save as workflow*), a run started by a workflow links back to it, and Settings › Other apps turns webhooks on. The app hosts the
triggers while it is open. See [workflows](workflows.md).

