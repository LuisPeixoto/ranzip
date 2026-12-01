# ADR-0068: A project's own lanes

Status: accepted (Phase 14). Amends [ADR-0036](0036-projects-and-tasks-are-records-that-create-runs.md).

## Context

Every board had the same four columns. Teams want columns of their own ("Ideas", "Ready", "QA"), but the rules that start and stop runs,
ask for reviews and count work are written over four states.

## Decision

- **The state stays the truth; a lane is how it is shown.** A project may list up to 12 lanes, each with the state it counts as. A task
  keeps its state and, optionally, a lane; the lane counts only while it is of the task's state, otherwise the task shows in the first
  lane of its state. No rule that changes a state needs to know about lanes.
- **Every state keeps at least one lane**, so a run can always send its task to Review and so on.
- **Editing lanes never changes a state**, so it can never start or stop a run.
- Triggers, task steps and the manager's tools speak states.
- Schema 21 marks records that an older program cannot read.

## Consequences

A lane-only move is its own history line. Removing a lane loses which tasks had been in it, not the tasks.
