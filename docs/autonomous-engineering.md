# Autonomous engineering

How to ask Ranzip for a whole piece of software and what to expect. This is the guide of [Phase 22](roadmap.md#-phase-22--real-world-autonomous-software-engineering--v0220);
what the first real run found, with its figures, is in [the audit](audits/phase-22-supporthub.md) and the full [report of that run](audits/phase-22-supporthub-report.md).

Read [work](work.md) first for what a piece of work is (an envelope, rounds, a coordinator, an isolated copy), and [allocation](allocation.md) for ranks, classes and models.

## The flow

1. **You ask the assistant** for the software, in your own words: what it must do, what it must prove, and what it may not do (no network, no install scripts, no secrets).
2. **The assistant proposes a plan.** One step starts a piece of work (`start_work`) with its goal, how to tell it was met, its agents and their ranks, its money, time and rounds, and the
   envelope: the commands it may run, whether it may add packages (`exec:install:npm`), the web hosts it may read (none by default) and its [permission mode](#permission-modes).
3. **You approve the plan and the step**, at a terminal or in the window. Starting a work and widening it are always yours; no tool, MCP call or model can do it for you.
4. **The work runs in rounds** on a copy of the repository, on its own branch. A coordinator reads the state, delegates to its agents (each on the class of model its rank and the task need),
   runs the tests, and records what it finds as problems.
5. **It hands over a branch** only when its own proof is commands that ran and exited 0, and when no critical or high problem is still open (each must be verified by a command that ran after the
   fix, or left as it is on purpose, with the reason).
6. **You deliver it** (`ranzip work deliver`): it adds the branch to your repository after you have read what was handed over. Nothing is merged or pushed.
7. **You check it yourself.** Clone the branch, install, run the tests, start the application and use it. Report what you find with `ranzip work problem`; the next round must fix it and prove it.
   The first run is the reason for this step: its suite was green while the interface did not work (see the audit).

## A run, with a throwaway data folder

Try a new kind of work with a data folder of its own, never the one you use:

```bash
export RANZIP_HOME=/path/to/a-folder-for-this-run
export RANZIP_SECRETS=env          # leave the keychain out
export OPENCODE_API_KEY="…"        # read from your password manager; never put it in a file of the repository
ranzip org policy --on --class advanced=opencode-go/deepseek-v4.1-flash --class standard=opencode-go/beam-contributor --class economy=opencode-go/iceman-contributor-free
ranzip assistant "Build …"          # prints the plan
ranzip plan approve <PLAN>          # needs you at a terminal
ranzip plan step approve <PLAN> <STEP>
ranzip work continue <ID> --wait    # exit 0 done, 1 failed, 3 waiting for you
ranzip work show <ID>               # where it stands, the organisation, the problems
ranzip work calls <ID> --failed     # the failed calls and retries
ranzip work deliver <ID>            # needs you at a terminal
ranzip work report <ID> --out report.md
```

Use `ranzip provider test` and a short chat on each model of the policy before you start: a model that is listed by a provider is not yet known to answer, to call tools or to be free.

While `work continue --wait` runs it holds the data folder: read the state from another terminal with `sqlite3 -readonly`, or stop the wait and use `ranzip work show`.

## Permission modes

A work can be left alone for hours, so the person cannot be asked at every call. The mode ([ADR-0102](adr/0102-permission-modes-of-a-work.md)) says what happens to a call the envelope does not allow:

| Mode | What happens |
|---|---|
| `manual` | A person decides each call; the work waits (`work continue --wait` exits 3 and names the approval). |
| `automatic` (default) | The coordinator decides: it may approve only commands and file changes inside the copy, and hands anything else to a person. What it decided and why is in the journal, and its cost is counted. |
| `bypass` | Nobody is asked: every agent uses what the envelope grants. A rule you set, an `always_ask` and what never runs unattended still hold. |
| `contained` (a plan the assistant writes) | Nobody is asked. Any command runs inside the copy and the sandbox where the system really confines; what leaves the computer waits in the outbox for you; a call that is not allowed is refused with what to do instead ([ADR-0103](adr/0103-permissions-without-interruption.md), [work](work.md#permissions-without-interruption)). |

Change it with `ranzip work mode <ID> manual|automatic|bypass`; you must be at a terminal. A mode does not widen the envelope: commands, hosts, money, time and agents stay what you approved.

## What it can and cannot do today

- It builds a project that runs on the machine's own tools and a public package registry with no install scripts. On macOS a work can start the system on
  one port of this machine and open it in a browser to prove its criteria ([verification](verification.md)); Linux and Windows cannot yet
  ([#186](https://github.com/LuisPeixoto/ranzip/issues/186)), so there a test that needs a socket or a browser cannot run inside the work.
- Agents work in rounds of at most 200 model steps, and each delegated task has a share of steps, tool calls and money. A task that is too large ends on a limit; tell the coordinator (a problem or
  an answer) to cut it smaller. A task that fails for want of capability is tried again on the next class, and one that a provider keeps limiting is tried on another model of its class, or a class above when the class has no other.
- Lower agents use cheaper or free models. A free model is slower, may be limited and may be gone tomorrow; the run records which model answered each call.
- The coordinator does much of the work itself. Count on it: the first run's coordinator made two calls in three.
- Problems have a severity, an owner, a cause, a fix and a proof. Reporting one that the work missed is how you steer it.

## Gaps

The list of the first real run is in its [audit](audits/phase-22-supporthub.md#gaps-that-remain); some of it was fixed since. What still matters most to a
person using this: a work with no plan is not linked to a project's tasks, and agents with narrow read access fail when they list a folder.
