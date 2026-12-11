# Audit: real-world autonomous engineering, SupportHub (Phase 22)

2026-12-11 · from the end of Phase 21 (v0.21.0) to the merge of `fix/deliver-with-open-problems` · audited by one real run of the whole flow (a request, the plan, a team, ten rounds of
work on real models, a delivered branch), a read-only security review of the new permission modes, and a check of the delivered application made apart from the run, in a clean clone
with its tests, its HTTP API and a real browser.

The complete report of the run, made by `ranzip work report` from the records only, is in [phase-22-supporthub-report.md](phase-22-supporthub-report.md). This file is the audit of
Ranzip: what the run showed about it, what was fixed, and what is still wrong.

## Scope

Looked at: whether Ranzip can take a request for a real application (SupportHub, a help desk: login, three roles, customers, tickets with a status workflow, queues, comments, SLA,
notifications, audit trail, a dashboard and a single-page interface) from the assistant's plan to a delivered, verified branch, with no scripted model, no mock and no step done by hand.
Providers: OpenCode Go (DeepSeek V4.1 Flash for the strategic and coordinating work, free models for the lower ranks). The run used a throwaway data folder; the key was read from the
environment and never written to a file, an event or a report (the report was searched for it).

Left out: the quality of the application as a product (it is a test subject, and its own problems are listed only where they show something about Ranzip), Windows, and the desktop
screens of the new features (see *Not verified*).

## The run

| | |
|---|---|
| Work | `01a260d9-2a44-70b3-b75b-15feccb75b22`, 8 agents in a structure of a delivery lead, an architect and six specialists |
| Rounds | 10 of 24 (one stopped by a person to fix Ranzip), 358 minutes of agents at work |
| Spent | $7.92 of $25.00 (the report counts $7.69 in the ledger; the rest is what the coordinator judged) |
| Calls | 2,976 model responses; 2,719 on `deepseek-v4.1-flash`, 187 on `beam-contributor`, 11 on `iceman-contributor-free`, 55 on `hy4-flash`, 4 on `mimo-v2.6-flash` |
| Delegated tasks | 217 attempts, 13 of them a later try, 84 that ended in a failure (69 `limit_exceeded`, 15 `validation`) |
| Result | a branch of 78 files, +18,103 lines, 11 commits, delivered by a person with `ranzip work deliver` |
| Problems | 60 recorded: 2 critical, 19 high, 26 medium, 13 low; 41 verified by a command that passed after the fix, 12 not closed (none critical or high) |

Checked apart from the run, in a clean clone of the delivered branch: `npm ci` and `npm test` (241 of 241 pass); the application started with its seed; in a browser, the sign-in of the
customer and the administrator, the customer's own list of tickets, creating a ticket (a `<img onerror>` in its subject shows as text), a resolved ticket, global search, every
screen of the administrator, assigning a ticket from a list, the dashboard (cards, donut and table agree); over HTTP, that a customer reads only their own tickets (the others answer 404)
and is refused users and the audit trail (403), that an invalid status is refused (400) and a closed ticket cannot go to in progress (422), and that the session cookie's value is in
neither the database nor the audit trail.

## Findings

Found by the run, fixed on a branch of its own with a test that failed before the fix (the fixes are in the CHANGELOG).

| # | Section | Finding | Severity | Fixed in |
|---|---|---|---|---|
| R1 | 6 | A provider with no key was counted as usable, so a task whose class the policy did not list could get a cloud model with no key and fail with an authentication error | High | `fix/router-keyless-providers` |
| R2 | 8 | A round waiting for an approval looked "running"; `work continue --wait` waited for ever and kept the data folder locked, so the person could not answer the approval | High | `fix/work-wait-approval` |
| R3 | 8 | A repository with no commit was refused, so a new project could not start | Medium | `feat/work-greenfield` |
| R4 | 6 | Agents could not add a dependency (`exec.fetch` ran only with a lockfile and always asked a person) | Medium | `feat/envelope-install` ([ADR-0100](../adr/0100-installing-packages-inside-the-envelope.md)) |
| R5 | 8 | A task that a provider kept rate-limiting or failing through every retry ended its activity | Medium | `feat/allocation-fallback` |
| R6 | 8 | The assistant's ten minutes did not fit a plan of dozens of steps written by a slow model and sent back by the checks | Medium | `fix/assistant-time-limit` |
| R7 | 8 | A work had no problems with a life (severity, owner, cause, fix, proof); a defect found after a "done" could not be recorded | Medium | `feat/work-problems` ([ADR-0101](../adr/0101-problems-with-a-life.md)), `feat/work-report-problem` |
| R8 | 8 | An agent given `read:*` or `write:*` could not use the file tools, so the coordinator did all the work | High | `fix/access-workspace-tools` |
| R9 | 8 | Two lists that both meant "any model" were taken as sharing none, so allocation gave up and every agent ran on the strongest default model whatever its rank | High | `fix/allocation-any-models` |
| R10 | 6 | A work asked a person at every call the envelope did not name, which cannot be left alone for hours; the first answer, an unattended refusal, only moved the problem | High | `feat/work-permission-modes` ([ADR-0102](../adr/0102-permission-modes-of-a-work.md)) |
| R11 | 8 | An agent delegated to late got only the steps its coordinator had left (20 at step 180 of 200) and died half done; four reviews of one round ended so | Medium | `fix/work-member-steps` |
| R12 | 8 | A work was marked done with a high problem open, and its own proof showing `exit 1` | High | `fix/deliver-with-open-problems` |
| R13 | 8 | The notebook lasted one round and summaries were cut at 1,200 characters, so a long build forgot its decisions | Low | `feat/work-notebook` |
| R14 | 11 | No record of the calls a work made, their retries or failures; no report of a work | Low | `feat/work-calls`, `feat/work-report` |
| R15 | 6 | `exec.install` read only the `.npmrc` of the folder it was called in, but npm takes its settings and its dependencies from the project's own folder: a `.npmrc` written at the root (or a dependency in `package.json` or a lock file that is an address, a git repository, `user/repo`, an alias or a path) went unseen and was fetched with the network on and nobody asked | High | `fix/install-project-files` |
| R16 | 6 | In automatic mode a model that could not be reached while the coordinator decided an approval (a rate limit, an outage) refused the call for good: a failed run was read as an empty answer, and a retry would have reused the same idempotency key | Medium | `fix/judge-outage` |
| R17 | 8 | The check that stops a hand-over while a critical or high problem stands was made on one read; a problem recorded after it (in the same round, or by a person while it ran) still let the work end as done | Medium | `fix/deliver-guard-recheck` |
| R18 | 8 | A work with 100 problems dropped the oldest to make room, even an open critical one, which hid it from that same check | Low | `fix/problem-eviction` |

R15 to R18 came from a last read of the code of the whole phase (a read-only reviewer, after the full gate had passed), not from the run: the gate and the run both missed them. The reviewer raised three more that are not fixed: a work whose envelope was written before the modes (no `permissions` key) is read as `automatic`, so an older work approved under "a person decides every call" now has the coordinator decide (a decision for the maintainer, because the other way changes the hash of every envelope written in this phase); the judge runs inside the loop that moves every work along, so a long judging blocks it; and the number of a dropped problem can be used again. One it raised, that `make_copy` treats any failure of `rev-parse` as a repository with no commit, could not be reproduced: a damaged ref, a missing object and a cancelled run are all refused later, and a test now says so (`test/copy-unreadable-head`).

The permission modes were reviewed by a read-only security reviewer of the code (the review is in ADR-0102): it found a way for bypass to loosen a rule or a call that asks on purpose
(fixed: explicit rules, `always_ask` and what never runs unattended stay floors), the work-control tools and `work:round` reaching children, a case-sensitive `</request>` that could close
the judge's data block, arguments cut before the judge saw them, a second decision on the same call, and no cap on judging. All were fixed with a test of the refusal before the branch was merged.

One test of ours was found racy and fixed on its own branch (`fix/flaky-approval-test`).

## What the run shows about Ranzip

These are not bugs with a fix; they are the facts a reader needs to judge how well the flow works today.

- **The coordinator did most of the work.** Of 2,976 calls, 1,968 (66%) and $6.79 of $7.69 (88%) were the coordinator's own. The eight delegated agents together cost about $0.88 and made 1,008 calls: cheap, but few. One reason is below (the step and tool-call limits); another is that a strong coordinator that can read and write files does the next small thing itself.
- **A third of the delegated attempts failed, nearly all on a limit.** 69 of 217 ended in `limit_exceeded` (steps or tool calls), 15 in `validation`. The coordinator wrote the lesson into the work
  itself (problem 41: budget a task for about twelve steps), and in round 9 it still reported that the ceiling blocked every substantial task (problem 54). The limits are Ranzip's, not the model's.
- **Allocation works, and it is visible.** After R9 the standard class ran on `beam-contributor`, `hy4-flash` and `mimo-v2.6-flash` and the economy class on `iceman-contributor-free`, each with its
  reason in the `assignments` table; 13 attempts were tried again on the next class. The free models did real work (reads, searches, edits, commands, reviews) but did few of the calls.
- **The independent checks found what the tests did not.** The suite was green (153 then 201 tests) while the application's script did not parse and the login card never went away; both were found
  in a browser, by a person apart from the run and later by a delegated agent. The agents' own sandbox cannot open a socket or load a browser, so a check of the interface made inside the work cannot
  happen; the work's limitations file says so, and problem 47 (search and the customer and administrator views through the interface) stayed open for that reason. This audit checked those views (above).
- **Problems recorded as "verified" were mostly real.** The proof of a fix is a command of the round, run after the fix, that exited 0, read from the record and not from the model; a model that
  said "fixed" without it was refused (about nine times in a row for one problem, which is wasteful but is the guard working). Two high problems (48, 49) were closed as `wont_fix` with a reason: they
  repeat problem 44, which is verified.
- **A report written by the coordinator can be stale.** The final handover still lists problem 47 and the lack of a browser as open; the facts above are newer than the record, and the audit says so
  instead of editing the record.

## Findings in the delivered application

Ranzip is not responsible for the application's defects, but three kinds matter to it. Real defects the agents found and fixed with a test first: the session cookie in the audit trail (38), a
timing oracle in the login (39), a 500 for a malformed URL escape (40), a ticket that stayed "resolved" after being reopened (19), a deletion that could remove the last administrator (5). Defects only
a browser could find, and a person or a delegated agent did: the script that never parsed (22), the `hidden` attribute that did nothing (44), the unreachable "New ticket" route (57), deep links
answering 404 (58), a customer's landing page that was a refusal (59). And two low ones found by this audit, recorded as problem 60: `PATCH /api/tickets/:id` with a `status` answers 200 and
ignores it (a status changes only through `POST /api/tickets/:id/status`), and the search box keeps its text when another person signs in.

## Checked, nothing found

- **A person decides what widens the work** (6): `plan approve`, `plan step approve`, `work extend`, `work mode`, `work answer` and `work deliver` need a person at a terminal; none was done by a
  tool, MCP or the model, and the run waited for them (tests in `ranzip-work`, `ranzip-cli`, `ranzip-assistant`).
- **The modes cannot be used to widen anything but the envelope** (6): in all three modes the grants of a child are narrowed from its parent's and its agent's; the judge may approve only
  `exec.run`, the workspace tools and scratch, and a call it cannot read whole goes to a person (`crates/ranzip-work/tests/permission_modes.rs`, eight tests).
- **A refusal is shown as one** (6): a coordinator that tried a command outside the envelope got the refusal, not a wait; a person-only or never-unattended tool was refused in bypass.
- **Secrets** (6): the key was never written to the data folder, an event, a report or a log (the report was searched for it).
- **Isolation** (6): the source folder had no file written to it by the run; the branch was added to it only by `ranzip work deliver`, after the person said yes.
- **The proof of a hand-over** (13): the commands in the report are the ones of the record, including the two that exited 1 before a later one passed.

## Not verified

- **A longer or larger piece of work, other models, other providers.** One application, one provider (OpenCode Go), one run of ten rounds. Whether Ranzip would do as well on a different request,
  or with a model that is not DeepSeek at the top, is not known.
- **Quality of the free models on harder tasks**: they did small tasks well; no task was given to only a free model from the start to the end.
- **Windows and Linux** for `exec.run` and `exec.install`; the run was on macOS.
- **The desktop**: the Work screen does not show a work's permission mode or its problems with their severity and proof, and was not driven for this run (known gaps, below).
- **The applied cost.** The cost is the provider's notional price for the tokens; what a person pays on a plan is not known here.
- **A work made before 0.22**: its envelope has no mode and is read as `automatic`, the new default.
- **The delivered application's long-run behaviour**: no load test, no browser other than the one used here, no mobile layout.

## Gaps that remain

Each is to be opened as an issue in the Phase 22 milestone; none is a security finding.

| What is not done |
|---|
| The Work screen shows neither the permission mode nor the problems of a work (`ranzip work show` and the assistant do) |
| A work has no link to a project's tasks; the plan's project and the work do not mirror each other (the plan called this `feat/work-project-link`, schema 29) |
| An agent with narrow `read:` access cannot list `.` or open `package.json`, so it tries and fails (over a hundred failed calls in one window); it should be told its readable globs |
| Agents cannot syntax-check a script: the flag `-c`, which a program like `node --check` also uses, is taken as "code on the command line" and refused |
| The shared notebook is not kept between rounds (only the decisions in the summaries and what the coordinator writes into the repository) |
| A lower agent's way to ask its superior is the `agent:` access and `agents.delegate`, not a tool of its own |
| `work continue --wait` still holds the data folder for the whole round, so `work show` and `work calls` cannot run beside it |
| The same problem is updated again and again before its retest is run; the guard refuses each time, which costs steps |
| The number of descendants (32) and the share of tool calls given to a child may be small for a work of this size |
| A work whose process stopped between starting a round and driving it stays "running" until `work continue` |
| A work whose envelope was written before the permission modes is read as `automatic` (see the paragraph after the findings) |
| The judge of automatic mode runs inside the loop that moves every work along, one approval at a time |
| The number of a dropped problem can be used again |
