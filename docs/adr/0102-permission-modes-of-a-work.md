# ADR-0102: Permission modes of a work

Status: accepted (Phase 22); [ADR-0103](0103-permissions-without-interruption.md) adds a fourth mode, `contained`, that no longer asks anybody. Related: [ADR-0093](0093-the-envelope-and-the-policy.md), [ADR-0098](0098-allocation-and-escalation.md), [ADR-0100](0100-installing-packages-inside-the-envelope.md).

## Context

The first real build (SupportHub, Phase 22) stopped every few minutes for a person: a call the envelope did not name (`ls`, `git status`, a file read by an agent below the coordinator) waited for a `y` at a terminal, and a work that
waits for a person is not autonomous. Refusing every such call at once kept the work moving but left the agents below the coordinator with nothing they could do, so the strongest model did all the work. A person who approves a work
needs to say, once, how much the agents may do on their own.

## Decision

- An envelope has a **permission mode**, chosen by the person who approves the work (in the plan's `start_work` step, or later with `work extend`). Records written before have none and read as `automatic`.
  - **manual**: a call that needs somebody's yes waits for a person, as before. `work continue --wait` stops with the exact `ranzip approve` line.
  - **automatic** (the default): the call waits, and the agent at the top of the work, its coordinator, decides it on its own model: approve, refuse with a reason the agent reads, or hand it to a person. Only what the coordinator
    hands over waits for a person; `work continue --wait` keeps going through everything else.
  - **bypass**: nothing is asked. A call that would need a yes runs, and every agent of the work is given what the work was granted (its access, commands and agents), not only its own access. A tool only a person may approve is
    refused, since nobody is there to ask.
- The coordinator's decision is an approval like a person's, kept in the audit trail with `decided_by: coordinator`, its reason, the call's hash and `automatic: true`. It is made by a short run of the coordinator's model with no tools,
  once per approval (keyed by the approval id, so a restart does not ask twice).

## Security review

What does not move, in every mode:

- **The grants are the envelope.** A mode only decides what happens to a call the policy would hold for a yes; a call the grants do not allow (a host not listed, a push, a remote, a resource nobody granted) is refused before any mode
  is looked at. Bypass gives the agents of the work the work's grants, never more, and never the coordinator's `work.*` tools.
- **Containment stays.** The work runs on a copy of the repository on its own branch; commands run in the operating system's sandbox with the network off; money, time, rounds and disk stay capped; the branch reaches the person's
  repository only through `work deliver`, at a terminal.
- **Denials stay.** An agent's own never-list, an explicit `deny` rule and a level that only suggests are not loosened by any mode.
- **The coordinator approves only what stays inside.** In automatic mode it may approve `exec.run`, the `workspace.*` file tools and `scratch.*` calls; anything else (a tool that reaches outside, one only a person may approve, a
  connector) it may refuse or hand to a person, never approve. This is checked by the service, not left to the model, and the engine itself refuses an automatic approval of a tool reserved for a person.
- **What the coordinator reads is data.** The call it judges is shown inside the untrusted-data wrapper, its arguments cut to a length; it is told the goal, the envelope and who asks. A judgement that cannot be read, or a run that
  fails, is a refusal with that reason, so a broken model cannot open anything.
- Refusals are tested as well as the successes: manual waits; automatic approves a local command, refuses on the coordinator's word, hands a call to a person, cannot approve a tool that reaches outside, and treats an unreadable
  answer as a refusal; bypass runs an unlisted command, refuses a person-only tool, gives a child the work's grants without the `work.*` tools, and leaves a call outside the grants refused.

An independent security review of the change found, and this change fixed:

- **What a person chose to ask about stays asked.** An explicit `RequireApproval` rule, an agent's own `always_ask` and a worker's `still_ask` are floors: bypass keeps asking about them and the coordinator hands them to a person. Only a call
  the tool itself holds (the two reasons the default policy gives, written once in `default_hold_reasons`) is decided by a mode.
- **Bypass refuses what never runs unattended.** Any tool in `NEVER_UNATTENDED` (`tasks.move`, `http.request`, `mcp.*`, `git.push`, …) is refused in bypass, as a tool only a person may approve already was.
- **The coordinator sees all of what it approves.** A call longer than what it is shown is handed to a person without asking the model, and the request block cannot be closed from inside the arguments, in any spelling (`defuse_with`).
- **A child never holds the right to open rounds** (`Execute work:round`), only the work's grants.
- **Judging is bounded and consistent.** At most 200 decisions per round, none when the money or time is spent; the work is read again for each one, so a person who changes the mode or the envelope is obeyed from the next call; one
  caller judges a work at a time; an approval a person answered first is left alone and not recorded as a hand-over.
- Widening an envelope (`extend_work`) is shown as granting autonomy, because the envelope now carries the mode.

- **A model that cannot be reached is not an answer.** A later review found that a failed run of the coordinator (a provider down, a rate limit) was read as an empty answer and so refused the call for good. A failed run is now an error to try again, with its own idempotency key for each try; after three tries the call goes to a person, and it is refused only for an answer that arrived and could not be read. Judging stops when the work is no longer running that round.

Known limits, not closed here: an envelope written without `permissions` reads as `automatic` (the default, which keeps old approvals valid), so a person who wants manual must say so; the desktop app does not show the mode yet
(the CLI and the assistant do); a round already running keeps the policy it started with, so `work mode manual` governs the next round and the decisions the coordinator has not made yet.

Residual risk: in automatic mode a coordinator persuaded by what it read can approve a local command it should not; the sandbox and the copy bound what that command can reach, and the decision is on the record. Bypass trusts the
agents with everything the envelope grants; choose it for work whose envelope is narrow.

## Consequences

- A work approved once runs without a person in automatic and bypass modes; the person is asked only for what the coordinator hands over, and for `work deliver`.
- The coordinator's decisions cost a model call each; their cost is recorded with the work.
- Replaces the earlier rule (an unlisted call refused at once), which is what bypass and automatic now decide better.
