# Audit: permissions without interruption (Phase 23)

2026-12-12 · commit `fix/coordinator-contained-instructions` merged on `main` · the engineer who built it, with read-only review agents for
Rust, silent failures and security (a different pass from the one that wrote the code).

## Scope

The promise of [ADR-0103](../adr/0103-permissions-without-interruption.md): one approval at the start, no question during the task, at most
one confirmation at the end, and nothing leaves the computer without the outbox. Looked at: the Rust crates changed by the phase, the
refusals, the outbox and its release, the single approval, and **one real run with a real model** on a throwaway home and repository.
Left out: the desktop screens (type-checked, tested and built, not looked at on a display), Windows and the Linux sandbox (not run here).

## The real run

OpenCode Go, free models only (`muse-spark-1.3-contributor` for the coordinator, `beam-contributor` for the coder and the reviewer), a
throwaway `RANZIP_HOME`, a small Node project with a local bare repository as `origin`, the key read from a file into the environment of
one command and never written anywhere. The plan came from the assistant; it was approved once.

| | Work 1 (before the fix) | Work 2 (after the fix) |
|---|---|---|
| Goal | `slugify` with tests | `reverseWords` with tests |
| Plan | contained, crew of two, outbox `git-push:origin/*` and `http:hooks.example.test` | the same |
| Questions to a person | **1** (the coordinator asked whether it could run the tests, push and notify) | **0** |
| Requests answered by a superior | 2 (`exec:workspace` for the reviewer, given by the coordinator, recorded) | 2 (the same) |
| Items in the outbox | **0** (the push and the notice were never attempted) | **2**, pending: the push of the branch and the `POST` |
| Result | code and tests written and reviewed, stopped at the question | done in two rounds, 5 of 5 tests pass in the copy |
| Left the computer | nothing | nothing: the bare remote has no new branch, the notice was not sent |
| Cost | $0.00 (free models) | $0.00 (free models) |

What the run proves: a whole task, with two agents, a reviewer that needed a permission it lacked and got it from the agent above without a
person, and two things that would leave the computer held for a person. What it does not prove: anything about money (the free models
report no price), a larger task, or other models.

## Findings

| # | Section of the guidelines | Finding | Severity | Fixed in |
|---|---|---|---|---|
| 1 | 3 (product), 13 (AI quality) | The coordinator was told "commands you may run without asking: none (every command asks the person)" in a contained work, and that "you cannot push … the person does those". A real model believed it, stopped with a question, and never queued the push or the notice. The scripted tests could not show this: their models do what the script says. | High for the promise | `fix/coordinator-contained-instructions`: the record and the instructions say that nobody is asked in a contained work, list the outbox, and say a queued call is the expected result. Proved by work 2 |
| 2 | 3 (product) | `ranzip work show` printed `commands: none` for a contained work, which reads as "every command asks". | Medium | the same branch: it says "any, inside the copy" and shows the outbox |
| 3 | 8 (resilience) | A plan proposed with `ranzip assistant --model X` is checked against X, and `ranzip plan approve` in another process runs the work on the `default` alias. With no `default` set the approval is refused before anything starts, with the reason and what to do, but after the person has approved. | Low | not changed: it is a CLI-only effect of `--model` being per command. In the app the model is a setting and both steps agree. Set `[alias] default` or pass the same `--model` |
| 4 | 11 (CI) | The Windows job failed Clippy on helpers of `one_approval.rs` that only its non-Windows test used. | Low | `fix/one-approval-test-windows` |
| 5 | 11 (CI), 8 (resilience) | The preflight said "git is not installed" on Windows, which refused every plan there: the `PATH` lookup did not try `.exe`. | High on Windows | `fix/find-program-windows`, with a test |
| 6 | 11 (CI) | **The Windows job was already red at the v0.22.0 release commit**: eight scripted tests in `ranzip-work` (`calls`, `organisation`, `permission_modes`, `report`, `rounds`) need a command to run, and on Windows `exec.run` refuses to run one because the system cannot confine it. Phase 23 added more of the same kind (the outbox tests) and one test whose path `git worktree add` rejects (`\\?\`). | Medium | `fix/windows-tests-that-need-a-command`: the path is fixed; the tests that need a command return early on Windows, and the Windows-only test whose premise is out of date ("a command waits for a person") is `#[ignore]` with the reason. **They are skipped there, not passing.** The real gap is the missing isolation of [ADR-0104](../adr/0104-isolating-commands-on-windows.md) |

## Checked, nothing found

- **Only a person releases.** `release`, `discard` and `settle` refuse an `agent:` name in any spelling, and the engine refuses an automatic
  release; tests in `ranzip-work/tests/outbox.rs` and `ranzip-runtime/tests/outbox.rs`.
- **Exactly once.** A hash bound to the exact call, a state that moves `pending → releasing → sent`, and an item found `releasing` is never sent
  again by itself; a failure after the call was made is also left in doubt.
- **Refusals say what to do instead**, on every refusal path (table test).
- **Secrets.** The key was passed through the environment only; the report and every file this phase committed were searched for it.

## Not verified

- A real model with a **price**: the free models report $0, so the cost accounting of a contained work was not exercised live.
- A **release** of the two items. It is the person's action; it was not done here, so the real `git push` and `POST` of a release were proved
  with the scripted run (`one_approval.rs`) and not with a real model.
- **Linux** (Landlock) and **Windows**: no run on either by hand. On Windows about twenty scripted tests that need a command to run are skipped (finding 6), so what Phase 23 does with commands is proved there only by the tests that do not need one. Windows keeps asking for commands ([ADR-0104](../adr/0104-isolating-commands-on-windows.md)).
- **The screens**: no one looked at the review, deliver or Settings screens on a display, at 960×600, in the longest language, or with a
  screen reader. The translations were checked for structure, not read for naturalness.
- Models other than the four free ones named above, and tasks longer than two rounds.
- The residual risks listed in ADR-0103 (a crew is a starting point, `/proc` and process information, socket families, the window's click).
