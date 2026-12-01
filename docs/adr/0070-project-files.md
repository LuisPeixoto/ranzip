# ADR-0070: A project as a file

Status: accepted (Phase 14). Amends [ADR-0036](0036-projects-and-tasks-are-records-that-create-runs.md).

## Context

A project could not be backed up, shared or moved to another computer.

## Decision

- **`project/1`**, in the shape of the workflow file: settings, lanes and tasks, with dependencies by number, links and repeats. What
  runs produced and cost stays behind.
- **A new project, all or nothing.** The whole file is checked (strict keys, lanes, titles, dependencies, cycles, repeats, limits)
  before anything is written; an existing key needs another.
- **A file is untrusted.** Nothing in it starts a run: tasks are written without a run request and without history events, so no task
  trigger sees them. Assignees and a manager that do not exist here are replaced by you, and said before importing.

## Security review

Refusals are tested: unknown keys, another format, a dependency outside the file, an empty title, a taken key, and that nothing is
left behind (`a_project_goes_to_a_file_and_back_without_runs_and_without_starting_any`). Not covered: the words of an imported task
reach an agent's prompt when you start it, as any task's do.
