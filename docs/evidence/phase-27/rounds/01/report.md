# Report of the work: Room bookings

- Work: `01a2a243-edd5-760d-8fc6-eca5541b1f4c`
- Status: done
- Rounds: 3 · agents worked 0.0 min · spent $0.0000 of $7.5000

This report is made from the records of Ranzip: the work, the ledger, the runs and the journal.

## Goal

Build a system to book meeting rooms.

### How to tell it was met

- the check passes
- Every acceptance criterion of docs/requirements.md is met, and the screens follow docs/screens/ where there are any.

## Organisation

| Agent | Rank | Class | Reports to | Responsible for |
|---|---|---|---|---|
| code-reviewer | specialist | standard |  |  |
| software-engineer | specialist | standard |  |  |

## Rounds

| Round | State | Agents worked | Cost | What the coordinator said |
|---:|---|---:|---:|---|
| 1 | Done | 0.0 min | $0.0000 | The requirements and the plan are written. |
| 2 | Done | 0.0 min | $0.0000 | The screens are drawn. |
| 3 | Done | 0.0 min | $0.0000 | The plan is ready. |
| 4 | Done | 0.0 min | $0.0000 | Changed the plan. |
| 5 | Done | 0.0 min | $0.0000 | The plan is ready. |
| 6 | Done | 0.0 min | $0.0000 | Both tasks are built. One question is open. |
| 7 | Done | 0.0 min | $0.0000 | The test account is removed. The review and the proofs are still to do. |
| 8 | Done | 0.0 min | $0.0000 | Handed over: Rooms can be booked, with the check passing. Rooms can be booked, with the check passing. |

## Activities

| # | Activity | Owner | Status | After |
|---:|---|---|---|---|
| 1 | Keep bookings | software-engineer | Done |  |
| 2 | Book a room | software-engineer | Done | 1 |

## Problems found

1 found (critical 0, high 1, medium 0, low 0); 0 verified by a command that passed after the fix; 0 not closed.

| # | Severity | Status | Owner | Round | Problem | Cause | Fix | Retest |
|---:|---|---|---|---:|---|---|---|---|
| 1 | high | wont_fix |  | 6 | A booking of zero minutes is accepted. | Set aside by desktop: Nobody can ask for one from the screens. |  |  |

## Proof

Rooms can be booked, with the check passing.

Files changed 13, lines added 68, removed 0. Branch tip `0d0d2f5ae3c4`.

| Command | Exit code | Call |
|---|---:|---|
| `node tests/check.mjs` | 0 | `call_3_0` |

## What it cost

### By agent

| | Calls | Tokens in | Tokens out | Cost |
|---|---:|---:|---:|---:|
| (none) | 33 | 3300 | 660 | $0.0000 |
| chief-architect | 14 | 1400 | 280 | $0.0000 |
| code-reviewer | 3 | 300 | 60 | $0.0000 |
| software-engineer | 6 | 600 | 120 | $0.0000 |
| **Total** | **56** | | | **$0.0000** |

### By model

| | Calls | Tokens in | Tokens out | Cost |
|---|---:|---:|---:|---:|
| worker | 56 | 5600 | 1120 | $0.0000 |
| **Total** | **56** | | | **$0.0000** |

### By provider

| | Calls | Tokens in | Tokens out | Cost |
|---|---:|---:|---:|---:|
| fake | 56 | 5600 | 1120 | $0.0000 |
| **Total** | **56** | | | **$0.0000** |

## Tasks delegated, tries and escalations

5 attempts, 0 of them a second try or later (escalations), 0 ended in a failure.

| Agent | Kind | Class | Model | Try | Outcome | Failure | Cost |
|---|---|---|---|---:|---|---|---:|
| chief-architect |  | standard | fake/worker | 1 | completed |  | $0.0000 |
| chief-architect |  | standard | fake/worker | 1 | completed |  | $0.0000 |
| software-engineer |  | standard | fake/worker | 1 | completed |  | $0.0000 |
| software-engineer |  | standard | fake/worker | 1 | completed |  | $0.0000 |
| code-reviewer |  | standard | fake/worker | 1 | completed |  | $0.0000 |

## Journal

- 1798018690707 · Created · desktop confirmed the summary. The work begins with requirements and screens: no code before the build is approved.
- 1798018690708 · CopyMade · A copy on ranzip/work-room-bookings-541b1f4c.
- 1798018690710 · RoundStarted · Round 1 started.
- 1798018690772 · Stage · The requirements are written; the screens are next.
- 1798018690910 · Checkpoint · Committed 37e6addc8ac3.
- 1798018690911 · RoundEnded · Round 1 ended (Done), 0 micro-units spent.
- 1798018690913 · RoundStarted · Round 2 started.
- 1798018691007 · Stage · The documents are written; the architects are next.
- 1798018692031 · Checkpoint · Committed 7b3ebac2b4ce.
- 1798018692032 · RoundEnded · Round 2 ended (Done), 0 micro-units spent.
- 1798018692035 · RoundStarted · Round 3 started.
- 1798018692185 · Stage · The requirements, screens and plan are ready for the person's review.
- 1798018693156 · Checkpoint · Committed 3900e33fe669.
- 1798018693157 · RoundEnded · Round 3 ended (Done), 0 micro-units spent.
- 1798018693166 · Note · The requirements, screens and plan are ready for your review: press Start, or ask for a change.
- 1798018713548 · Revision · desktop asked for a change.
- 1798018713551 · RoundStarted · Round 4 started.
- 1798018713595 · Stage · The documents are written; the architects are next.
- 1798018714322 · Checkpoint · Committed 503454c78061.
- 1798018714324 · RoundEnded · Round 4 ended (Done), 0 micro-units spent.
- 1798018714329 · RoundStarted · Round 5 started.
- 1798018714478 · Stage · The requirements, screens and plan are ready for the person's review.
- 1798018715412 · RoundEnded · Round 5 ended (Done), 0 micro-units spent.
- 1798018715426 · Note · The requirements, screens and plan are ready for your review: press Start, or ask for a change.
- 1798018730656 · Stage · desktop reviewed the requirements, screens and plan, and started the build.
- 1798018730661 · Activities · The tasks of the plan are on the board of RB.
- 1798018730664 · RoundStarted · Round 6 started.
- 1798018730787 · Activities · 1 activities.
- 1798018730870 · Activities · 1 activities.
- 1798018730892 · Problem · A booking of zero minutes is accepted.
- 1798018730912 · Question · May a booking be longer than one hour?
- 1798018731578 · Checkpoint · Committed ff504d02f165.
- 1798018731580 · RoundEnded · Round 6 ended (Done), 0 micro-units spent.
- 1798018731584 · Note · A question is waiting for you.
- 1798018754941 · Answer · desktop answered question 1.
- 1798018754944 · RoundStarted · Round 7 started.
- 1798018755751 · Checkpoint · Committed 0d0d2f5ae3c4.
- 1798018755753 · RoundEnded · Round 7 ended (Done), 0 micro-units spent.
- 1798018755757 · Note · The envelope has no more of the rounds. Widen it to go on, or stop here.
- 1798018782178 · Problem · desktop set problem 1 aside.
- 1798018794062 · Delivered · desktop accepted book.html by name.
- 1798018802350 · Delivered · desktop accepted index.html by name.
- 1798018811150 · Delivered · desktop accepted rooms.html by name.
- 1798018970031 · Extended · desktop changed the envelope.
- 1798018970034 · RoundStarted · Round 8 started.
- 1798018971909 · Delivered · A deliverable was handed over.
- 1798018972729 · RoundEnded · Round 8 ended (Done), 0 micro-units spent.
- 1798018972882 · Done · The work is done.
- 1798019009218 · Branch · The branch ranzip/work-room-bookings-541b1f4c is in the repository.
- 1798019031111 · Note · desktop took the branch ranzip/work-room-bookings-541b1f4c back out of the repository.
- 1798019045421 · Branch · The branch ranzip/work-room-bookings-541b1f4c is in the repository.
