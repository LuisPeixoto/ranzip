# ADR-0023: Ranzip as an MCP server, read-only by default

Status: accepted (Phase 4), amended by [ADR-0052](0052-runs-and-approvals-over-mcp.md)

## Context

People want Claude Code, Cursor or another MCP client to use Ranzip's memory and documents.

## Decision

- `ranzip mcp serve` speaks MCP over **stdio** in both eras (the server side of ADR-0018's detection: a request with modern `_meta`
  is served statelessly; `initialize` selects legacy).
- Default tools: `memory.search`, `knowledge.search`, `history.search`, over the **reader** (no data-folder lock, so it works while
  the desktop app is open), scoped by `--tenant` and `--project`.
- `--allow-runs` adds `ranzip.run`, `ranzip.status` and `ranzip.result` (the last two follow only runs the server started, unless `--allow-read-runs`, after the Phase 12 audit found they read any run of the tenant). These take the data-folder lock. The tool grants of the new
  execution come from flags (`--allow`, `--allow-read`, `--allow-write`, `--allow-access`); a run that needs approval answers
  "waiting for approval", and approval happens in Ranzip unless the server was started with `--allow-approvals`
  ([ADR-0052](0052-runs-and-approvals-over-mcp.md)).
- Nothing writes memory through this server.
- stdout carries only protocol messages; logs go to stderr.

## Consequences

- Memory stays under the person's control: an outside agent can read, not remember.
