# Phase 26: architects and plan before code, the real run

**Status: passed**, on the fifth run, which went from the first question to the delivery of a change asked after Start. The fourth had
passed too, but was resumed after each fix it called for. A sixth run built the system again with later code and delivered it, with two
screens accepted by name and, in the branch, a data file with test accounts that should not be there.

## Setup

- The `ranzip` command line, a debug build, on a throwaway data folder. Nothing of the person's own Ranzip was used.
- OpenCode Go, free models only, every paid model turned off. The runs started with a route of `beam-contributor` and
  `iceman-contributor-free`; in the fourth run the provider limited `beam-contributor` and it was turned off by hand. The key was given in
  the environment of each command and written to no file.
- What a person approves was typed by the developer's AI assistant at a test terminal (`RANZIP_TEST_TERMINAL=1`, which only a debug build
  honours): the assistant's plan, the change before Start, Start, the answers to four questions, **eleven screens accepted by name**, the
  change after Start and its approval, one widening of the envelope (10 to 14 rounds, 180 to 240 minutes) and the delivery of the branch.
- The system asked for: a mini help desk in Node.js with no dependencies (tickets with states and priority, comments, the roles customer,
  agent and admin, a JSON file, web pages).

## The runs

| Run | Reached | What ended it |
|---|---|---|
| 1 | The design stages | Architects stopped by limits and by refusals they could not act on; fixed |
| 2 | The build, four tasks done | The API key expired (HTTP 401) |
| 3 | The build | A builder said it would write and ended; the coordinator then wrote the whole system itself and marked all eleven tasks done |
| 4 | Delivery, a change after Start, delivery | Passed, resumed after each fix |
| 5 | The same, from the start | Passed, with one fix needed for the second delivery |
| 6 | Design, build and delivery, from the start | Delivered, after two fixes on the way |

## The fourth run

| Step | Result |
|---|---|
| Team of architects for a medium system | Chief, data, backend, frontend and security |
| Plan with contracts and dependencies | Four tasks, 11 endpoints and 6 entities, each built by one task |
| A change before Start ("user management in a task of its own") | One new task and two changed: five tasks |
| Start, and the tasks on the project's board | Five tasks made (`MHD-1` to `MHD-5`), moved by the work as the build went |
| Build | Every file of the product written by the owner of its task; the coordinator's five attempts to write outside `docs/` (helper scripts, the data file, a page) were refused |
| Too big | No task of the plan ended on a limit. One builder's run failed because the model did not answer in 60 seconds, and ran again. The code reviewer, which is not a task, hit its limit three times |
| Delivery | 33 of 33 criteria proved; 16 approved screens, 5 proved and 11 accepted by name |
| A change after Start ("a filter by priority") | One new task (`T6`), no contract changed, the five done tasks left done; approved by its hash |
| Build of the change and delivery | `T6` written by its owner in 12 tool calls; delivered in one round |
| The delivered system, tried by hand | 31 of 31 checks from a clean start: roles, each customer seeing only their own tickets, the allowed states, comments, pages and the filter |

## The fifth run

One model, `iceman-contributor-free`. The approvals were typed by the assistant, as above, and no screen was accepted by name.

| Step | Result |
|---|---|
| Design and plan | Nine tasks. The architects failed seven times, each on one model call longer than 60 seconds; fixed, and the run went on |
| A change before Start | One new task, two others affected |
| Build | Ten tasks, each written by its owner; the reviewer, which has no task, stayed in `docs/`. The eighth task (tests of everything, 24 criteria) hit its 40 steps twice and finished on the third run; a task now meets at most 12 |
| Delivery | Every screen and criterion proved by the platform. The product's own tests passed 26 of 26, and 32 of 32 checks by hand |
| A change after Start ("a filter by priority") | Two new tasks, one contract changed, the built tasks left done. The 120 minutes of the build were spent; the envelope was widened to 240, by the assistant |
| Delivery of the change | Refused: the branch of the first delivery was already there. Fixed. The record of the first delivery, made by the older binary, was then set by hand in the throwaway database, and the branch moved forward |
| The delivered system | 29 of 29 of its tests and 37 of 37 checks by hand, including the filter and each customer seeing only their own tickets |

## The sixth run

The same model and system, to see the last code build from an empty folder. No change was asked for before or after Start.

| Step | Result |
|---|---|
| Design and plan | Seven tasks. A plan with a task of 13 criteria was refused and split. No architect failed |
| Build | Seven tasks, each written by its owner. The second task's first run hit its 40 steps, much of them spent on command lines too long to be run; the next finished it in 16 |
| Rounds | The work stopped saying that two rounds had changed nothing, though they had built everything: fixed. The assistant widened the envelope from 180 to 300 minutes |
| Screen proofs | Three rounds went to proofs the team thought it could not replace, after it replaced a good one with a bad one: the tool now says so. Two screens hold sample tickets; the assistant compared them with the built pages and accepted them by name |
| Delivery | 53 criteria proved, four screens proved and two accepted, 215 minutes. The team set aside its own problem about the old proofs |
| The delivered system | 36 of 36 checks by hand from empty data. Five of the team's six check scripts pass; the sixth, which is no proof, fails on a file the team left |
| What should not be there | The branch holds `data/db.json`, which the server loads: four accounts (the first admin and three test accounts whose passwords are in the team's scripts), three tickets and their comments. It has to be deleted before the system is used |

The lower sections of the built ticket page have no cards, as the drawing has: the comparison does not look at layout.

## Found and fixed

Each with a test that failed first, unless the table says otherwise. Those marked *Phase 25* were in the proofs before this phase.

| Found in a run | Fix |
|---|---|
| The first task claimed to build every endpoint and entity, to satisfy the rule that each is built once | A task builds at most 6 |
| An architect stopped at the few steps the coordinator had chosen for it | In a design round each agent gets its own limits |
| An architect stopped at 300 seconds | The architects have 15 minutes |
| An architect could read only the files the coordinator had named, so it could not read before deciding | What the work decides for a task it decides whole: the `files` are left aside |
| `tasks.json` was refused whole for a `description` field, or `limits` in place of `estimate` | Both are read; a misspelt field is still refused |
| `Based on: docs/plan.md (step 3)` was taken as a file that does not exist | A note after a name is left aside; a folder is named as such |
| The round listed agents its stage does not let it ask | It lists its own |
| A review that stopped passing still said to press Start | It says to continue the work |
| Builders were held to a JSON answer the coordinator made up, and a run that had written its files failed for answering in words | The answer's shape is left aside for a planned task |
| A builder spent 16 of its 40 steps because `workspace.search` refused a file as its path | One file can be searched |
| A builder stopped at 300 seconds | The software engineer has 15 minutes (a setting, with no test of its own) |
| The screen index named `.md` files and the refusal only said that no requirement had a screen | It says a screen is an `.html` file and shows a row |
| The plan under review showed tasks as done, from the coordinator's notes of the design | The plan has no state before Start |
| The coordinator wrote the system and marked every task done | Only the tasks build a plan: the coordinator writes `docs/`, a task is done only after a run of its owner wrote it, and the hand-over needs all done |
| In the manual and automatic modes a task's owner could not write, though the review said it could | The owner of a planned task gets the access the review showed |
| *Phase 25:* a proof called the interface broken because a wrong password was answered with 401, so that screen could never pass | 401, 403 and 409 after a step are refusals, like 400 and 422 |
| *Phase 25:* a screen accepted by name still held the hand-over when a step of its old proof could not be done | A step that cannot be done fails the proof; it does not make the page broken |
| *Phase 25:* the system kept its data in its own folder; each proof changed it, each hand-over committed it, and the review was always of an older commit: the work could never be handed over | The work is committed before a proof and put back after it |
| No change could be asked for after Start in a system with a sign-in: the files of the architecture were kept in the record, which refused a sentence about a password as a secret | The record keeps their hashes; a task that reads as a secret is named when the plan is checked |

Found after the fourth run:

| Found by | Fix |
|---|---|
| A security review: a walk that names no words could take a failed sign-in for a refusal, and the copy's folder was compared as written | A refused step is accepted only with words to find; both folders are resolved |
| A security review: a task could be marked done without its owner doing anything, and a run asked without a task could write the product | The owner must act; a run with no planned task keeps to `docs/` |
| Run 5: the architects' model calls ended at 60 seconds | A delegated agent waits for a model call as long as the work does |
| Run 5: one task held 24 criteria and twice hit its limit | A task meets at most 12 criteria |
| Run 5: a built task would have been measured again when a change was planned | A built task that did not change is not measured again |
| Run 5: a second delivery was refused | The branch is moved forward, only from the commit delivered before |
| A second review: a task retried with a stronger model lost its mark and could not write the code | The mark stays in every permission mode |
| A second review: a command that failed counted as work | Only one that ends well counts |
| A second review: moving a delivered branch could rewrite one checked out, being rebased, or a symbolic ref | It moves by a fetch that is not forced; a symbolic ref is left alone |
| A second review: the screen said a later delivery adds the branch, and lost the undo | It says the branch moves, and keeps the undo |
| Run 6: every task built, and the work stopped saying two rounds changed nothing. *Phase 25:* each proof commits the copy, so the round's end found nothing | A round whose changes a proof committed counts as progress |
| Run 6: the team did not know that proving a screen again replaces its proof | The tool says so |
| Run 6: the team committed data so that the screens found sample records | The team is told to list what the system writes in `.gitignore` and to commit no sample records (instructions, with no test) |
| The gate: tests of replanning sometimes stopped a round before the scripted model had taken its turn | The tests wait for it |

On the screen, looked at in the running app (Portuguese and English, light and dark, 1280×820 and 960×600): the names of five steps were
cut; the reason a design waits was shown twice; and a work showed the failure of an older round instead of why it waits now.

## Not fixed

- A screen whose drawing holds sample records ("ticket #102") cannot be found by a proof: most of the eleven accepted screens were these.
  A person looks at them and accepts them.
- What the team writes while it **tries** the system (`app.start`) is still committed in the copy. In this run a data file with password
  hashes and sessions of test users was in commits made before the proofs were fixed. The delivered tree does not have it, but the history
  of the delivered branch does.
- When a provider limited one model of a route, the allocation of delegated agents kept choosing it; it had to be turned off by hand.
- A change approved when no round is left waits for `ranzip work extend`. The change shows its cost, not the rounds left.
- In one round the coordinator listed the same folder 334 times until its 200 steps ran out. The limit holds the damage; the round is lost.
- A run that ends on its time limit does not mark its task as too big: only steps and tool calls do.
- The built system starts with the password `admin` for its first user: the free model chose it, and the approved requirements did not
  say otherwise.
- Nothing keeps what a system writes while it is tried, or what the team seeds for a screen proof, out of the delivered branch. In the
  fifth run these were files the server does not load; in the sixth it was the data file itself, with test accounts. The team is told
  not to, and the person reads the branch before merging.
- Two problems of medium weight stayed open on the record of the fifth run (a race on the first set-up, which the team said it fixed).
- A screen proof takes a refusal of one of its steps as a refusal, and a walk whose words were on the page before its steps does not
  tell a failed sign-in apart (see [ADR-0109](../adr/0109-proof-at-hand-over.md)).
- With a free model the build is slow and can run past the time of the work: the coordinator spends many steps checking by hand.

## Not verified

- A change before and after Start with the very last code: the sixth run asked for none.
- The last instruction, to keep the system's data out of the branch, with a real model: it was written after the sixth run delivered.
- A split of a task that was too big, with a real model: no task of this plan was.
- Windows and Linux with a real model.
