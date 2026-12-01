# ADR-0072: An org chart from a file

Status: accepted (Phase 14). Amends [ADR-0038](0038-workers-are-records-over-agents.md).

## Context

An organisation had to be built worker by worker, and could not be moved to another computer.

## Decision

- **`org/1` JSON**, exported and imported, and **a CSV with fixed columns** for charts written by hand.
- **Preview, then apply exactly that.** The preview carries a fingerprint of the planned writes; applying computes the plan again and
  refuses when it differs, so a person cannot approve one thing and get another.
- **All or nothing.** Every row must be valid, the rules of the organisation must hold for the whole result, and the writes are one
  transaction checked against each worker's revision.
- **Only add and change.** Nobody is removed; agents and teams are never created.

## Security review

A file is untrusted and can widen what workers may do, so the preview lists every change of level, budget, *still asks* list, time and
manager flag. Refusals tested: an unknown agent, a report freer than its manager, unknown keys, another header, a changed
organisation between preview and apply, and nothing written after any of them. Size, row and field limits apply before parsing.
