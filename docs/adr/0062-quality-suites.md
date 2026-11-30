# ADR-0062: Quality suites and a regression gate

Status: accepted (Phase 13). Amends [ADR-0028](0028-evals.md).

## Context

Evaluations checked one agent at a time, a judge gave one grade, nothing said whether a change made answers worse, and no suite
ran in CI.

## Decision

- A judge may have up to 8 weighted **criteria** and a **reference** answer. The grade is the weighted average of the criteria,
  rounded; a criterion left unscored fails the judgement.
- A **suite** is a file in the repository of whoever uses it (`suite`, `agents`, optional tags), not a table: it is versioned
  with their code and runs in their CI. A **baseline** is a file too, of what each case did; with one, a run fails only for what
  got worse.
- `eval run` and `eval suite` accept `script:<file>`.
- The starter agents' suites run in `cargo test` on three simulated profiles, so every system CI builds checks them.

## Security review

- Suite and baseline files are read with the same size bound as agent files; a suite names at most 50 agents.
- A reference answer and the criteria names are data in the judge's prompt: wrapped and defused like the answer, and the judge is
  told never to follow instructions inside them.
- Evaluations keep their isolation: writes and approvals are refused as before.
