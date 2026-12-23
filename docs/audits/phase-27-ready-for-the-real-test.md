# Phase 27: ready for the real test

**Status: not passed yet.** The problems of the phase are fixed, each with a test that failed before the fix. The exit criterion, the whole
script with a simulated model using only the application, is not met: preparation fails and three steps were not rehearsed
([Done when](#done-when)).

## The problems

| Problem | Cause | Fix | Proof |
|---|---|---|---|
| Test data and accounts delivered ([#193](https://github.com/LuisPeixoto/ranzip/issues/193)) | The system ran in the copy of the work, the delivery fetched every commit, and only the model was told not to | [ADR-0114](../adr/0114-what-a-work-hands-over.md) | `what_a_system_writes_while_it_is_tried_never_reaches_the_copy_of_the_work_and_is_named`, `what_was_in_the_copy_on_the_way_and_is_not_in_the_end_never_reaches_the_persons_repository`, `a_work_that_holds_test_accounts_is_neither_handed_over_nor_delivered_until_a_person_accepts_the_file` |
| Database migrated with no copy ([#147](https://github.com/LuisPeixoto/ranzip/issues/147)) | Migrations ran on the only file | [ADR-0115](../adr/0115-a-copy-before-an-upgrade.md) | `a_database_is_copied_before_it_is_upgraded_and_the_copy_is_the_way_back`, `without_a_copy_the_database_is_not_upgraded` |
| The same call with the same result again and again ([#195](https://github.com/LuisPeixoto/ranzip/issues/195), one of its four items) | Only the counts of steps and calls stopped a run | A warning, then the round ends with the reason ([runtime](../runtime.md)) | `the_same_call_with_the_same_result_is_warned_about_and_then_stops_the_run`, `running_something_again_after_a_change_is_not_repeating` |
| A limited model kept being chosen ([#187](https://github.com/LuisPeixoto/ranzip/issues/187)) | Allocation did not read the rest, the rest was fixed, and a retry only went up a class | [allocation](../allocation.md) | `a_model_at_its_providers_limit_is_not_offered_to_allocation_while_another_can_be`, `a_model_that_cannot_be_reached_is_replaced_by_another_of_its_class_first` |
| A round cut short ([#177](https://github.com/LuisPeixoto/ranzip/issues/177)) | No test, and, found here, a contained work asked a person about a command cut short inside the copy | Taken up without asking, only there | `a_contained_round_cut_short_in_a_command_is_taken_up_and_finished_without_asking`, `outside_a_contained_work_a_call_cut_short_that_reaches_outside_still_asks` |
| `work extend` with no model ([#190](https://github.com/LuisPeixoto/ranzip/issues/190)) | The round was counted before the model was looked for | The last round's model, or no round and the reason | `without_a_model_no_round_is_spent_and_later_the_last_rounds_model_is_used` |
| No way to set a problem aside in the app ([#189](https://github.com/LuisPeixoto/ranzip/issues/189)) | The command and the button did not exist; found here, the team could reopen a person's decision | A button that asks for the reason; the decision is out of the team's reach | `what_a_person_reported_is_not_set_aside_or_made_smaller_by_the_team` |
| No end-to-end scenario for the Work screen ([#175](https://github.com/LuisPeixoto/ranzip/issues/175)) | — | `tools/e2e/work-scenario.mjs` with a scripted model | Runs only on Linux in CI: see [Not verified](#not-verified) |
| Guides out of date | — | [autonomous engineering](../autonomous-engineering.md), [assistant](../assistant.md), the known gaps | `node tools/check-docs.mjs` checks links, not truth |

### Found on the way and fixed

The delivery printed a commit where it named the branch. The envelope counted the design rounds against the build's limits, so the suggested wider
limit was refused, and the coordinator was told "Round 6 of at most 2". **Continue** and **Deliver** were offered when they could not work. Two
confirmations, a problem's text and the title of the proofs were unreadable in Portuguese.

## Security reviews

- **What a work hands over** and **the copy of the database**: in [ADR-0114](../adr/0114-what-a-work-hands-over.md#security-review) and
  [ADR-0115](../adr/0115-a-copy-before-an-upgrade.md#security-review).
- **Repeated calls.** It only ever stops a run; it grants nothing and runs nothing. The result a model sees gains a sentence written by the
  platform. A tool result cannot reset the count: only a successful call that may change something, with a result not seen before, does. A remote
  tool is warned about and not stopped. Residual: a model that varies an argument each time is stopped only by the older limits.
- **A call cut short.** Nobody is asked only when the work is contained and the call acts only inside its copy, under the sandbox. It is not run
  again: the agent is told the result is unknown. Anything that leaves the computer, and every other mode, still asks (tested as a refusal). The
  command cut short may have left the copy half written, which the next proofs see.
- **Setting a problem aside** and **accepting a held file** are commands of the window only, never tools or MCP, and each records who and why. A
  compromised window could call them, as it can the other decisions ([#181](https://github.com/LuisPeixoto/ranzip/issues/181)).

## Done when

*The whole script passes with a simulated model, using only the app.* **Not met.**

| Step of the [script](../evidence/phase-28-script.md) | Result | Proof ([journal](../evidence/phase-27/journal.md)) |
|---|---|---|
| 01 Preparation | **Fails**: no way to set the default model in the app | pictures 01 and 01b of the second rehearsal |
| 02 to 07 Interview to Start | Passed | pictures 02 to 07 |
| 08 Close and reopen | Passed | the record: round 6 finished after the restart |
| 09 Questions, 11 Envelope, 12 Errors, 13 Proofs and review | Passed after the fixes named above | pictures 11 to 13 |
| 10 Change during the build | **Not run** | — |
| 14 Delivery, 15 Undo and deliver again | Passed | picture 14; `git log --all -p` without the password |
| 16 Real use, 17 Maintenance | **Not run** | — |

The first rehearsal prepared the provider and the agents from the command line; only the second did it from the application.

## Found and not fixed

| Finding | Why it matters for Phase 28 |
|---|---|
| The app cannot set the default model (`default_for` in `ranzip-providers/src/registry.rs` gives one only for Anthropic) | **Blocks it** with any other provider, without editing a file |
| The chat offers the catalogue's models for a local server, not the ones it has | A real server would refuse the request |
| Why a work waits is written in English in a translated app | Reading only |
| The list of works counts build rounds; the header of one counts every round | Reading only |

## Triage of the open issues

49 issues were open. Nothing was closed, edited or created.

| Issue | Verdict | Where and why |
|---|---|---|
| #147, #177, #187, #189, #190, #193 | Resolved in this phase | Table above; close when the branches are in `main` |
| #175 | Resolved when the end-to-end run passes | Scenario written, not yet run |
| #195 | One of four items resolved | Phase 29: a time limit does not mark its task; rounds left are not shown. Ignored files shared by proofs: with #172 |
| #161, #196 | Phase 28 | Need real models |
| #170, #171, #188, #194 | Phase 29 | Named by the roadmap |
| #51, #144 | Phase 30 | Named by the roadmap |
| #173, #179, #180, #186 | Phase 31 | Windows and Linux |
| #141 | Phase 31 | Windows tests of key commands |
| #166, #169 | Phase 31 | Linux isolation; proposed, the roadmap names neither |
| #167, #168 | Phase 32 | With the other residual risks |
| #145, #174, #181, #191 | Phase 32 | Named by the roadmap |
| #182 | Phase 32 | The review, deliver and undo screens were looked at here (macOS, pt-BR, light and dark); permissions, screen reader and translations were not |
| #27, #159 | Phase 31 | They need Windows |
| #172 | Partly resolved in 0.25 | Criteria of approved requirements are proved one by one; a work with no requirements still needs only a command that exits 0 |
| #184 | Partly | The scenario walks the design review but does not measure its layout; no `preview.html` |
| #185 | Phase 28 | See what the interview asks with a real model |
| #183 | Deferred | No step of the script needs the MCP list or the journal |
| #158, #162 | Deferred | The panel (⌘J) has no scenario; the plan card was not judged at 960×600 in every language |
| #26, #49, #50 | Deferred | Technical debt, no effect on the script |
| #85 | Deferred to Phase 32 | Areas of an audit not examined |
| #136, #137, #138, #140 | Deferred, after 1.0 or with accounts | New connections; #140 needs real cloud accounts |
| #143 | Deferred | Waits for the GTK stack of Tauri |
| #198 | Deferred | Website, not the product |
| #4 | Deferred | A question for the maintainer |

### Issues to open (drafts)

1. The app cannot set the default model *(before Phase 28)*.
2. The chat offers the catalogue's models for a local server.
3. Why a work waits is English in a translated app.
4. A work with no plan is not linked to a project's tasks.
5. An old version of a code file with an account stays in a delivered branch.
6. A work does not fetch dependencies once at the start; the preflight does not check an agent's `always_ask`.
7. A model that does not exist fails only after the run is created *(Phase 29)*.
8. The demo model answers in English and shows no plan; what it spends counts in the totals *(Phase 29)*.
9. The error for an unknown department does not list the ones there are *(Phase 29)*.
10. An approval is recorded as `cli:unknown` without `USER` and `USERNAME` *(Phase 29)*.
11. Sign-in to GitHub, GitLab and Jira was tried only against mock services *(Phase 30)*.

## Not verified

- The end-to-end Work scenario has not run: it needs Linux (`tauri-driver`).
- No real model was used.
- Linux and Windows: the tests ran on macOS only. `ranzip-core` passes `clippy` for both; the other crates do not cross-compile here (C
  libraries), so their few `cfg` branches were not compiled.
- The Work screen was seen at 960×600 only in Portuguese; screen reader and keyboard were not tried.
