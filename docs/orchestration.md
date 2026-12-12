# Orchestration

An [agent](agents.md) can hand part of its work to other agents. A run that does this is the **parent**; the runs it starts are
its **children** (sub-runs); together they are a **tree**. Nothing here is a new kind of run: a child is an ordinary
[execution](runtime.md) with its own steps, tools, approvals, events and result. What orchestration adds is a way to ask, a way to
wait without holding a worker, and rules that keep a tree inside what the person allowed. The design is in ADRs
[0029](adr/0029-delegation-and-waiting-for-children.md), [0030](adr/0030-budgets-permissions-and-approvals-down-the-tree.md)
and [0031](adr/0031-teams-and-the-handoff-format.md); the survey that led to it is
[research/orchestration-landscape.md](research/orchestration-landscape.md).

![A run and the agents it asked](screenshots/run-tree-light.png)

## Asking: the `agents.delegate` tool

A parent delegates with one tool call. The model decides when; the person decides who may be asked, with an `agent:` entry in
the agent's access (`agent:researcher`, or `agent:*`) or by running a [team](teams.md).

```json
{"tasks": [
  {"agent": "researcher", "task": "Find three sources on how async runtimes schedule tasks.",
   "expected_output": {"type": "object", "properties": {"sources": {"type": "array"}}},
   "context": ["The post is for beginners."], "files": ["docs/*.md"]},
  {"agent": "writer", "task": "Draft a friendly introduction."}
]}
```

| Field | Meaning |
|---|---|
| `agent` | The agent to ask (its slug). Required |
| `task` | What to do, in words. Required |
| `input` | Structured input for the task (any JSON) |
| `expected_output` | A JSON Schema the child's answer must satisfy. The child runs with it as its output schema, so a wrong shape is rejected and retried like any answer, and `structured` carries the parsed result |
| `context` | Short notes the child should know. They are part of its task, not of a conversation |
| `files` | Workspace patterns the child may read. They can only narrow what the parent can read |
| `weight` | How large its share of the parent's remaining budget is beside the other tasks, from 1 to 10 (default 1) |
| `limits` | Inside a piece of work only: `steps` (1 to 1000) and `tool_calls` (1 to 10000) this task may use, when its share is too small or too large. Never more than the delegating run has **left**, so nothing is spent twice; money, tokens and time stay the share's ([ADR-0103](adr/0103-permissions-without-interruption.md)). A request over what is left is refused with what to ask for |
| `kind` | What kind of activity it is: `plan`, `research`, `code`, `review`, `write`, `operate` or `other`. Optional |
| `complexity` | How hard it is: `low`, `medium` or `high`. Optional |
| `risk` | How much a wrong result would cost: `low`, `medium` or `high`. Optional |
| `activity` | The id of the activity of the piece of work this task is for. Optional |

`kind`, `complexity`, `risk` and `activity` help Ranzip choose a model that is enough for the task and no dearer. They are enumerations, and they
decide nothing about what the agent may do. See [allocation](allocation.md).

A call takes **1 to 8** tasks and runs them **at the same time** (fan-out). The parent then waits for all of them (fan-in).

## Waiting without holding a worker

A parent that waits for its children does not keep a worker. The engine has a fixed number of workers; if a parent held one
while its child needed one, a few nested parents would use them all and nothing would move. Instead:

1. The runtime checks the call like any other (grants, arguments, approval), then asks the planner to turn each task into a run.
2. It creates the children with a key made from the parent, the call and the position (`delegate:{parent}:{call}:{i}`), so a
   restart never makes the same child twice.
3. It marks the call `delegated`, writes a checkpoint and moves the parent to **`waiting_for_children`**. Only then are the children
   started, and the parent's worker is released.
4. When every child has finished, the engine writes their results into the call, adds their usage to the parent's, and queues the
   parent. It resumes from the call: the model sees the results as the answer of `agents.delegate`.

What the parent receives, one entry per task:

```json
{"results": [{"agent": "researcher", "version": 2, "task": "…", "state": "completed", "answer": "…",
              "structured": null, "steps": 3, "tool_calls": 2, "cost_micros": 5120, "child_id": "…"}]}
```

A child that **failed or was cancelled is reported, not raised**: the parent's model reads `state` and `error` and decides what to do
(ask again, ask someone else, answer with what it has).

An entry can also carry `model` and `class` (the model the child ran on, when it was chosen by allocation), `attempts` (when the task was
tried more than once), `failure_kind`, `escalated_from` and `not_escalated`. See [choosing a model](#choosing-a-model-and-trying-again).

If Ranzip stops while a parent waits, recovery looks at its children: it starts the ones the stop left unstarted, settles the parent
if all of them are finished, and otherwise leaves the parent waiting while each child recovers on its own. A sub-run that was never
started and whose parent is over is cancelled. A parent has no time limit of its own while it waits: each child is bounded by its
limits, and a child that waits for a person (an approval, or a pause) waits for that person.

## What only gets smaller down the tree

A child can never do more than the run that asked it ([ADR-0030](adr/0030-budgets-permissions-and-approvals-down-the-tree.md)).

| What | Rule |
|---|---|
| Permissions | The child's grants are its own agent's grants **intersected** with the parent's. An agent that is allowed to use `http:example.org` on its own still cannot use it for a parent that cannot |
| Who may be asked | The parent's `agent:` entries (or its team's members). Asking an agent that is already above in the chain (a loop), an archived agent, or one the parent may not ask is refused with a reason the model sees |
| Models | A child may use only what its own list **and** the list of the run that asked it both allow, so the list of the top of the tree holds at every depth, for routing and for [sampling](mcp.md) too. Two lists that share nothing stop the delegation, and every model the child could be routed to must also be allowed by the parent. Within those lists, [allocation](allocation.md) may give a child a model other than its agent's own |
| Budget | The parent's **remaining** cost, tokens and tool calls are split among the children of one call by each task's `weight` (1 to 10, default 1); when they cannot give every child something, the call is refused. A child that passes its share first takes what its **finished** siblings did not spend, up to its agent's own limits ([ADR-0058](adr/0058-adaptive-budget-shares.md)). Steps and active time are the smaller of the child agent's limit and what the parent has **left** |
| Roll-up | When children finish, their cost, tokens, model calls and tool calls are added to the parent, and the active time of the longest of them (they run side by side). A limit that is passed stops the parent at its next step |
| Memory | A child's memory switches are narrowed by the parent's. A child has no conversation |
| Evals | A run made for an evaluation passes that on to its children |

| Guard | Limit |
|---|---|
| Depth | 3 levels below the root |
| Tasks in one call | 8 |
| Runs below one root | 32 |

## Choosing a model, and trying again

With allocation on (the default), a child may run on a model other than its agent's own: the cheapest class that is enough for its task, chosen
from the lists above. The rules are in [allocation](allocation.md#how-a-model-is-chosen).

A child that fails in a way a stronger model can change (an answer its check rejected too many times, a tool that keeps failing, or running out of steps or tool calls) is
**tried again once** on the next class, with the same limits narrowed from the parent and the failure message quoted to it as data. The
policy allows up to two tries by default (four at most). Outages, refusals, limits of cost, tokens or time, and cancels are never tried again.
The failed attempt keeps its cost in the parent's total, and `execution.child.escalated` records the new attempt
([events](events.md)).

## Shared notes

Agents working on one task can leave notes for each other: give the lead and its members the tools `scratch.list`, `scratch.read`
and `scratch.write` (a child only has what its parent has). The notes belong to that tree of runs alone, show in the run view, and
go with its record ([ADR-0059](adr/0059-a-notebook-for-a-tree.md)). A write must name the version it read, so one agent never
overwrites another unseen; a tree holds up to 64 notes of 8 KB, 256 KB in all.

## Approvals rise to the root

A sub-run that needs a person (a write, a connection, a memory) stops, and **so does the root**: the tree is waiting for you. You do
not have to find the sub-run.

- In the **command line**, `ranzip run` shows the request with the agent that asked and answers it in the same terminal when
  `--approve ask` is used. Otherwise it exits with code 3 and `ranzip approve ROOT` or `ranzip deny ROOT` answers the one that waits.
- In the **app**, the run view shows a **Waiting in the tree** card for each approval below, and the agent's chat shows it inside the
  delegation card, next to the sub-run that asked. The answer is recorded on the sub-run, bound to the call it names, like any other.

## Stopping

Cancelling the root cancels every run below it, from the top down, and the children's records say so. Cancelling a child on its own
only cancels that run; the parent receives `state: "cancelled"` for it and carries on. What the cancelled runs had spent is still added to their parents, up to the root, so nothing is left out of the totals. A cancel that arrives while a run is still
handing work over is not lost: its children are not started, and any that were created are cancelled with the rest.

## Seeing a tree

- `ranzip tree RUN` prints the tree from the top (any run in it will do), with state, steps and cost. `ranzip show` lists the sub-runs and
  the run each one belongs to, and `ranzip list` shows root runs only (`--all` shows everything, with `↳` before a sub-run).
- The run view has a **Work tree** card with state, steps, time and a share of the cost for each run; click a run to open it.
- The chat shows each delegate call as a card: who was asked, what each is doing right now, and each answer.

![A team chat with a delegation card](screenshots/team-chat-light.png)

## Events

A tree adds these events to the parent's history: `execution.waiting_children`, `execution.child.started`, `execution.child.settled` and,
when a task is tried again, `execution.child.escalated` ([events](events.md)). Each child has its own full history; `ranzip run --follow` merges them, marking the
lines of a sub-run with `↳` and its agent.

## What it does not do

- Children do not talk to each other directly. They may leave [shared notes](#shared-notes), which a sibling reads when it chooses to.
- A sub-run borrows only what siblings that already **finished** left; while they all run, a heavy task has its weighted share.
- Plain runs (no agent, no team) cannot delegate: the index of whom to ask is part of an agent's instructions.
