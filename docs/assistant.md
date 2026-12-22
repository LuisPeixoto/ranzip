# The assistant

The assistant is a conversation that knows Ranzip. You say what you want in plain words ("set up a team that reviews every pull request",
"put my pending tasks in order of priority"); it reads what already exists, and when something has to change it writes a **plan**.
You read the plan, and you approve it, refuse it or ask for changes. The platform then applies exactly what you approved.

The assistant never changes anything itself. It has no tool that writes: it can read, and propose. The reasons are in
[ADR-0090](adr/0090-the-assistant-and-its-plans.md); this page is about using it.

## Where it is

| Where | What |
|---|---|
| **Assistant** (the start screen) | The list of your conversations, the conversation, the plans in it and the box to write in. |
| **⌘J** (Ctrl+J on Windows and Linux) from any screen | The same conversation in a panel, which also knows which screen you are looking at. |
| **Inbox** | The plans and the steps that wait for you, with the other things that wait for you. |
| `ranzip assistant` and `ranzip plan` | The same, from a terminal ([command line](cli.md#ranzip-assistant-prompt---conversation-id---model-m---local-only---attach-file)). |
| `ranzip mcp serve --allow-assistant` | The same, from another tool ([MCP](mcp.md)). |

The screen the assistant is told about is the name of the screen and what is open on it (an agent, a run, a project), and nothing
else: no text from the screen, so nothing that was written there can speak to the assistant.

![The panel on ⌘J](screenshots/assistant-panel-light.png)

It needs a model. The **AI** choice under the message box picks who answers, at any time; **Settings › Assistant** has the same choice and the limits of one answer (up to 100 model steps and a
cost, US$ 0.50 until you change or remove it; a model with no known price gets no default limit); until a model works, the screen asks you to choose one, or to connect one ([providers](providers.md)). On the command line the model is
`--model`, else the `assistant.model` setting, else the `default` alias.

![A plan: what asks you again, what only you can do, and Approve plan](screenshots/assistant-plan-dark.png)

![A plan that was applied](screenshots/assistant-done-light.png)

## Work

For a goal that is real work (a change to a repository, an investigation, a piece of research), the assistant proposes one **`start_work`** step with the smallest envelope that does it; read
[work](work.md). Approving the plan is approving the envelope (money, time, rounds, agents, what they may reach, the crew, what may wait in the outbox and the ceiling it proposes when you have none). A work the assistant writes is `contained`, and that is the only approval it
needs: nothing asks again when it starts ([ADR-0103](adr/0103-permissions-without-interruption.md)). A work in another mode is a sensitive step that asks on its own. It also has `continue_work`, `extend_work` (always asks) and `stop_work`, and it reads work with `works.list` and `works.get`.

For a **new system** it does not propose `start_work`. It interviews you in plain words, at most three questions a message, until the users, their roles, the data, the rules, what is left out and
whether there are screens are clear, reads the files you attach, and proposes **`design_work`** with that summary: approving it confirms the summary and starts the requirements and screens, not the
build ([requirements and screens](requirements-and-screens.md)). While you review them, a change you ask for becomes a **`revise_work`** step. For a small change to something that exists it proposes
`start_work` and says so; a `start_work` for software in a folder with nothing committed is refused unless it is marked `skip_design`, which the card shows. The work cards sit under the conversation that started
them.

## Conversations

Hover a conversation to **rename** or **delete** it; *Delete all conversations* is under the list. Deleting removes its runs and its plans, and is refused while one of its plans is being
applied. The list is grouped by the store over every run, so a long conversation keeps its first question as its title.

## Asking and planning

Ask what you like. Questions are answered from what the assistant reads: agents and their instructions, teams, workflows, projects,
tasks, workers, integrations, providers, runs (and why one failed), what waits for you, the plans it made before, memory and
documents. Everything it read is shown under the answer, so you can see what it looked at.

Ask for a change and the answer ends with a **plan**:

- **What it will do**, step by step, in the order it will be applied, each step in plain words.
- **What it reuses.** It looks for what exists before making anything, and a plan that makes what already exists is refused
  before you see it. The plan lists what it reuses.
- **What it cannot do yet** (inviting people, daily budgets, a marketplace, and the other [limits](#limits)), as text, never as a button.
- **What it will ask you separately**: the steps that ask again (below), marked.
- **What you have to do yourself**, for example signing in to an integration, with a button that opens the right screen. A secret
  never passes through the assistant: it cannot take a password or a key, only send you to where you give one.

A plan has 1 to 60 steps. A conversation has one open plan: when the assistant proposes another, it **replaces** the open one, and
the card of the old one says so. To change a plan, write what you want changed; you never edit the plan by hand.

## Approving

| You can | What happens |
|---|---|
| **Approve plan** | The platform applies the steps in order. The approval is bound to the fingerprint (hash) of the plan you were shown: if anything differs, it is refused. |
| **Refuse** | Nothing happens; the plan stays as a record. |
| **Ask for changes** | You write in the conversation; the assistant proposes a new plan that replaces this one. |
| **Stop** | While a plan is being applied: the steps not yet started are skipped. What was done stays done. |

Approving takes **you**: a click on the card, a typed answer in a terminal, or, from another tool, your yes to a question Ranzip asks you
through that tool. The assistant cannot approve its own plan, and there is no "always allow" for plans.

### What still asks you again

Approving a plan covers the steps it lists, **not these**. Each one waits for its own answer, shown on the card, in the Inbox and
in the Inbox count of the sidebar, and is bound to its own fingerprint:

| It asks again when a step | Because |
|---|---|
| deletes or archives something | it cannot be taken back |
| gives an agent access that writes or reaches outside, tools that can change things, or a higher level | it widens what runs without you |
| rewrites the instructions of an agent that acts without asking | those words are trusted |
| adds an MCP server or any connection | it reaches outside |
| starts a run, runs a workflow or moves a task to *In progress* | it spends |
| turns on a workflow that starts by itself | it runs with nobody watching |
| hires a worker above *Ask*, or with a budget | it may act, or spend, alone |
| changes how models are chosen, or gives a worker a rank, class or model | a stronger model costs more |

Ranzip works this out from the step itself, never from what the assistant says about it, and works it out again when the step is
about to be applied: a step that became sensitive since you approved the plan asks first. A step you refuse is skipped, and so is
every step that depends on it; the rest goes on.

## What it can do

Everything is a step of a closed list of operations, each applied by the same service the screens use: agents (from scratch or from a
template), teams, workflows (a draft, then publishing and turning on), projects and tasks (priorities, owners, dependencies, due dates,
moves, comments), workers (with their rank, class and preferred model), the policy that chooses models for delegated work ([allocation](allocation.md)),
catalogue MCP servers, facts to remember, runs, and deleting what you chose to archive first. A piece of work can be started with an arrangement of
its agents (a `structure`), as [work](work.md) describes. The list, with
what each one asks again for, is generated from the code in [what the assistant can do](assistant-capabilities.md); a test fails when it
falls behind, so a new capability cannot reach Ranzip without the assistant knowing it.

A step can use what an earlier step makes ("the team made in step 2"), so one plan can set up a whole team of agents, the team, a workflow
and its first tasks.

## Following up

Ask "what is running?", "why did it fail?", "what is blocked?" or "what did you do this week?". The assistant reads the plans and the
runs, with the reason a run failed, the tree under it and a report of the period. A plan being applied shows each step's state as it
moves: waiting, applying, done, failed, skipped or needs you. A plan that stops on a failure says which step, why, and what was done
before; ask for a correction and it proposes one.

If the app closes while a plan is being applied, opening it again takes the plan up where it was: a step is written as being applied before
it is, and on the way back the platform checks whether what it was making already exists before doing it again, so nothing is made twice.

## Examples

These five are run, scripted, in the tests ([testing](testing.md#the-assistant)).

1. **A team for a SaaS product.** "Set up a team to build a SaaS": agents from templates, the team, a project and the first tasks.
   Agents with access that reaches outside ask again; the rest is covered by your approval.
2. **Review every pull request.** An agent from the code-reviewer template and a workflow with a trigger and that agent. Turning it on asks.
3. **Put the pending tasks in order.** Changes to priority, owner and dependencies of tasks that exist; no sensitive step.
4. **Watch repositories every day.** A workflow on a schedule that runs agents which look at repositories and open pull requests; the
   access that writes to a repository, and turning the schedule on, ask again. Signing in to the integration is a step for you.
5. **Add a security agent to the review.** One agent, an edit to the team and an edit to the workflow, as a new draft that you publish.

## Limits

- The assistant is a model, and it can be wrong: read the plan, not only its summary. The text of each step is written by Ranzip from the
  structured step, never from the assistant's words, so what you read is what will be applied.
- It cannot invite people or share work, set daily budgets, use a marketplace, change the program's settings, make a connection that needs
  a password or key, review the tools of an MCP server, delete projects, or edit skills and evaluations. It says so in the plan.
- A plan has at most 60 steps; its text is limited (title 120 characters, summary 2,000, a step's reason 300) and so is its size
  (64 KB for a step, 512 KB for the plan). Ranzip keeps up to 2,000 plans: past that, the oldest plan that is over is dropped to make room, and with 2,000 still open a new one is refused.
- A conversation has one open plan at a time.
- Conversations cannot yet be renamed or deleted ([#163](https://github.com/LuisPeixoto/ranzip/issues/163)); a run of the five examples with a
  real model is tracked in [#161](https://github.com/LuisPeixoto/ranzip/issues/161).
- It reads everything in Ranzip that you can read, including the instructions of agents. Over MCP, think before turning it on
  ([MCP](mcp.md)).

## How it works

A conversation is a series of ordinary runs of a built-in agent, so the history, cost, limits and cancelling are the ones of any run. Its
instructions and its tools are written in code, `crates/ranzip-assistant`, and cannot be edited: **read tools** (`platform.describe`, the
lists and details of each area, runs and their failures, the inbox, plans, a report, the organisation with its ranks and classes, and the usage
ledger) plus `memory.search`, `knowledge.search` and
`plan.propose`. Text that came from people, models or other tools comes back to it wrapped as untrusted data and bounded by items and bytes.

`plan.propose` validates the plan (a closed list of typed operations, references between steps, no duplicates of what exists, a workflow passes
its own checks, access and models are real, sizes are bounded) and stores it in the `plans` table with a fingerprint. If the plan is not valid
the assistant gets a sentence that says why, and tries again. The executor then does only what the table says, in dependency order, writing
each step's state before and after. See [ADR-0090](adr/0090-the-assistant-and-its-plans.md) for the decisions and the security review, and
[ADR-0091](adr/0091-the-capability-catalogue.md) for the catalogue.
