# ADR-0103: Permissions without interruption

Status: accepted (Phase 23). Related: [ADR-0093](0093-the-envelope-and-the-policy.md), [ADR-0094](0094-commands-and-the-isolated-copy.md), [ADR-0102](0102-permission-modes-of-a-work.md), [ADR-0104](0104-isolating-commands-on-windows.md).

## Context

A piece of work was approved once, but the permission was decided by the *text of a command*: the envelope listed program prefixes, and a call outside the list waited for a person or for the coordinator's model
([ADR-0102](0102-permission-modes-of-a-work.md)). In the SupportHub run of Phase 22 the journal held 31 decisions, 30 approved, 27 of them for commands that only read. The questions did not protect anything the copy and the
sandbox did not already protect; they only cost the person's attention, and the real risks (what leaves the computer) were handled by refusing the tools altogether.

The goal of this phase: **one approval at the start, no interruption during the task, at most one confirmation at the end.** The boundary moves from *what the agent types* to *where the agent acts* and *what may leave*.

## Decision

1. **A `contained` permission mode** (the default of a plan the assistant writes; envelopes written before keep the mode they have). In it:
   - any command (`exec.run`) runs inside the copy and the operating system's sandbox with the network off, whatever the program and its arguments, **when the system really confines**. Whether it does is found by *trying* it once per
     process (`ranzip_sandbox::confine::enforced`): `sandbox-exec` on macOS, Landlock on Linux. Where it does not (Windows today, an old kernel) `exec.run` stays person-only and the questions stay, so the promise is made only where
     the isolation is. The work's journal says so at the start.
   - a call outside what the envelope grants is refused, with what the agent can do instead; nobody is asked.
   - what would leave the computer is not run: it waits in the **outbox**.
2. **A ceiling** (`Allowance`, saved in the settings): the most money, time, rounds, agents and disk a work may ask for, the access families, the hosts it may read from, the kinds of action that may wait in the outbox and whether
   dependencies may be fetched at the start. Every envelope is held to it when a plan is checked, when a work is made and when one is widened. The first plan that starts a work carries the ceiling it proposes
   (`start_work.allowance`, filled in by Ranzip, never by the model); approving the plan saves it, and nothing replaces a saved ceiling but the person (Settings › Permissions, or `ranzip allowance set` at a terminal).
3. **A crew.** The envelope may carry `crew`: for each agent, the access it gets, each entry inside the envelope's own access. In a contained work a member gets exactly what the crew says for it (as far as its parent holds it); a member
   the crew does not name keeps its own agent's access. The assistant writes the crew when it builds the plan.
4. **Superiors answer requests from below, by rule.** A member that lacks an access calls `access.request` (a tool of the runtime, like `agents.delegate`). The nearest agent above that **holds** the access gives it, at once, without a
   model call and without asking the coordinator or a person; the decision is an `Approval` with `decided_by: agent:<name>@<run>` and a judgement in the work's journal (`superior`). The requester never answers itself; only an ancestor
   answers; nothing outside the envelope, outside the copy, a send, or `exec:fetch` is ever granted; and the engine refuses any outside answer that signs as an agent. A request nobody can answer is refused with what to do instead.
5. **An outbox.** In a contained work a call to a tool that would leave the computer (a push, a pull request, a message, a call to a web address, an MCP tool that is not read-only, `db.execute`, a forge write) is classified by
   `ranzip_core::outbound`. If the envelope's `outbox` names its target (`git-push:origin/feat/*`, `chat:slack:#releases:write`, `http:hooks.example.com`, `mcp:server`, …) and the ceiling admits that kind, the call is **stored exactly
   as asked** and the agent gets a non-error answer ("queued as item N; carry on"). The run never stops for it. A call the outbox does not name is refused with an alternative. Items live in a table (schema 29) with a state machine
   `pending → releasing → sent | failed | discarded`.
6. **Only a person sends.** `WorkService::release` is called by the desktop app (the one confirmation at the end) and by `ranzip work outbox send` at a terminal: never by an agent, the coordinator, a mode, an MCP client or an
   automatic decision. Each item is released bound to the hash of the call that was shown; it moves to `releasing` in one step only one caller wins, so it is sent once; one found in `releasing` after a crash, or left there by a failure after the call was made (a timeout, a lost connection, an error the tool reports: none of them says the request did not arrive), *may have gone out*
   and is never sent again by itself: the person says whether it did. Only a refusal before the call (the tool is gone, the arguments do not fit, a standing refusal) is `failed` and can be sent again. The standing refusals of the policy, the envelope's outbox and the tool's own check of its target are read **again** at release. A `git.*` item needs the branch
   delivered to the person's repository first.
7. **A preflight** (`WorkService::preflight`, run by the plan check and again by `create`): the ceiling, the coordinator's model, the programs the project needs (`cargo`, `node`/`npm`, `go`, `python3`, `git`), the size of the
   repository against the disk of the envelope, that the tools the outbox names are connected, and that a push names a remote the repository has. Everything missing is said **at once**, each with what to do; a blocking finding stops the
   work from being made.
8. **One approval.** `sensitivity()` is empty for a contained `start_work`: the person's answer to the plan (which shows the envelope, the crew, the outbox and the proposed ceiling) covers it, and the step does not ask a second time.
   `extend_work` and every other mode still ask.
9. **Every refusal says what the agent can do** (`ranzip_core::refusal(what, instead)`): standing denials, bypass/contained refusals, outbox refusals, superior refusals, the refusal of a limit. A table test walks every refusal path of
   the policy and fails on one that does not.
10. **The agent that delegates adjusts limits.** A task of `agents.delegate` may carry `limits: {steps, tool_calls}`, inside a work only, and each task never more than the delegating run has left. Steps and tool calls are the limits of each run, not a pool, so several tasks of one call may each ask for what is left; what bounds them together stays the share's money, time and tokens and the number of runs of the work.
11. **A restore point for the one change a work makes to the person's repository.** The copy is the only place agents write; the repository receives one thing, a new branch at delivery, which a later delivery of the same work may move forward (ADR-0112): only while it is at the commit delivered before, the new commit descends from it and no working tree has it checked out. `undo_delivery` removes that branch, only while
    it is still at the delivered commit (compare-and-delete), never the branch that is checked out, and keeps the copy so the work can be delivered again.
12. **Delivery from the app.** The Review section of the Work screen shows what changed, the problems, what agents above decided, and the outbox; one button delivers the branch and sends what the person chose (`work_finish`).

## Security review

Threat: **an agent that has been led astray** (a prompt injection in the repository, a web page, a tool result) and has every command available inside the copy.

| Threat | What stops it | Test |
|---|---|---|
| A command reads or writes outside the copy | The OS sandbox confines files; credential folders and Ranzip's own data cannot be read; Unix-socket services are unreachable. Confinement is *probed*, not assumed: where it is not enforced, `exec.run` stays person-only | `ranzip-sandbox` probe tests; `contained` policy tests with an unconfined probe |
| A command sends data out | The network is off inside the sandbox. The only ways out are tools, and every tool that leaves the computer is outbound and queued, never run | `outbound` classifier tests; policy: an outbound call is queued, never executed; `exec.fetch` stays refused in a work |
| The agent queues something harmful and hopes it is sent | The item is stored as asked and shown to a person, with its exact call; nothing is sent until a person releases it, bound to the call's hash; the standing refusals, the envelope's outbox and the tool's own target check run again at release | `outbox.rs` service tests: wrong hash, running work, `agent:` as decider, already sent, in doubt, discarded |
| An agent edits what a person will approve | Items are immutable after they are queued; the hash is `call_hash(tool, arguments)`; release re-reads the stored arguments | wrong-hash test; store transition tests |
| A secret in an argument is stored | A queued call whose arguments contain a secret is refused (`redact`), never stored | runtime queue test |
| A queued item is sent twice, or after a crash | `Pending/Failed → Releasing` is one conditional update inside an `IMMEDIATE` transaction; `releasing` found later is "may have gone out", never resent by itself | concurrent release test; in-doubt test |
| An agent grants itself or another agent access | `access.request` is answered only by an ancestor that holds it; the requester never answers itself; the grant is inside the envelope and the copy; nothing for a send or `exec:fetch`; the engine rejects any `decided_by` that starts with `agent:` from outside | `tests/access_request.rs` (granted, nobody holds it, outside the envelope, self, forged decider) |
| A request widens the envelope through the crew | `validate_crew` refuses an entry the envelope's own access does not cover; the ceiling is checked at plan check, `create` and `extend`, and an extension is refused only for what it *adds* past the ceiling | envelope and allowance tests |
| The model writes the ceiling | `start_work.allowance` is overwritten by Ranzip from the envelope when the plan is checked, validated, and must admit the envelope; a saved ceiling is never replaced by a plan | assistant tests (forged ceiling, saved ceiling kept) |
| Text from an agent moves the terminal or the screen | Previews and tool names shown in the CLI pass through `visible()`; the desktop shows them as plain text | CLI test with an escape sequence in a preview |
| The second question the person relied on disappears | It does not: a contained work is covered by the plan's approval, which shows the envelope. A plan that is not contained still asks. Widening (`extend_work`) always asks | assistant tests |
| A delivery is taken back too eagerly | `undeliver` deletes the branch only if it is at the delivered commit, in one step, and never the branch that is checked out | `ranzip-tools` and `ranzip-work` tests |
| The preflight reads or reaches something it should not | It reads local files and the repository's own configuration (`git remote`), never the network | preflight tests |

What does not move: the copy, the sandbox, the caps on money, time, rounds, disk and agents, an explicit deny rule, an agent's own never-list, the floors a person chose to ask about, and `work deliver` / release being a person's act.

**Residual risk, stated plainly.** (a) A command inside the copy can read everything the copy holds, including a secret committed to the repository; the sandbox keeps it from leaving by itself, and a read from an allowed host
(`web.read`, `web.search`, registries for `exec.install`) can carry data in a URL: the hosts are a list a person sets and the card shows it. (b) The sandbox is the operating system's: a flaw in it is a flaw here. (c) A person who
releases an item without reading it sends it: the screen shows the exact call and the CLI asks per item, but a person decides. (d) On a system that cannot confine commands they are not run without asking; this is the only place the questions stay.

Found by the review of this change and **not fixed here**, each stated so nobody relies on more than is there:

- **The crew is where a member starts, not its limit.** `access.request` is bounded by the whole envelope and answered by any agent above that holds the access, so an injected reviewer given `read:*` can ask for `write:src/*` and get it from the coordinator, with no model call and no person. The envelope, the copy and the sandbox still bound it, and every grant is on the record; but a separation of duties between roles is advice, not a wall. Bounding a request by the requester's own crew entry would make it one, at the cost of the "any superior approves" model the person asked for.
- **A command in the sandbox can see more of the computer than the person's files.** On Linux all of `/proc` is readable (other processes' `environ` and `cmdline`), and on macOS process information is not denied; neither was tested for what it leaks. A secret in the environment of a program of the same user could reach a model as a tool result. Keep secrets out of the environment of the program that runs a work (the keychain is the default) until `/proc` is narrowed to the process itself and process information is denied.
- **The Linux network filter names families.** `AF_INET`, `AF_INET6` and `AF_PACKET` are refused; others, `AF_VSOCK` on a virtual machine among them, are not.
- **A person is not forced to look.** A compromised window could call `work_finish` with the hashes `work_outbox` returns; the same trust is placed in the window for approving a plan. The release is a click in this window, not a native dialog.
- **An MCP server's own claim that a tool only reads is believed** when it is trusted without asking; a work then runs it unattended. The default is to ask, and a contained work refuses what asks.
- **Members get the outbox tools whatever the crew says**, so a read-only member can queue a send; a person still releases it, shown the exact call.
- **With no ceiling saved, nothing is held to one** until the first plan saves the ceiling it proposes (twice the envelope). Works start only from a plan, so this is the first work only.
- **The macOS confinement probe proves that `sandbox-exec` works, not the profile a command gets.** A profile that fails to apply stops the command from running at all, so it fails closed.

## Not done here (tracked)

- Isolation on Windows ([ADR-0104](0104-isolating-commands-on-windows.md) proposes it).
- Fetching the project's dependencies once at the start, covered by the approval (`allowance.fetch_dependencies` is saved and checked; the fetch itself still goes through `exec.install` for a listed registry, or a problem).
- A journal of files a run changes in a folder that is not a Ranzip copy; those calls still ask by default, and a work never writes there.
- The MCP server does not list or release the outbox; releasing is a person's act and nothing was added there.

## Consequences

- A complete task runs after a single approval, with no question, on systems that confine; what leaves waits for the person.
- The envelope grew three fields (`permissions` already existed; `crew`, `outbox`), left out of the record when empty, so the hash of an older envelope does not change.
- Schema 29 adds the `outbox` table. The link between a work and a project's tasks, which was to use schema 29, uses 30.
