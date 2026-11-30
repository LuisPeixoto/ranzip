# ADR-0058: Shares by weight, and borrowing what a sibling left

Status: accepted (Phase 13). Amends [ADR-0030](0030-budgets-permissions-and-approvals-down-the-tree.md).

## Context

A call's budget was split equally among its tasks. A hard task stopped at its share while an easy one beside it had spent a
fraction of its own, and the rest was only given back to the parent when all of them had finished.

## Decision

- A task may carry a `weight` from 1 to 10 (default 1). Tool calls, tokens and money are split by weight; steps and time are not
  split, as before.
- A sub-run that passes its share of tool calls, tokens or money first looks at what its **settled** siblings of the same call
  did not spend, minus what has already been borrowed from it. If that covers what it needs, it adds it to its own limits and
  goes on (`execution.budget.extended`); it takes at most half of what is spare, or exactly what it needs when that is more.
- It never passes its agent's own limits: the run records them as its `ceiling`.
- The sub-run does the borrowing itself, in its own commit, under one lock of the engine. Nothing outside a run writes to it, so
  there is no new source of conflicting writes.
- What was borrowed is stored on the run (`borrowed`), part of the run's document; no migration.

## Security review

- The weight is the model's, and only moves shares **within** what the parent has: the shares never add up to more than is left,
  and a call where a task would get nothing is refused. A property test checks the sum for every weighting.
- Borrowing only moves what settled siblings did not use, so a call's sub-runs together stay within what they were first given.
  Permissions, steps and time are untouched.
- A run without a ceiling (a plain run, or a root) never borrows.
- Concurrent borrowers are serialised by the engine. A data folder has one engine at a time.
