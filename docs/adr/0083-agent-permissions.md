# ADR-0083: Permissions of an agent

Status: accepted. Adds to [ADR-0006](0006-permissions-approvals.md) and [ADR-0039](0039-autonomy-is-decided-by-the-policy.md).

## Context

How often a run asked a person was decided by the tools alone. A read of a server that had not been trusted to run unasked stopped
the run, again and again, and the only control over it was in the server's settings, for every agent at once. The levels of
[ADR-0039](0039-autonomy-is-decided-by-the-policy.md) apply to hired workers only, and to the runs the workforce starts.

## Decision

- **An agent may carry permissions:** a level, and exceptions per tool (`always_ask`, `always_allow`, `never`; `never` wins over
  `always_ask`, which wins over `always_allow`). They are part of the version, written in the agent file and frozen on the run's
  binding. An agent without them behaves as before, and its versions keep their hashes.

| Level | A call the default policy holds | A call that changes something without being held |
|---|---|---|
| Only suggests | a change is recorded as a proposal and not run; a read still asks | recorded as a proposal |
| Careful | asks | runs |
| Reads freely | a read runs and is recorded; a change asks | runs |
| Trusted | runs and is recorded | runs |

- **A new agent reads freely:** the ready-made ones and `ranzip agent create`. A file that says nothing stays careful.
- **What no level or exception loosens:** the grants (a level never adds access), a deny rule or a rule that requires approval, and
  a tool only a person may approve.
- **The strictest answer wins** between the agent's permissions and a worker's level. In a run a workflow starts, which otherwise
  holds what the default holds whatever the worker's level, an agent whose level a person chose is no longer held beyond what both
  allow.
- **Delegated work is never freer than who asked.** The child's binding carries the permissions of every run above it; each is asked
  as if it were alone, and the strictest answer wins. A run that is no agent's, asking an agent, counts as careful.
- **Evaluations stay careful.** A suite refuses what asks unless the case names the tool, so a trusted agent does not act during
  its own evaluation.
- **A tool that is turned off is not offered to the model**, and is denied if it is called anyway.
- **A file that loosens permissions is wider** than the agent it replaces, and needs `--accept-wider` (or the box in the app): a
  higher level, a new `always_allow`, or an `always_ask` or `never` taken away.

- **A person may approve and ask not to be asked again.** The engine keeps what was freed on the run's binding, apart from
  the version's permissions, so a replay starts with what the version said; the hub saves a new version of the agent with the
  tool under `always_allow` (and no longer under `always_ask` by that name). The engine offers it, and accepts it, only when the
  policy, asked again with the tool freed, would let that very call through: never past a rule, a worker's level, a bound, a
  covering `always_ask` pattern or a tool only a person approves, and never for a call that may already have run. An automatic
  answer cannot ask for it, and the MCP server's way of answering does not offer it.

## Security review

- *A server says a tool only reads.* At *reads freely* and *trusted*, that claim decides whether a person is asked. It is part of
  the definition the person approved when reviewing the server, and a changed definition is not offered until it is reviewed
  again. A server that lies about a tool, or a read that carries data out in its arguments, is a risk the level accepts; *careful*,
  or an `always_ask` for the server (`mcp.SERVER.*`), does not.
- *Untrusted input reaching a free agent.* A trusted agent run by a webhook or a ticket trigger acts on text somebody else wrote,
  with no question. Its access is the limit. The guide says so, and a new agent is never trusted.
- *One click that widens for good.* "Do not ask again" frees one named tool, not a pattern, whatever its arguments: the next
  call of `http.request` or of a server's write goes without a look. The text under the button says that the agent keeps it,
  the version history shows it with the run, and a rollback takes it back.
- *A model widening itself.* Permissions are read from the frozen binding; nothing a model, a tool or a server returns changes
  them. Only a person saves a version.

## Consequences

A worker made from a new agent at *Notify*, *Budgeted* or *Full* still asks before a change until the agent's own level is
*trusted*: two settings, and the stricter wins. A Ranzip before 0.16 refuses an agent file with `permissions`.
