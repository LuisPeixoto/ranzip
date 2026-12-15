# Phase 26: architects and plan before code, the real run

**Status: passed**, on the fourth run. That run was resumed after each fix it called for. It was not repeated from the start with the
final code: the stages that had already passed were not run again.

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
| 4 | Delivery, a change after Start, delivery | Passed |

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

## Not verified

- A whole run from the start with the final code.
- A split of a task that was too big, with a real model: no task of this plan was.
- Windows and Linux with a real model.
