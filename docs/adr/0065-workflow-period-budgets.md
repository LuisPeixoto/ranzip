# ADR-0065: A workflow's budget per period

Status: accepted (Phase 14).

## Context

A workflow's budget limited each run, not how often it ran: a schedule or a webhook could start runs that each stayed inside their
limit and together cost any amount.

## Decision

- **`period_budget`** in the definition: an amount per day, week (from Monday) or month, in the computer's zone.
- **Measured when a run starts**, from the workflow's own runs that started in the period: an ended run counts what it cost, a
  working one the limit it was given. The new run's budget is the smaller of its own and what is left. A gate keeps two starts from
  taking the same money.
- **Nothing left: nothing starts.** A run asked by hand or a test run is answered with the reason. A trigger records one failed run
  per period, so the stop is visible without filling the list.
- No new table: the runs already hold what is needed.

## Consequences

A run waiting days for a person holds its limit for as long; a period budget without a run budget lets one run work at a time. A run
that crosses into the next period counts where it started. The money of a sub-workflow counts in the child's period budget and, inside
the parent's run, in the parent's.
