# Journal of phase 28

One entry per step of [the script](../phase-28-script.md), in the order they happen.

The run: macOS, the application built from `main` plus the price fix of `fix/discovery-keeps-catalogue`, a throwaway data folder outside
the temporary folders, OpenCode Go with `deepseek-v4.1-flash`, everything in English. The model's key was given to the application as an
environment variable and is in no file of this folder. What a person approves was approved by the developer's AI assistant, acting on the
window.

This is the second run. [The first one](first-run/journal.md) reached the end of the design and was lost: its data folder was under `/tmp`,
no round had been exported, and the computer was restarted. It cost about $2.56. Its journal and pictures are kept.

## 01 · Preparation

- **Date:** 2026-12-24
- **Expected:** a new data folder, OpenCode Go connected from the application with the key in an environment variable, the default model chosen.
- **Happened:** connected under **AI models › Other provider**; **Test** kept the catalogue's prices (the first run's finding, fixed). The
  default model was chosen on the window. The 16 other models of the provider were turned off with `ranzip models disable`, with the
  application closed. `software-engineer` and `code-reviewer` were added from the templates.
- **Pictures:** `ranzip/01-preparation.png`, `oficina/01-preparation.png` (the shop description: there is no system yet)
- **Problem:** none new.

## 02 · Interview

- **Date:** 2026-12-24
- **Expected:** the assistant reads the attached shop description and asks what is missing.
- **Happened:** same request and same file as the first run. This time it asked nothing and went straight to the plan.
- **Pictures:** `ranzip/02-interview.png`, `oficina/02-interview.png` (its states, quote and stock rules)
- **Problem:** none.

## 03 · Plan

- **Date:** 2026-12-24
- **Expected:** an envelope within what the request allows ($7 for the whole project).
- **Happened:** design first ($1.00, 180 minutes, 14 rounds), then a build proposed at $7.00, 360 minutes and 20 rounds: with the design,
  more than the $7 the request gave for the whole project, while the plan's own text says "at most 7 dollars for the whole project".
  Approved.
- **Pictures:** `ranzip/03-plan.png`, `ranzip/03b-plan-bottom.png`, `oficina/03-plan.png` and `oficina/03b-plan-bottom.png` (what the plan has to cover)
- **Problem:** not opened yet (the proposed envelope does not respect the limit given in the request).

## 11 · Widen the envelope (during the design)

The design stage stopped by itself after two rounds, about 87 minutes and $0.99 of its $1.00: "The envelope has no more of the money.
Widen it to go on, or stop here." It was in step 3 of 5, the architecture. Requirements (86 KB), 13 screens with their drawings, a plan and
two architecture documents were already in the copy. Activity and Home both said what was waiting and offered the way on.
Rounds exported: [rounds/01-design](rounds/01-design/report.md).

In the dialog the money was set to $2.50. The rounds field was pre-filled with 21, more than the work's 14 and more than the 20 a person can
give; it was set back to 14. Round 3 started by itself.

Pictures: [Ranzip, stopped](ranzip/11-widen-envelope.png) · [Oficina, requirements](oficina/11-widen-envelope.png) ·
[Ranzip, dialog](ranzip/11b-widen-dialog.png) · [Oficina, data model](oficina/11b-widen-dialog.png)

Seen on the way:

- 6 of 13 executions had failed by then, at the limits of a single run (300 000 ms, among others), while both rounds ended "Done". Home lists
  the run of round 2 as "Failed".
- The fingerprint the widen dialog shows is of the envelope being replaced: it stays the same when the new values change, and the command
  sends no fingerprint.
- The dialog says "Any command runs inside the copy", while the work's page says no command runs.
- With its window behind others, the conversation's card kept saying "Running, $0.75" after the work had stopped; it was right once in front.

## 04 · Requirements and screens

After round 3 the work stopped for the review ("step 4 of 5"): $2.39 of $2.50 and 169 of 180 minutes used. Rounds exported:
[rounds/02-design](rounds/02-design/report.md). Requirements (21 groups of criteria, with a list of assumptions and 11 open questions) and
17 screen drawings for 13 screens, grouped by requirement, with a preview that runs no script.

Pictures: [Ranzip, requirements](ranzip/04-requirements.png) · [Oficina, requirements](oficina/04-requirements.png) ·
[Ranzip, screens](ranzip/04b-screens.png) · [Oficina, order screen](oficina/04b-screens.png)

## 05 · Architecture, plan and cost

The Plan tab lists who does what (269 steps, 538 tool calls, about $1.60) with a "done when" for each task. The Cost tab shows the planning
spent and what is proposed for the build: $7.00, 360 minutes, 20 rounds.

Pictures: [Ranzip, plan](ranzip/05-architecture.png) · [Oficina, API](oficina/05-architecture.png) ·
[Ranzip, cost](ranzip/05b-cost.png) · [Oficina, plan](oficina/05b-cost.png)

Seen on the way:

- In the 1280×820 window the review is a narrow column, the preview shows a few hundred pixels of a screen, and the button to ask for a
  change and the review fingerprint are far below the fold.
- `ranzip work proofs` exits 3 while criteria are unproved, and `tools/evidence-round.mjs` stopped on it. Fixed on
  `fix/evidence-export-unproved`; the round was exported with the fixed script from a copy of the data folder.

## 06 · Ask for a change before Start

Review fingerprint before: `d55b…4efc`. The request answered two of the open questions (a session expires after 30 idle minutes, not 8 hours;
the shop runs Node 24, so `node:sqlite`) and confirmed the others. Round 4 started at once.

Pictures: [Ranzip, request](ranzip/06-change.png) · [Ranzip, sent](ranzip/06b-change-sent.png)

The change was applied by round 4 ($0.08) and touched only what was asked: the session's idle time, `node:sqlite` and the open questions
(rounds exported: [rounds/03-change](rounds/03-change/report.md)). The time of the envelope ran out in that round, and the work's page went
from "step 4 of 5: your review" back to "step 1 of 5: requirements" ([picture](ranzip/06c-review-reset.png)): the review and Start are not
offered, and another widening ($3.20, 260 minutes) and another round are needed to get them back. Home lists round 4 as "Failed" and the
work's page as "Done" with "Stopped: the work took longer than 712521 ms".

Round 5 ($0.71) went back to the architects and ran out of money without ending any stage: after a change the coordinator has to end
requirements, screens and architecture again with `work.stage_done`, and it had called it only once, for the first review (rounds exported:
[rounds/04-recover](rounds/04-recover/report.md)). The envelope was widened again, to $4.00 and 300 minutes. The money field of the widen
dialog shows a comma ("4,8") with the application in English.

Rounds 6 ($0.13) and 7 ($0.19) walked the stages again and the review came back: $3.49 spent, "step 4 of 5"
([picture](ranzip/06d-review-again.png); rounds exported: [rounds/05-review-again](rounds/05-review-again/report.md)). In all, one change of two
answers cost four rounds (4 to 7), about $1.10 and three widenings of the envelope. `work.stage_done` refused to end the architecture until the
chief architect had run again, although the files already held the change; its first try stopped at 80 tool calls reading documents of 197, 112
and 58 KB, and the coordinator recorded a lesson about it.

## 07 · Start the build

The review's fingerprint was `ce7e…5183` (before the change: `d55b…4efc`). The developer's AI assistant pressed **Start the build**, with no
further confirmation, on the build envelope the plan proposed: $7.00, 360 minutes, 20 rounds, software-engineer and code-reviewer, commands
in a contained copy and a local browser. Round 8 started and the 17 tasks went to the board.

Pictures: [Ranzip, Start](ranzip/07-start.png) · [Oficina, tasks](oficina/07-start.png) ·
[Ranzip, building](ranzip/07b-building.png) · [Oficina, decisions](oficina/07b-building.png)

Seen on the way:

- What the build may reach is listed per agent in the Plan tab, far from the Start button; the Cost tab, next to it, gives money, time and
  rounds only.
- The list of work says "round 1 · $0.00" while the header says "Round 8".

## 08 · Close and reopen in the middle of a round

The application was quit with ⌘Q while round 8 had one run waiting for the model and the coordinator waiting for it; it ended at once
(rounds exported while it was closed: [rounds/06-closed-mid-round](rounds/06-closed-mid-round/report.md)). Reopened, Home showed "1 in
progress" and the round "Waiting for sub-runs"; no person's action was needed. The run that had been waiting went on once the old process's
lease ran out, and was running commands again within a few minutes.

Pictures: [Ranzip, before](ranzip/08-close.png) · [Oficina, API](oficina/08-close.png) ·
[Ranzip, reopened](ranzip/08b-reopened.png) · [Oficina, plan](oficina/08b-reopened.png)

## 09 · Questions

The work asked no question of its own. The one thing that waited for the person was a lesson the coordinator wrote about its own failed
architecture task ("To remember", in the Inbox); it was kept.

Pictures: [Ranzip, to remember](ranzip/09-asked-to-remember.png) · [Oficina, decisions](oficina/09-asked-to-remember.png) ·
[Ranzip, a run's title](ranzip/09-run-title.png) · [Oficina, plan](oficina/09-run-title.png)

Seen on the way:

- The page of a run takes the whole of its input as its title: the list of the 17 tasks filled the window in heading type.

## 10 · A change during the build

In the work's page, "Change what is being built": the customer's quote page says how many days the link is still valid. The card then said "A
change waits: the architects plan it in the next round. The other tasks go on", with Approve disabled until there is something to approve.

Pictures: [Ranzip, request](ranzip/10-change-during-build.png) · [Oficina, quote page](oficina/10-change-during-build.png) ·
[Ranzip, waiting](ranzip/10b-change-waits.png) · [Oficina, quote page](oficina/10b-change-waits.png)

Seen on the way:

- After 25 minutes of round 8 the envelope still said $0.00 and 0 minutes used: it moves only when a round ends.
- A command run by the work cannot listen on any socket, not even on loopback (`EPERM`), so no test of a web system can start it and ask it
  for a page ([#188](https://github.com/LuisPeixoto/ranzip/issues/188), a known limit; a running application is offered one port through
  `app.start`). The team rewrote its HTTP tests to call the request handler in process (the work's own problem 4).

Round 8 ended after 120 minutes at the limit of one round (7 200 000 ms), reported as "Done": 7 of 15 activities done, $1.84 of the
build's $7.00 spent, 121 of 360 minutes. The 89 tests in the copy pass when run outside the work's sandbox. One activity (the order state
machine) produced no file in two delegated attempts, both stopped at the step limit of one execution (the work's problem 5). The change asked
during the round was not planned in it; round 9 started with the architects planning it. Total spent so far, read from the usage records:
$5.26. Round exported: [rounds/07-build-round-8](rounds/07-build-round-8/report.md).

The plan of the change arrived in round 9: one new activity (T18, seven criteria of its own) and one changed contract (A20). The page
marks T10 and T12 to T17 as "Changes" as well, with nothing different in their own text: they come after or use what changed. The first
**Approve the change** was refused: "What the copy holds is not the change you read: look at it again." The round was still running and the
architects had edited `tasks.json` again (a checker had refused their first two versions). The page showed the new fingerprint, the content
was read again (same new activity and contract) and the second approval went through. The approval is bound to what was read, as it should.

Pictures: [Ranzip, planned](ranzip/10c-change-planned.png) · [new activity](ranzip/10d-new-task.png) ·
[approve](ranzip/10e-approve-change.png) · [refused](ranzip/10f-approval-refused.png) · [Oficina, quote page](oficina/10c-change-planned.png),
also as [10d](oficina/10d-new-task.png), [10e](oficina/10e-approve-change.png) and [10f](oficina/10f-approval-refused.png).

## 12 · Errors

- **Date:** 2026-12-24
- **Round 10** ended at the limit of one round (120 minutes), $1.62. The quote editor (T9) and the order list (T11) both ended on the step limit
  of a run: "the task is too big". They block the eight activities after them. The plan's own checker allows a task no more than six
  criteria, and that did not keep these two small enough.
- The activities blocked while the change waited still said "Waits for the person to approve the round-9 plan change" two hours after it was
  approved.
- **A permission that covers nothing.** The code reviewer was delegated `read:src/**` and was refused every file under `src/` ("This
  execution has no permission to read workspace:src/app.js"). A grant only understands a `*` at its end, so `src/**` is the prefix `src/*`
  followed by a literal star (`pattern_matches` in `ranzip-core/src/permission.rs`). The run spent its 12 steps being refused and nothing
  said the grant was empty. Not blocking; for Phase 29.
- **A limit of ADR-0103 seen in use.** The crew gave `code-reviewer` only `read:*` and `review:code`. It asked for `exec:workspace` to run the
  tests and the coordinator gave it, by rule, with no question to a person. The ADR states this ("the crew is where a member starts, not its
  limit"). The work page lists the grants under **Decisions by agents above**; the work's journal records each one as a `problem`.

Pictures: [Ranzip](ranzip/12-limits.png) · [Oficina, work order](oficina/12-limits.png). Round exported:
[rounds/09-build-round-10](rounds/09-build-round-10/report.md).

The tests of the copy after round 10, run outside the sandbox: 145 pass, 1 fails (the quote send, part of the unfinished T9).

Round 11 lasted 13 minutes ($0.10). The coordinator found that T11 had written its files and tests before stopping, and that what made it too
big was three route guards it claimed to provide. It also found a real hole in the built code: an attendant or technician sending `DELETE`,
`PUT` or `PATCH` got 405 instead of the route's 403. The split and a new activity (T19, the guards, proved by tests) came back as a change to
approve, which was read and approved (19 activities). The coordinator's summary of the round says a split is "in force" without approval;
the page asked for it, because a new activity came with it.

Pictures: [Ranzip, split](ranzip/12b-split.png) · [new guard task](ranzip/12c-new-guard-task.png) ·
[approve](ranzip/12d-approve-split.png) · [Oficina, order list](oficina/12b-split.png) · [users](oficina/12c-new-guard-task.png) ·
[order](oficina/12d-approve-split.png).

## 11b · Widen the envelope (during the build)

- **Happened:** round 12 ($1.07, 89 minutes) used the last of the 360 minutes and the work stopped: "The envelope has no more of the time.
  Widen it to go on, or stop here." 11 of 19 activities done, the audit screen (T13) failed, five blocked behind it. In the copy, 197 tests
  pass and 2 fail (both of the audit screen). Total spent so far: $8.07. Round exported:
  [rounds/11-time-spent](rounds/11-time-spent/report.md).
- **A change that was already pointless.** The plan showed "Split T9: it ended on its limit while another change waited", though T9 had been
  finished in round 12. It was dropped, and the next one in line appeared: the same for T13, which had failed. That one was kept.
- **The widen dialog proposed the wrong values:** $10.50 of money (not what ran out), 30 rounds (above the 20 a person can give) and the
  same 360 minutes (what had run out). Set to $7, 720 minutes and 20 rounds. Round 13 started.

Pictures: [Ranzip, time spent](ranzip/11c-time-spent.png) · [stale split](ranzip/11d-stale-split.png) ·
[pre-filled dialog](ranzip/11e-widen-prefill.png) · [values given](ranzip/11f-widen-time.png) ·
[Oficina, audit trail](oficina/11c-time-spent.png) · [quote editor](oficina/11d-stale-split.png), also as
[11e](oficina/11e-widen-prefill.png) and [11f](oficina/11f-widen-time.png).
- Round 13 planned the split of T13: a new activity (T20, the guards of the audit path) and T13 without them. It was read and approved
  ([Ranzip](ranzip/12e-split-t13.png), [Oficina](oficina/12e-split-t13.png)); 20 activities.

## 12f · The money runs out: switch to the free models

- **Where:** round 14, 17:48, with $9.35 of the $10 of this run spent (all on `deepseek-v4.1-flash`).
- **Done:** on **AI models**, `beam-contributor` and `iceman-contributor-free` turned on, Beam made the default and DeepSeek turned off.
- **Seen:** the run already under way kept calling DeepSeek for a few more steps and then **failed**: "No model can answer this request:
  opencode-go/deepseek-v4.1-flash: the model is turned off" (started 17:47, ended 17:49). A run does not move to the new default when its
  model is turned off. The next runs used `beam-contributor`, at $0, and the total stayed at $9.35. Nothing was paused or restarted.
  Finding for the audit: the screen does not warn that turning a model off ends the runs that are using it.

Pictures: [Ranzip](ranzip/12f-switch-to-free.png) · [Oficina, order list](oficina/12f-switch-to-free.png).
- Round 15, on the free model, planned the split of T15 (too big for its step limit) into three test files: T15 (races), T21 (secrets and
  install) and T22 (state table, frozen quotes, link). No criterion was lost and no contract changed; approved (22 activities).
  [Ranzip](ranzip/12g-split-t15.png) · [Oficina, new order](oficina/12g-split-t15.png).

## 12g · Two empty rounds on the free model

- **Happened:** rounds 16 and 17 took under three minutes each and changed nothing. On `beam-contributor` the coordinator wrote that it
  would delegate T15, T21 and T22 in parallel and ended its turn without calling the tool. The work stopped: "2 rounds in a row changed
  nothing. Say what is in the way, or stop here."
- **Good:** the guard against spinning worked, and both rounds cost nothing.
- **Findings for the audit:** the message asks to "say what is in the way", but the page offers no field for it, only **Continue** and
  **Stop**; and the Inbox says of the same stop that the work "needs more room: its envelope is spent", which is not the reason.
- **Done:** **Continue**.

Pictures: [Ranzip, inbox](ranzip/12h-inbox-wrong-reason.png) · [stopped](ranzip/12i-stopped-no-change.png) ·
[Oficina, stock](oficina/12h-inbox-wrong-reason.png) · [users](oficina/12i-stopped-no-change.png).
- Round 18 did the same: the coordinator wrote "Let me check the missing files" and ended. With nothing running, the default became the
  other free model, `iceman-contributor-free`, `beam-contributor` was turned off and **Continue** was pressed again.
  [Ranzip](ranzip/12j-iceman-default.png) · [Oficina, dashboard](oficina/12j-iceman-default.png).
- **Round 19 on Iceman** (about 59 minutes, $0) delegated again and wrote the four missing proof files: races, state table and links,
  secrets and install, and the shop-day walk (T15, T22, T21, T16 done). Only the final self-check (T17) was left.
- **Findings for the audit, round 19:** the team committed a debug script at the root of the project (`tmp_debug_walk.mjs`); problems
  5, 6, 10, 11, 13, 15 and 20 were set to "fixed" or left open and then all rewritten as "wont fix", although the fix texts say the tests
  now pass; and one review run failed because the model asked for more than 6 tool calls in a turn.

## 13 · Proofs and review: green, and broken

- **Asked:** round 21 ended with a question. 245 tests passed, the independent review approved with no blocking finding, the command
  proofs passed, and 11 screens failed the screen comparison. The team asked to have them accepted by name ("no defects").
- **Checked first:** the work's copy was cloned, the system was run and used in a headless browser (first-run setup, users, parts, work
  order with a photo, diagnosis, quote, customer link, stock take, delivery, dashboard, audit, export), at 390 px wide.
- **What worked:** the customer link (approve, and 404 for an unknown link), no negative stock (409), refusals by role (403), and no
  screen overflowed on a phone.
- **Three blocking defects the tests do not catch:**
  1. **No work order can be opened without a photo.** A browser sends the empty file field; the system answers 400 "Only JPEG and PNG
     images are allowed." The tests send no file field.
  2. **No quote line can be created from the quote screen.** Saving stores only lines that already exist, and the page says "Quote
     saved." **The team had noticed:** `test/walk.test.js` says so in a comment and inserts the lines into the database, so the walk,
     the proofs and the review all passed.
  3. **An attendant cannot mark an order delivered**, although the requirements and the button say they can (403).
- Also: the hand-over holds a debug script (`tmp_debug_walk.mjs`) and no README.
- To test what comes after the quote, two lines were inserted into the database of the test clone only; the work's copy was not touched.

Pictures: [Ranzip, question](ranzip/13-question-screen-proofs.png) · [Oficina, order refused](oficina/13b-order-without-photo-refused.png) ·
[quote not saved](oficina/13b-quote-not-saved.png) · the walk before the fix, `oficina/13f-before-fix-*.png`.

## 13b · Ranzip: the answer could not be given

- **Happened:** text typed into "Or answer in your own words" vanished within seconds: the screen behind reads the work again, and the
  dialog cleared its fields on each read. Once that was fixed, the answer was refused ("The answer is not one of those offered."): a
  question with options takes only an option, yet the dialog offered the box.
- **Done:** both blocked the step, so both were fixed on `fix/question-keeps-answer` (the test for the first fails without the fix),
  and checked in the running app. The defects went to the team through **Change what is being built**, and the question was answered
  "3 - Other". The page said the change waits for that answer. Round 22 started.

Pictures: [Ranzip, typed](ranzip/13c-answer-typed.png) · [wiped](ranzip/13c-answer-wiped.png) · [change asked](ranzip/13d-change-defects.png) ·
[answered](ranzip/13e-answer-other.png) · [Oficina, quote](oficina/13c-answer-typed.png) · [quote](oficina/13c-answer-wiped.png) ·
[quote](oficina/13d-change-defects.png) · [order](oficina/13e-answer-other.png).
- **Two figures for the spend.** The Home screen says $9.61; the usage records of the models add up to $9.35. Both are under the $10 of
  this run. Why they differ was not investigated here; it goes to the audit.

## 13c · The fix is planned and approved

- **Happened:** round 22 planned the change asked in 13: T23 (the empty photo field), T24 (new quote lines are saved, typed values are
  kept, tests create lines only over HTTP) and T25 (the attendant delivers, the debug file goes). The contracts of the four endpoints
  involved change and no other; read and approved (25 activities).

Pictures: [Ranzip, planned](ranzip/13f-fix-planned.png) · [approve](ranzip/13g-approve-fix.png) ·
[Oficina, quote](oficina/13f-fix-planned.png) · [order](oficina/13g-approve-fix.png).

## 13d · The fix checked in the browser: two right, one worse

- **Happened:** round 23 implemented T23 to T25. 250 tests passed and the independent review approved. A new question asked for the same
  11 screens to be accepted.
- **Checked:** the fixed copy was cloned and used again from first-run setup.
  - An order opens without a photo (fixed).
  - An attendant delivers a ready order (fixed).
  - **The quote screen is worse:** "Add labour line" and "Add parts line" now answer 400 "Choose an action.", so no line can be added at
    all. The screen sends `add_labour` and `add_parts`; the route only lets `save`, `add` and `remove` through. The tests send `add`,
    which the screen never sends.
- **Done:** the cause went back through **Change what is being built**, and the question was answered "3 - Other (describe)". 17 of 20
  build rounds and 610 of 720 minutes were used.
- **Finding for the audit:** an option that says "describe" gives no place to describe; only the change box does.

Pictures: [Ranzip, question](ranzip/13h-add-line-refused.png) · [second change](ranzip/13i-second-change.png) ·
[Oficina, line refused](oficina/13h-add-line-refused.png) · [again](oficina/13i-second-change.png).

## 13e · The test machine's session ended in the middle of round 25

- **Happened:** the app and the tools stopped at about 20:45, while round 25 was planning the second fix (the assistant's own session
  ended; the work was not at fault).
- **Checked:** the app was opened again at 21:52. It put the interrupted run back in the queue by itself (`recovered requeued=1`) and
  round 25 went on. Nothing had to be asked or repeated by hand.

## 13f · Second fix planned, and the envelope widened again

- **Happened:** round 25 planned one new task, T26: the quote route accepts the two actions the screen sends, and a test posts exactly the
  button values and field names read from the rendered screen. Only one contract (A18) changes. Read and approved.
- **Envelope:** 19 of the 20 build rounds were used, so it was widened to 30 rounds. A first try asked for 900 minutes too and was
  refused with the reason: the ceiling in the permissions is 720 minutes. The time and the money (USD 7.00) stayed as they were.
- **Findings for the audit:** the dialog again proposed USD 10.50, above the budget of this phase, and it says that a value passes the
  ceiling only after the button is pressed.

Pictures: [Ranzip, planned](ranzip/13j-t26-planned.png) · [approve](ranzip/13k-approve-t26.png) · [widen](ranzip/13l-widen-for-fix.png) · [past the ceiling](ranzip/13m-widen-past-ceiling.png) ·
[Oficina, planned](oficina/13j-t26-planned.png) · [approve](oficina/13k-approve-t26.png) · [widen](oficina/13l-widen-for-fix.png) · [ceiling](oficina/13m-widen-past-ceiling.png).

## 13g · All three defects fixed, checked from a clean clone

- **Happened:** T26 was built (round 26) and its problem marked fixed. The committed copy was cloned and used again from first-run setup,
  in every role, at 390 px and 1280 px.
- **Works:** orders without a photo; quote lines added with the screen's buttons, typed values kept, total USD 39.90; the customer
  approves and rejects from the link; repair, ready and delivery by the attendant; CSV download for the manager.
- **Refused as it should be:** an unknown link (404); an expired link; starting a repair without stock (409, "1 needed, 0 in stock");
  the technician on Users, Dashboard, Audit and the CSV (403); the CSV without signing in (redirect).
- **Checked:** the audit trail shows the SHA-256 of a session token, never the cookie.
- **Test data changed by hand:** the expiry date of one link, in the throwaway database, because a link lasts 7 days.
- **Small findings, not sent back:** after a link expires the order still says "Waiting for the customer's answer"; "Send quote" with an
  unsaved line says to add a line; the new-user form asks for "Your name".
- **Ranzip finding:** the round 25 checkpoint committed `docs/architecture/.api.md.ranzip-18f45438ee73feb2.tmp`, the temporary file of
  a write that was interrupted when the app closed (13e). It would go to the person with the delivery.

Pictures: [Ranzip](ranzip/13n-walk-phone.png) · [Ranzip, again](ranzip/13n-walk-desktop.png) ·
[Oficina at 390 px](oficina/13n-walk-phone.png) · [at 1280 px](oficina/13n-walk-desktop.png).

## 13h · Ranzip fixed, the screens accepted by name, the question answered

- **Fixed on the way:** `fix/checkpoint-temporary-files` leaves the temporary file of an interrupted write out of a checkpoint, and takes
  out one committed earlier. The test failed before the change. The app was rebuilt from `main` with this fix and the earlier one that
  keeps the prices (both not merged yet), and opened again while the work waited.
- **Accepted:** 12 approved screens, by name, one confirmation each, after every one had been seen in the running system. The team's
  question said 11 and listed 12.
- **Done:** answered "1 - Accept … so I can deliver".

Pictures: [Ranzip, screens](ranzip/13o-screens-to-accept.png) · [by name](ranzip/13p-accept-by-name.png) ·
[accepted](ranzip/13q-screens-accepted.png) · [answer](ranzip/13r-answer-deliver.png) ·
[Oficina](oficina/13o-screens-to-accept.png) · [by name](oficina/13p-accept-by-name.png) ·
[accepted](oficina/13q-screens-accepted.png) · [answer](oficina/13r-answer-deliver.png).

## 14 · Delivered

- **Happened:** with the screens accepted, the team handed over in round 28 and the work finished (26 tasks, 121 files, 28 rounds). The
  checkpoint before the hand-over removed the stray temporary file, so the Ranzip fix of 13h held on the real work.
- **Done:** read the confirmation (branch, base, commit, proofs, nothing from the outbox) and pressed **Deliver**. The branch is in the
  person's repository; nothing was merged.
- **Checked:** the delivered tree (`859a9d6`) is the tree of the commit shown. The history is rewritten on the way out, so that a file
  outside the reviewed tree appears in no commit; the temporary file is in none.
- **Finding for the audit:** the confirmation shows the copy's commit (`04aa1df`), which does not exist in the person's repository, where
  the branch ends in `2432c43`.

Pictures: [Ranzip, done](ranzip/14a-done.png) · [button](ranzip/14b-deliver-button.png) · [confirmation](ranzip/14c-deliver-confirm.png) ·
[delivered](ranzip/14d-delivered.png) · [Oficina](oficina/14a-done.png) · [button](oficina/14b-deliver-button.png) ·
[confirmation](oficina/14c-deliver-confirm.png) · [delivered](oficina/14d-delivered.png).

## 15 · Undone and delivered again

- **Done:** **Undo delivery**, read what it does, confirmed. The branch was gone (only `main`, the starting commit) and the review went
  back to "Handed over". **Deliver** again gave the same commit and tree as the first time.

Pictures: [Ranzip, undo](ranzip/15a-undo-button.png) · [confirmation](ranzip/15b-undo-confirm.png) · [undone](ranzip/15c-undone.png) ·
[again](ranzip/15d-deliver-again.png) · [delivered](ranzip/15e-delivered-again.png) · [Oficina, undo](oficina/15a-undo-button.png) ·
[confirmation](oficina/15b-undo-confirm.png) · [undone](oficina/15c-undone.png) · [again](oficina/15d-deliver-again.png) ·
[delivered](oficina/15e-delivered-again.png).

## 16 · Real use, from a clean clone

- **Done:** the delivered branch was cloned into an empty folder. Its tests ran outside the sandbox: **252 of 252, none skipped** (in the
  sandbox one is skipped, the one that opens a socket). No data folder, database or temporary file is in the repository.
- **Used:** from first-run setup, in every role, at 390 px and 1280 px (22 pictures each): three orders, one with a photo; search; a
  cancellation; a quote with labour and a part; approval and rejection from the link; repair, ready, delivery; stock, users, dashboard,
  audit, CSV; a password change, after which the old password is refused.
- **Refused as it should be:** a second answer on the link, an unknown link (404), an expired link, a repair without stock (409), the
  manager's screens and the CSV for the other roles (403), and pages after signing out.
- **Test data changed by hand:** the expiry date of one link, because a link lasts 7 days.
- **Not verified:** a real phone, and two people at once from two machines.

Pictures: [Ranzip, delivered](ranzip/16-real-use-phone.png) · [again](ranzip/16-real-use-desktop.png) ·
[Oficina at 390 px](oficina/16-real-use-phone.png) · [at 1280 px](oficina/16-real-use-desktop.png).

## 17 · Maintenance, asked in the Assistant

- **Done:** merged the delivered branch in the person's repository, then asked in a new conversation for one small change: an order whose
  customer link expired must say so, instead of "Waiting for the customer's answer".
- **Happened:** the plan was one piece of work on the existing project: USD 1.00, 30 minutes, 4 rounds, the software engineer alone.
  Approved, and the work started.
- **Error:** the answer of the assistant failed afterwards ("The model failed 3 times in a row … the response broke off"), on the free
  model; the plan had already been proposed and waited for its approval.

Pictures: [Ranzip, request](ranzip/17a-maintenance-request.png) · [plan](ranzip/17b-maintenance-plan.png) ·
[Oficina, request](oficina/17a-maintenance-request.png) · [plan](oficina/17b-maintenance-plan.png).

## 17b · Maintenance delivered, the earlier behaviour intact

- **Happened:** one round, about 8 minutes of work, no cost: three files changed (72 lines) with a test over HTTP.
- **Done:** read the review and pressed **Deliver**; merged the branch in the person's repository.
- **Checked:** `node --test` in a clean clone: **253 of 253**. The whole walk of 16 was run again on that clone, with the same answers,
  and the order with an expired link now says "The customer link has expired.". The technician is still offered "Send the quote again"
  there and used it; the attendant, whose view the picture shows, never had that button.
- **Findings for the audit:** the work was proposed with no reviewer and was delivered although the review says nobody but its author
  reviewed it (no review is asked of work that did not come from approved requirements); the summary of the deliverable is shown as raw
  Markdown in one block.

Pictures: [Ranzip, done](ranzip/17c-maintenance-done.png) · [review](ranzip/17d-maintenance-review.png) ·
[confirmation](ranzip/17e-maintenance-deliver.png) · [delivered](ranzip/17f-maintenance-delivered.png) ·
[Home at the end](ranzip/17g-maintenance-used.png) · [Oficina, done](oficina/17c-maintenance-done.png) ·
[review](oficina/17d-maintenance-review.png) · [confirmation](oficina/17e-maintenance-deliver.png) ·
[the new message](oficina/17f-maintenance-delivered.png) · [again](oficina/17g-maintenance-used.png).
