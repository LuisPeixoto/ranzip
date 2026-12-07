# ADR-0056: Starting a workflow when a ticket is created

Status: accepted (Phase 12). Builds on [ADR-0034](0034-the-workflow-host-and-triggers.md).

## Context

Webhooks need the service to reach this computer, which it usually cannot. People want a workflow to start when an issue is
opened in a repository or a Jira project.

## Decision

- A **New ticket** trigger names a service (GitHub, GitLab, Jira), a repository or project written in the step, how often to
  look (5 minutes by default, at least 1) and an optional condition.
- While the app (or `ranzip serve`) runs, the host looks with the connection's credential (GitHub's public issues work without
  one). The **first look only marks where to start**.
- GitHub is asked with the last `ETag`, so an unchanged list costs nothing; GitLab with `created_after`; Jira with a
  `created >= -Nm` query scoped to the project.
- The cursor is kept per trigger in the workflow store (a new key per watched project), so no database migration is needed. A
  ticket starts a workflow once, at most 20 tickets a look.
- Rate limits and server errors wait as long as the service asks, doubling up to an hour; a broken connection is tried again
  after 15 minutes. Looks run beside the host's beat, so a slow service does not delay schedules.

## Security review

- The ticket's title, body, author and labels are **other people's text**. They arrive as trigger data, bounded (8 000
  characters), never as instructions; an agent step that reads them must treat them as untrusted, and actions still ask unless
  confirmed when publishing. A published unattended step must not let them choose where it writes (HTTP hosts and pull request
  repositories are written in the step).
- The Jira query holds only a checked project key; issues of other projects are dropped even if returned.
- Reading is the only thing a look does; it uses the person's connection, which they chose in the step.
- Tried against mock services (`crates/ranzip-integrations/tests/watch.rs`, `crates/ranzip-workflows/tests/host.rs`).

## Consequences

- Tickets created while nothing runs are found at the next look (except with GitHub when more than 50 appeared meanwhile).
- Editing a trigger's project starts it afresh.
