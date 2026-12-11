# ADR-0101: Problems with a life

Status: accepted (Phase 22). Related: [ADR-0092](0092-work-and-its-rounds.md), [ADR-0100](0100-installing-packages-inside-the-envelope.md).

## Context

A piece of work kept a problem as a round number and a sentence, written only by the platform when a round failed. A build that finds and fixes dozens of problems needs to say which one is critical, who has it, why it happened,
what fixed it and how that was shown, and it must not be possible to close one by saying so.

## Decision

- A problem has a number in its work, a severity (critical, high, medium, low), an owner (an agent), a status (open, investigating, fixed, verified, wont_fix), a cause, a fix and a retest. The record is part of the work's stored JSON,
  and every new field has a default, so earlier records read as medium, open, with nobody on them. There is no migration.
- The coordinator records and changes them with the tool `work.problem`, which only it has (the same reserved right as the other `work.*` tools). An agent below it reports what it found in its answer, and the coordinator records it.
- A status is not a word to be said. `fixed` needs a fix, `wont_fix` needs its reason, and `verified` needs a retest: the call id of an `exec.run` of the round that ended by itself with exit code 0 and ran **after** the fix was said. The service reads
  the command and its exit code from its own record of the run (the same reader that checks the proof of a deliverable); what the model says about the call is not used. Changing the fix takes the proof away.
- When the list is full a closed problem goes first. The coordinator is shown every problem still to deal with and the last five that are closed.

## Security review

- The tool is reserved and checks the right on every call, like its siblings. It takes no path, command or address, only text that is stored as data and shown to later rounds inside the record, which the coordinator already reads as data.
- The refusals are tested: a problem that does not exist (and number 0, the platform's own old notes), a status that needs a fix, a retest, a call that is not the round's, a retest that ran before the fix, and an unknown field.
- A model can still record a problem as low or leave it open. The records say what it said; the audit report (see the guide) lists every problem not verified, so that is visible to the person.

- **The list is bounded, and what blocks a hand-over is not dropped.** A work keeps at most 100 problems. A review found that the oldest was dropped when the list was full even if it was an open critical one, which hid it from the check that stops a hand-over. A closed problem goes first, then an open low one, then an open medium one; an open critical or high problem is never dropped, and when only those are left the new problem is refused. Numbers are one more than the highest kept, so the number of a dropped problem can be used again.

## Consequences

- A report can say how many problems were found, how severe, who had them and which were proved fixed.
- Problems are per work. Linking them to a project's tasks is a later step.
