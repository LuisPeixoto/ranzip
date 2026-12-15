# Phase 26: architects and plan before code, the real run

**Status: not passed yet.** The second run reached the build and stopped there: the provider answered HTTP 401 because the API key had
expired. No release is made until a whole run passes.

## Setup

- The `ranzip` command line, a debug build, on a throwaway data folder. Nothing of the person's own Ranzip was used.
- OpenCode Go, free models only (`beam-contributor`, `iceman-contributor-free`) behind one route; every paid model turned off. The key was
  given in the environment of each command and written to no file.
- The approvals a person gives (the assistant's plan, a question, a change before Start and Start) were typed by the developer's AI
  assistant at a test terminal (`RANZIP_TEST_TERMINAL=1`, which only a debug build honours).
- The system asked for: a mini help desk in Node.js with no dependencies (tickets with states and priority, comments, the roles customer,
  agent and admin, a JSON file, web pages).

## What the runs showed

| Step | Result |
|---|---|
| Team of architects for a medium system | Chief, data, backend, frontend and security, as intended |
| Plan with contracts and dependencies | 13 endpoints and 3 entities, each built by one task, at most 5 per task; data, authentication, domain, routes, screens and tests in that order |
| A change before Start ("comments in their own task") | One new task, two changed, seven left as they were |
| Start, and the tasks on the project's board | Ten tasks made, moved by the work as the build went |
| Build to delivery | Not finished: the key expired after four tasks were done |
| A change after Start | Not run yet |

## Found and fixed

Each with a test that failed first, unless the table says otherwise.

| Found in the run | Fix |
|---|---|
| The first task claimed to build every endpoint and entity, to satisfy the rule that each is built once | A task builds at most 6 |
| An architect stopped at the few steps the coordinator had chosen for it | In a design round each agent gets its own limits |
| An architect stopped at 300 seconds | The architects have 15 minutes |
| An architect could read only the files the coordinator had named, so it could not read before deciding, and lost steps being refused | What the work decides for a task it decides whole: the `files` are left aside |
| `tasks.json` was refused whole for a `description` field, or `limits` in place of `estimate` | Both are read; a misspelt field is still refused |
| `Based on: docs/plan.md (step 3)` was taken as a file that does not exist | A note after a name is left aside; a folder is named as such |
| The round listed agents its stage does not let it ask | It lists its own |
| A review that stopped passing still said to press Start | It says to continue the work |
| Builders were held to a JSON answer the coordinator made up, and a run that had written its files failed for answering in words | The answer's shape is left aside for a planned task |
| A builder spent 16 of its 40 steps because `workspace.search` refused a file as its path | One file can be searched |
| A builder stopped at 300 seconds | The software engineer has 15 minutes (a setting, with no test of its own) |

On the screen, looked at in the running app (Portuguese and English, light and dark, 1280×820 and 960×600): the names of five steps were
cut; the reason a design waits was shown twice; and a work showed the failure of an older round instead of why it waits now.

## Not fixed

- In one round the coordinator listed the same folder 334 times until its 200 steps ran out. The limit holds the damage; the round is lost.
- A run that ends on its time limit does not mark its task as too big: only steps and tool calls do.

## Not verified

- The build to delivery with its proofs, and a change after Start, with a real model.
- Windows and Linux.
