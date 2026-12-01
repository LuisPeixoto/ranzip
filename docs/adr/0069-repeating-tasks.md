# ADR-0069: Repeating tasks

Status: accepted (Phase 14). Amends [ADR-0036](0036-projects-and-tasks-are-records-that-create-runs.md).

## Context

Weekly reports and routine checks had to be typed again each time, or built as a workflow.

## Decision

- **The task keeps the schedule; each time makes a copy.** The same schedule shapes as workflow triggers, with the same time zone rules.
- **A copy starts nothing.** It goes to the first Backlog lane, so a schedule never spends money by itself; starting work on a
  schedule is a workflow's job, with its confirmations and budgets.
- **Missed times are counted, not made up** (the rule of workflow schedules), and an archived project is skipped.
- **At most once.** The next time is written (against the task's revision) before the copy is made, so two processes cannot both make
  it, and a stop in between loses that one instead of making two.
- Looked at every 15 seconds by the host that keeps tasks moving.
