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
  nothing is counted that was not kept. The execution repository's contract does not change. Older runs are filled in by the migration itself, from their events, and marked approximate: a run whose events were compacted before the upgrade has none to give.
- Totals are sums of responses, never of runs, so the roll-up of children into parents is not counted twice. Evaluation runs and cancelled runs are left out of quality figures.
- Quality is a proxy and is called one: for each model and kind of activity, the share that completed at the first attempt, the share that had to escalate, and the median cost. It needs a minimum of samples
  and a recent window before it changes a choice.
- Reads go through a `LedgerStore` trait of its own (usage by agent, team, project, work, activity, model and provider over a day, seven days or thirty; quality; savings; the weekly spend of an agent),
  following the other stores. Savings name the advanced models used where a cheaper class succeeded and an estimate of what the difference was.
- A person's erase of a run (ADR-0086) takes from the ledger everything that says what the run was part of or for (work, project, activity, kind, complexity, risk, where a retry came from) and keeps the numbers, as the run keeps its own, so spend and budgets do not move. Deleting a run entirely (retention) deletes its rows.
- What the ledger keeps from a run's metadata is checked on the way in: ids are letters, digits and a few separators of bounded length, words are the enumeration's own, counts are bounded. Run metadata can be set by whoever starts a run, so it is never trusted. Spend charged to an agent's weekly budget is that of the trees it started (the agent at the top of the tree), while a report by agent groups by the agent that made each call; the two differ by design.

## Consequences

- The database refuses to open on a program older than 0.21. Upgrading needs no action; reports for older runs are approximate until filled in.
