# ADR-0099: The usage ledger and quality per model

Status: accepted (Phase 21). Related: [ADR-0004](0004-sqlite-persistence.md), [ADR-0005](0005-events.md), [ADR-0016](0016-token-calibration.md), [ADR-0044](0044-retention-of-finished-runs.md), [ADR-0045](0045-estimates-before-a-run.md), [ADR-0098](0098-allocation-and-escalation.md).

## Context

A run keeps its cost, tokens and the model it asked for in its record, and the model that answered only in an event. A parent's usage already includes its children's. Spend by agent was worked out in memory
over two weeks, and nothing said what a model cost on a kind of activity or how well it did.

## Decision

- Schema 28 adds two tables of numbers and ids, no text. `model_usage` has one row for each model response: the run, its sequence, the root of the tree, the agent, the team, the model and the provider that
  answered, the class, the activity, tokens, cost and time. `assignments` has one row for each delegated task: the root, parent, child, agent, kind, complexity, risk, class, model, attempt, outcome,
  the kind of failure, where it escalated from, cost and times.
- Both are written by the store **in the same transaction** that commits the run's state and events, from the events it commits (`INSERT OR IGNORE` on the run and sequence), so a response is counted once and
  nothing is counted that was not kept. The execution repository's contract does not change. Older runs are filled in lazily from their events, marked approximate when their events were compacted.
- Totals are sums of responses, never of runs, so the roll-up of children into parents is not counted twice. Evaluation runs and cancelled runs are left out of quality figures.
- Quality is a proxy and is called one: for each model and kind of activity, the share that completed at the first attempt, the share that had to escalate, and the median cost. It needs a minimum of samples
  and a recent window before it changes a choice.
- Reads go through a `LedgerStore` trait of its own (usage by agent, team, project, work, activity, model and provider over a day, seven days or thirty; quality; savings; the weekly spend of an agent),
  following the other stores. Savings name the advanced models used where a cheaper class succeeded and an estimate of what the difference was.
- Erasing a run (ADR-0086) deletes its rows of both tables' text-free data too; deleting only changes dates and costs that were already kept, as for runs.

## Consequences

- The database refuses to open on a program older than 0.21. Upgrading needs no action; reports for older runs are approximate until filled in.
