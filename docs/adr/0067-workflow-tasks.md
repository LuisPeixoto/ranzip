# ADR-0067: Workflows and tasks

Status: accepted (Phase 14). Amends [ADR-0033](0033-workflows-are-versioned-graphs-that-create-executions.md).

## Context

Work found by a workflow could not become a task, and a task could not start a workflow. The projects crate depends on the workflows
crate, so workflows cannot call it.

## Decision

- **A `TaskDesk` the workflows crate defines and projects implement**: make a task, read what changed after a place in a project's
  history, and whether a project is there.
- **A `task` step.** The project, assignee and lane are literals; only the title and description take values. The call is shown and
  approved like an action, and recovery after a stop asks before making it again.
- **Confirmation where it spends.** A step that makes a task *In progress* for an agent or a team starts a run: it is an unattended
  step that publishing must confirm, checked again at run time. A task that starts nothing is a local change and is made at once; a
  test run asks for either.
- **A `task_changed` trigger** that keeps its place in the project's history. A first look, and turning a workflow on, only note the
  place. At most 20 changes a beat; the rest wait.
- **No loops.** A task remembers the run that made it. Its runs carry that run in their metadata, so *Event* triggers ignore them; the
  trigger counts that run's chain, skips the workflow's own tasks, and the chain limit of four applies. A person moving such a task
  starts a new chain.

## Security review

- Data never chooses the project, who is assigned or the lane; a payload can only be words in a task.
- Starting work unattended is refused without a confirmation
  (`a_task_that_starts_work_needs_a_confirmation_to_run_alone_and_is_made_after_approval`).
- Loops that would spend without end are cut (`workflows_that_make_each_others_tasks_stop_at_the_chain_limit`,
  `a_task_a_workflow_made_runs_as_that_workflows_and_its_history_is_readable`).
- A burst of changes cannot start more than 20 runs a beat per trigger.
- Not covered: a task's title and description reach the assignee's prompt as data from the trigger's payload; the worker's level,
  tools and budget are what limit it.
