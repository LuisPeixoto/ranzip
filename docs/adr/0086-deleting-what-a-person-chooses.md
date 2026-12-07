# ADR-0086: Deleting what a person chooses

Status: accepted. Adds to [ADR-0044](0044-retention-of-finished-runs.md).

## Context

A person could not delete a run. Retention removes or compacts old runs by age, and deleting an agent leaves its runs. A test run with
a pasted secret, a conversation that went wrong or a month of experiments stayed for ever.

Removing the rows outright, as retention's *delete* does, changes what the product says it spent: the spend of a day, a worker's week and
a project's budget are sums over runs. A person who tidies a list should not free a budget by doing so.

## Decision

- **Deleting empties the run and keeps a row.** The row keeps the ids of the tree, the state, the times, the usage, the cost, the agent
  or team and the model. Everything a run said or read goes: request, instructions, attached files, answer, failure text, grants and
  workspace paths, events, checkpoints, tool calls, approvals, recall snapshots, its record of past work, the shared notes of its tree, and
  its text inside what *other* runs recalled. The row is marked `erased` (schema 23).
- **Lists leave erased rows out; totals count them.** `ListFilter` hides them by default, and the filter used for sums includes them.
- **The whole tree goes together.** Only a run somebody asked for can be chosen.
- **What is still going or still needed is left whole, with the reason:** a run that has not finished, one a running workflow, a task's
  run in progress or a report being written still needs, and a sub-run. *Stop and delete* cancels first. Before deleting, tasks and
  reports read what their finished runs answered, so a deliverable is not lost.
- **A conversation that loses its last run loses what was remembered for that conversation only**, and its name. Memories of an agent,
  of the project or of everything stay, unless the person deleting a conversation ticks the box that forgets what was remembered
  from its runs. Memories a person typed are never taken that way.
- **The text leaves the file, not only the tables.** Every connection to the database overwrites what it frees (`secure_delete`),
  the one that writes runs included, since each step of a run rewrites it; the search indexes are optimised and the write-ahead
  log is truncated after a deletion. Files written by earlier versions may still hold old copies in their free space, so the
  database is rewritten once on the first start (schema 25).
- **A deleted run cannot be replayed**, and the recorder of past work and the recall snapshot do nothing for it, so a job that was
  queued cannot bring its text back.

## Deleting workflows and their runs

- **A run of a workflow** goes with what it ran (its agent and team runs, deleted as above), its waits and the runs its steps
  started in other workflows. Its row stays without content (schema 24), for the budget of its period and so that the event
  that started it does not start it again.
- **A workflow** goes with its versions, runs, waits, trigger state and webhook deliveries. The agent runs it made keep their
  cost rows, so spend does not move. Its own budgets go with it, since there is nothing left to spend them.
- **All or nothing.** A run that is still going, a child another running workflow waits for, or an agent run that something
  still needs keeps everything, with the reason. *Stop and delete* cancels the workflow's runs first.
- **Other workflows that name a deleted one** (a *Run a workflow* step, an *After a workflow* trigger) are not edited; the
  person is told which they are.

## Deleting an agent

- **The question says where it is used** (teams, workflows, agents that may ask it, its place in the organisation) and what it
  holds (conversations, memories of its own).
- **Its conversations and memory go only when asked**, as ADR-0026 said: two choices, off by default. Memories of other scopes
  stay, whichever run they came from.
- **A worker is let go first**, with the organisation's own rules: while others answer to it, or it leads a department, nothing is
  deleted.
- **References are not edited.** A team, a workflow or an agent that names it keeps the name and says it is missing, so that
  nothing quietly gains or loses access.

## Deleting an evaluation run

- **The runs its cases made go with it**, like any other run; what they cost stays. The comparison and the figures that read
  past evaluations no longer see it.
- **One whose cases are still going is refused**: it is cancelled first. A record left `running` by a closed app has nothing
  going and can be deleted.
- **A late write does not bring it back.** After it is first saved an evaluation only updates its record, and one that finds
  it gone starts no more of its work.
- **A run waiting for a provider's batch can be deleted.** Its verdicts are then never collected, and the provider may still
  bill the batch; both are said before.

## Removing a provider

- **Everything kept for it goes:** accounts and their secrets, the key under its name, command approvals and listed models, then its
  settings. A secret that cannot be removed stops the removal and is reported.
- **A built-in provider is listed as removed** in `providers.toml` (`removed`), since it exists without being written there.
- **References are cut, never widened:** its candidates leave the routes, and routes and aliases with nothing left are removed. The
  policy's allow and deny lists are not edited: emptying an allow list would allow every provider. Agents are not edited either; the
  person is told which ones use it.
- **Who can:** a person, in the app or on the command line, after a confirmation (`--yes` when there is no terminal). No tool or agent
  can.
- **Tests:** an allow list naming only the removed provider still refuses the others; nobody else's accounts or keys are touched; a
  command approved before has to be approved again; without a yes nothing changes; no secret is printed.

## Security review

- **Who can delete.** A person, in the app or with `ranzip delete`. No tool, no agent and no server offers it, so a model cannot cover its
  own tracks.
- **What is lost on purpose.** The record of what a deleted run did, including who approved what. That is what the person asked for; the
  row left behind still says that a run happened, when, and what it cost.
- **Limits.** A deletion cannot reach copies outside the data folder (a backup, what a provider or an outside service received), what a
  task or a project already took as a deliverable, or what was exported. The documentation says so.
- **Tests (refusals first):** a run that waits, a sub-run, a run a workflow, a task or a report needs, an unknown id and another tenant's
  run are left whole; a marker in a prompt, a record of past work, a conversation memory and another run's recall is absent from the
  database file and its log afterwards; a total over the period is unchanged.

## Consequences

- Spend, budgets and the numbers of a worker are the same before and after.
- An erased row is small, and stays until retention in *delete* mode removes it, if a person turned that on.
- A program older than 0.16 cannot open the database (schemas 23 and 24).
