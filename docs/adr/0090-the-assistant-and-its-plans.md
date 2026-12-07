# ADR-0090: The assistant and its plans

Status: accepted (Phase 18). Builds on [ADR-0052](0052-runs-and-approvals-over-mcp.md), [ADR-0083](0083-agent-permissions.md) and
[ADR-0086](0086-deleting-what-a-person-chooses.md).

## Context

Ranzip had tools for everything: agents, teams, workflows, projects, workers, integrations, memory. A person set them up screen by
screen. Phase 18 puts a conversation on top: say what you want, and it is arranged. A model that can create agents, give them access,
connect services and start runs is also the most dangerous thing the product could contain, because what it reads (the instructions of an
agent, a task, the answer of a run, a web page) is text that anyone may have written, and a model cannot tell that text from the person.

The platform already had the pieces for safety: approvals bound to the hash of a call, tools only a person may approve, grants that only
shrink down a tree of runs, and untrusted text wrapped as data. What it lacked was a way to let a model *propose* a change that a person
can read as one whole, and that the platform then applies without the model.

## Decision

**The assistant reads freely and writes only through a plan a person approved.**

- The assistant is a built-in agent whose instructions and tools are written in code (`ranzip-assistant`). A person chooses its model and
  the limits of one answer (Settings › Assistant). Its tools are fixed: **read tools** over every area, `memory.search`,
  `knowledge.search` and `plan.propose`. It has **no tool that writes**, so no text it reads can change anything by itself.
  The tools that agents read tasks with are not among its tools, because they bring the board up to date first, which can start a run.
- A **plan** is a list of 1 to 60 steps. A step is a variant of the closed enum `Operation` (create, update, archive and delete agents,
  teams, workflows and tasks; projects; workers; a catalogue MCP server; a fact to remember; a run; "needs you"). A step may point at an
  earlier step's result (`{"step": n}`), resolved when it is applied. The plan is validated, stored with a canonical SHA-256 and shown to
  the person, with its text written by Ranzip from the structured step, never taken from the model's prose.
- **Only a person approves.** `Decision {approve, hash, by, automatic}` is refused when it is automatic, when `by` is empty or when the hash is
  not the plan's. The desktop answers from a click that carries the hash on screen; the command line needs a terminal and has no `--yes`; MCP
  needs `--allow-approvals` and asks the person through the client with the whole plan ([ADR-0052](0052-runs-and-approvals-over-mcp.md)).
- **An executor, not the model, applies it**, step by step in dependency order, through the services the screens use. Before a step it works
  out again what is true now, and writes the step as *applying*; after, its result. The model is not in the loop.
- **Sensitivity is decided by code**, from the step and the state of the platform, never from the plan: deleting or archiving; access that
  writes or reaches outside, tools that can change things, a higher level; rewriting the instructions of an agent that acts without
  asking; adding a server; starting a run; moving a task to *In progress*; turning on a workflow that starts by itself; a worker's autonomy
  or budget. A sensitive step waits for its own answer, bound to its own hash (`decide_step`), after the plan was approved. Approving a plan
  does not cover it. A template that brings access or a level asks as if it were written out.
- **Not recreating what exists.** `plan.propose` refuses to make what already exists (same slug or key) and says to use an `update_*` or to
  list it as reused. The plan shows what it reuses.
- **What Ranzip cannot do** goes in the plan as text (`not_possible`), never as a control. Secrets never pass through the model: a missing
  sign-in becomes a "needs you" step with a button to the right screen.
- One plan is open per conversation. A new proposal in it marks the old one *replaced*, and approving one that was replaced is refused.
- **Interfaces.** Desktop: the Assistant screen (the start screen), the panel on ⌘J, plans and steps in the Inbox. Command line:
  `ranzip assistant`, `ranzip plan …`. MCP (`--allow-assistant`): `ranzip.assistant`, `ranzip.plans`, `ranzip.answer_plan`. All are thin
  over `ranzip-assistant`.
- Plans live in the `plans` table (schema 26): the whole plan as JSON with its status, a revision for optimistic writes, and indexes by
  conversation and status.

## Security review

Reviewed as the guidelines ask for anything touching permissions, tools, agents, approvals and execution
([section 6](../engineering-guidelines.md#6-security-and-privacy)). Every refusal below is tried in a test, not only the success.

- **Injection.** The assistant has no write tool, so an instruction planted in an agent's description, a task, an answer or a web page can
  at most make it *propose* something, which a person reads in full. Text from people and tools reaches it wrapped as untrusted data, and the
  screen it is told about is a name and an id, never text from the screen. Tried: planted instructions in each place and a model that obeys
  them (`crates/ranzip-assistant/tests/scenarios.rs`).
- **Approval cannot be forged.** Automatic, anonymous, wrong-hash and stale (replaced) decisions are refused by the model of the plan itself,
  not by each interface, so a new interface cannot forget the check. The assistant has no tool to decide. Through MCP the client's word is
  not the person's: `ranzip.answer_plan` exists only with `--allow-approvals`, asks the person with the whole plan, and a plan longer than 4,000
  characters can only be refused there; sensitive steps are never approved through MCP.
- **What is approved is what was shown.** The hash covers every field of every step. The text that describes a step is built from the
  structured step, and control, hidden and reordering characters are written out in the terminal and in MCP questions, so a step cannot
  disguise itself. A plan that was replaced while the person was reading is refused, not applied.
- **Widening is its own question.** Because sensitivity is a table in code with tests for each row, a model cannot ask for "a small change"
  that widens access without a second yes; and it is worked out again when the step is applied, so a workflow that was turned on in the
  meantime makes an edit to its agent ask.
- **Nothing runs twice.** A step is written as *applying* before it is; a program that ended meanwhile finds that out on `recover` and checks
  whether what the step would have made is there (the resource by its name or key, a task by its words, a run by the events it left) before it does anything again. Tried with a repository
  that fails the Nth write, before and after it, and with the program ended between a step and its result.
- **Delegation and tools stay narrow.** The runs a plan starts use the grants of the agent they name, which only shrink down a tree. A
  plan cannot name a tool or a model that is not there. Runs started over MCP carry `client=mcp`, and a client sees and answers only
  the conversations its server started (`--allow-read-runs` reads, never writes).
- **Bounds.** 60 steps, 64 KB a step, 512 KB a plan, text lengths, 40 reused and 20 not possible, at most 2,000 plans a tenant, read tools bounded by
  items and bytes before they are serialized, and a limit of steps and cost for one answer.
- **Data.** A plan holds what the person approved: agent instructions and task text, which can be private. It is stored in the data folder like
  every other record, and read tools never return a secret because the platform holds none in the records they read.

### Left by design, and why

These were found in review and chosen, not forgotten. The ones with a gap carry an issue.

- The runtime wrapper around untrusted text is the real boundary against injection; the wording of the instructions is only a help.
- `runs.tree` loads the whole tree of a run before bounding what it returns, so a very large tree is read in memory.
- A report's cost counts a child run once it has settled, so a run in progress is not in it.
- `remember` asks nothing beyond the approval of the plan: the person reads the fact in the plan, and it is a fact, not an instruction.
- Past 2,000 plans the oldest plan that is over is dropped; with 2,000 open, a new one is refused with the reason.
- A step is read, changed and written with the stored revision, and the window between the read and the write is a few milliseconds. The
  same is true of turning a workflow on and of starting a run from a plan. A person's own click in that window gets a clear refusal.
- `create_task` after a crash finds its task by title and description, so two tasks made by hand with the same words in that window could be taken for one.
- Quitting the app while a plan step is in hand waits for the step, without a limit of its own.
- The plan's "behind" (what a step waits for) is computed when the plan is read, so a card can be a moment behind the state.
- Clicking the sidebar while the panel is open closes the panel first, and acts on the second click.

### Not verified, each in an issue

- A real model has not driven the five examples ([#161](https://github.com/LuisPeixoto/ranzip/issues/161)); the tests use scripted models.
- ⌘J on Windows ([#159](https://github.com/LuisPeixoto/ranzip/issues/159)), the panel in an end-to-end scenario
  ([#158](https://github.com/LuisPeixoto/ranzip/issues/158)) and 960 × 600 in every language ([#162](https://github.com/LuisPeixoto/ranzip/issues/162)).
- The list of conversations reads the newest 500 runs ([#160](https://github.com/LuisPeixoto/ranzip/issues/160)).

## Consequences

- A person can ask for a whole setup in a sentence and read exactly what will be made before it is, and nothing outside what was approved
  happens, whatever the model read.
- A model that proposes a bad plan costs a retry and a sentence of explanation, not a change.
- A new operation needs an `Operation` variant, a row in the sensitivity table and in the catalogue ([ADR-0091](0091-the-capability-catalogue.md)),
  a service call in the executor and tests for each; the checks that fail when one is missing are the point.
- Plans that have been applied are a record of what the assistant did and who approved it.
