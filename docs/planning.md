# Architects and the plan

Before anything of a [new system](requirements-and-screens.md) is built, architects close its design: the API, the data model and a list of small
tasks, each with who does it, what it waits for and how to know it is done. You review it with the requirements and the screens, and **Start**
approves all of it. The decisions behind this page are [ADR-0111](adr/0111-architects-and-plan-before-code.md) and
[ADR-0112](adr/0112-project-link-and-replanning.md).

## Who designs

| Your system | Architects |
| --- | --- |
| Small (up to 8 users, roles, data and rules in the summary) | `chief-architect` alone |
| Medium (up to 24) | also `data-architect` and `backend-architect`; `frontend-architect` when it has screens; `security-architect` with two roles or more |
| Large | all of them, with `product-architect` |

The chief coordinates the others and decides their disagreements. They are ready-made agents; you can change their instructions like any agent's.
They are added to your agents when you do not have them.

## What they write

| File | What it holds |
| --- | --- |
| `docs/architecture/decisions.md` | Decisions `D1`, `D2` …, each with its owner and the files it is based on; the conflicts and who settled them; the assumptions |
| `docs/architecture/api.md` | A table of endpoints `A1` …: method, path, input, output, errors, requirements; or why there is no API |
| `docs/architecture/data-model.md` | Entities `E1` …, each with its fields: name, type, required, rules |
| `docs/architecture/tasks.json` | The tasks `T1` … |

Ranzip checks them before you see them: each decision's files were read by its owner, every acceptance criterion, endpoint and entity belongs to
a task, whoever uses a contract waits for the task that provides it, there is no cycle, and no task is bigger than 60% of what its owner may do in
one run (steps and tool calls), with at most 8 files, 6 acceptance criteria, 12 requirement criteria and 6 endpoints or entities of its own. A change planned after Start does not measure again a task that is built and stays as it was. What is missing goes back to the team.

## Your review

The **Plan** tab of the review, and `ranzip work review`, show in plain words:

- **Who does what**: each agent, what it may reach, and its tasks with what they wait for and when they are done;
- the size of the plan and, when the models have a price, its expected cost;
- **API and data**, **Assumptions** and **Decisions**.

Ask for a change in your words. *Only how it is built* (`ranzip work revise --plan`) sends it to the architects alone; the review then marks what
changed.

## The build

The build follows the tasks. An agent is asked for one task at a time, its owner's, only when what it waits for is done, with the contracts it
uses and provides. The tasks are on a [project](projects.md) board, made for the work or the one you named, and the work moves them; while it does,
they do not move by hand. The coordinator does not write the product itself: it changes only `docs/`, a task is done only after a run of its owner
wrote it, and the work is handed over only with every task done. A task that turns out too big for one run is split by the architects; a split that keeps its criteria, contracts and
owner needs no new approval.

```sh
ranzip work plan 01JX…      # the tasks, their state and their task on the board
```

## Changing what is being built

```sh
ranzip work replan 01JX… "Filter the tickets by priority"
ranzip work plan 01JX…                             # the change, the tasks it touches and its hash
ranzip work replan-approve 01JX… --hash 9c2e…
ranzip work replan-drop 01JX…                      # leave the plan as it was
```

The same is on the work screen (**Plan**), and the assistant can propose it as a step you approve. The architects plan the change without running
anything. Only the tasks it touches wait; the others go on. You see the contracts and decisions as they were and as they will be, the tasks, the
size and cost and what the work has left, and nothing of it is built until you approve it. A task already done is never changed: a change that
needs one adds a task, and a contract a done task built changes when that new task builds the change. While a change waits, the work is not handed
over. A paused work stays paused; continue it for the change to be planned or built.

These commands need you at a terminal. MCP clients can read the tasks of a work and cannot ask for, approve or drop a change.

## Limits

- The checks read structure, not whether a design is good. Read it.
- The size of a task is what the architect expects; one can still be too big, and is then split.
- The expected cost is what a step of this work has cost so far, times the steps of the tasks; free models show none.
- A change after Start is for works built from a plan. A work started without requirements has none: start a new work for the change.
- Translations of the new screens have not been read by native speakers.

## Troubleshooting

- **The review says the design is not ready.** The team is told what is missing and fixes it; when the work stops, the note says why.
- **“A change to the plan waits for the person”.** Approve it or drop it before the work can be handed over.
- **A task cannot be delegated.** It waits for another task, or a change holds it; `ranzip work plan` shows which.
- **A task will not become done, or the work is not handed over.** Its owner has to have run it and written its files; a model that answers
  with a plan and writes nothing is asked again. After several rounds without progress the work stops and asks you.
- **A task on the board will not move.** Its work moves it; stop or finish the work, or change the plan.
