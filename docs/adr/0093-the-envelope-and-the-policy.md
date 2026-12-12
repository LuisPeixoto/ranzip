# ADR-0093: The envelope and the policy

Status: accepted (Phase 19); extended by [ADR-0103](0103-permissions-without-interruption.md), which adds the `contained` mode, the crew and the outbox to the envelope. Related: [ADR-0092](0092-work-and-its-rounds.md), [ADR-0006](0006-permissions-approvals.md).

## Context

Doing work without asking at every step is the point of Phase 19, and it is also the risk. An approval of a plan must not become a licence for
something the plan did not list, a model must not widen what it was given, and what comes back from a repository or the web is data, never instructions.

## Decision

- **The envelope** (`ranzip_core::Envelope`) is what a person approves once, as part of the plan step that starts the work: money, minutes of work,
  rounds, agents at once, the **agents** that may be asked, **access** entries (the same ones an agent has), **commands** (the start of a command line,
  such as `cargo test`), **hosts** for the web, and disk. It is frozen on the work with a hash, carried on the execution (`Execution.envelope`), copied
  unchanged to every child and dropped when a run is replayed.
- **Validation refuses** an interpreter that runs code written in the command (`sh -c`, `bash`, `node -e`, `python -c`, `npx`, `env`, `xargs`…), a command that fetches or
  publishes, an `agent:` entry for an agent it does not name, a private or non-public host, and access that writes to a forge or reaches outside the work. What is
  refused is refused when the plan is checked, before anyone is asked.
- **The policy** (`ranzip-runtime`) gets one new step, after "the strictest wins" and the explicit rules: it turns "ask" into "run" only for a tool in
  `LIFTED_BY_ENVELOPE` (an allow-list, so a tool added later is held until someone decides it belongs), only when the envelope covers the call and its
  arguments, and never for a tool that is `open_world`, that only a person may call, that a rule always asks about, or that is in `NEVER_UNATTENDED`
  (a second line). Pushing, pull requests, messages, webhooks, `http.request`, MCP tools that write, `exec.fetch`, deleting and connecting are structurally outside it.
- **Children only narrow.** An agent that delegates passes the envelope on and may name only agents it lists; grants are intersected as before, and a fan-out is
  capped by `max_agents` (per call; a limit tracked in an issue). A replay never runs inside an envelope.
- **The envelope is bound to the approval.** A round is created from the stored envelope and refuses to begin when its hash is not the one that was approved. Widening is
  a person's act in the window or at a terminal; it counts from the next round and cannot go below what was spent.
- **The list of commands is hygiene, not a boundary.** `cargo test` runs whatever the project's build scripts and tests say. The boundary is the operating system's
  confinement ([ADR-0094](0094-commands-and-the-isolated-copy.md)). Where it cannot be enforced (Windows has only a job object), `exec.run` is treated as open to the world and
  always asks a person.

## Consequences

- A plan step that starts work is **always sensitive** (it spends and grants autonomy), and its approval is the approval of the envelope; the card shows it whole.
- An agent below *Trusted* is not made freer by an envelope for tools outside the allow-list; for the listed ones the envelope lifts the "default holds it" approval, which is
  the point, and it is said on the card.
- Every refusal has a test next to the success: a command outside the envelope, an interpreter, a path outside the copy, a child that tries to widen, an open-world tool, a replay.
