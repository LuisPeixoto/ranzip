# Audit: work, the envelope and the isolated copy (Phase 19)

2026-12-07 · from `23447a7`'s parent (v0.18.0) to the merge of `feat/desktop-conversations` · audited by a security review of each branch that touched
permissions, commands, git or the work service (read-only reviewers that read the code, then tests written to fail first, and mutation checks that a guard
really fails without its fix), Rust, TypeScript and design checks, and by running the built app (debug build, throwaway data folder, seeded work).

## Scope

Looked at: the sandbox moved to `ranzip-sandbox` and its own folders and toolchains; the envelope, the policy step and delegation; `workspace.read|search|edit`;
the isolated copy and its delivery; `exec.run` and `exec.fetch`; `web.search` and `web.read`; the work record, its store (schema 27) and the work service with its
coordinator and tools; lessons in memory; the assistant's four operations and `works.*`; the command line (`ranzip work`), MCP (`ranzip.works`, `ranzip.work_control`,
`ranzip.answer_work`), the window's commands, the Work screen and its decisions, Settings › Web search, and renaming and deleting conversations.

Left out: how well a **real** model coordinates (see *Not verified*), and the engine and sandbox behind the runs, audited in earlier phases.

## Findings

Found by a review or by a test written for the branch, and fixed before the branch was merged. They were not opened as issues one by one because none outlived its
branch; the gaps that remain are issues, below.

| # | Section | Finding | Severity | Fixed in |
|---|---|---|---|---|
| F1 | 6 | A command could be run in a folder it did not name, or find its program inside it; own folders were not validated and toolchains could be read through private paths | High | `feat/sandbox-command-confinement` |
| F2 | 6 | The envelope's lift of an approval was a deny-list (a tool added later was lifted); it is an allow-list, with a second line (`NEVER_UNATTENDED`), more denied programs, interpreters named by their base name, and `agent:` entries that must be in `agents` | High | `feat/runtime-envelope-policy` |
| F3 | 6 | A repository could run code through a filter in its nested `.git`, replace objects, borrow another's objects (alternates), or move `HEAD`; the copy now refuses them, is a `--no-local` clone opened with no global config, is checked with `fsck` and delivers only the reviewed tip | High | `feat/tools-git-worktree` |
| F4 | 6 | A command could signal outside its group, write the copy's `.git`, name a program outside the workspace, or be a line too long to read before approving; the card is quoted and cut, fetch refuses risky project files, and concurrency is bounded | High | `feat/sandbox-exec-run` |
| F5 | 6, 13 | A model's text with line breaks could pose as the person's answers in the next round's prompt; every model-written item is one line | High | `feat/work-service` |
| F6 | 6, 8 | A pause or a stop that landed while the next round was being decided was overruled, and the run of a round that had ended could still start; transitions name the states they expect and a late call from an ended round changes nothing | High | `feat/work-service` |
| F7 | 7 | Pausing and resuming discarded what the round had spent, so the budget never dropped; the usage is charged when a round is ended | Medium | `feat/work-service` |
| F8 | 8 | A deliverable stayed after a continue and finished the work after one round, and a work could end with questions unanswered or on a commit that missed the last changes | Medium | `feat/work-service` |
| F9 | 6 | A run whose record was deleted left its round running for ever, and the disk limit was checked only between rounds | Medium | `feat/work-service` |
| F10 | 6 | The tools of the coordinator were not bound to the round that is going, and relied on policy alone for the right to use them | Low | `feat/work-service` |

## Checked, nothing found

- **Approvals cannot be made up** (6, 13): an answer is bound to its question's hash, given once by a person, never automatic; starting and widening are plan steps always
  answered in the window or at a terminal, with no `--yes`, never through a tool, MCP or a model (tests in `ranzip-work`, `ranzip-cli` and `ranzip-assistant`).
- **Injection** (6, 13): a coordinator that tries to push, fetch, send out or run a shell gets a refusal or waits for a person; text planted in a goal, a summary or a lesson shows as one line
  and cannot start a section of a prompt; a planted lesson is only a proposal that waits.
- **Proof** (13): a deliverable names calls that must be commands of that round that ran and exited by themselves; a call of another round, a tool that is not a command, or a failed call is refused.
- **Recovery** (8): a round written before its run was made, and a work left half-started after the program stopped, are picked up; the upgrade from schema 26 starts from the committed `schema26.sql`.
- **Catalogue** (9): every operation and read tool is described, every built-in tool is in the tools guide (`tools_index.rs`), and what the catalogue says about asking again agrees with the sensitivity table.
- **Interface** (4, 11): the types, the unit tests of the pure rules, the design, text and translation checks pass; the screens were looked at in the built app (see below).

## Not verified

- A whole piece of work with a **real model**: done once, on one small task (a crate whose `add` subtracted; the limits were two agents, three rounds, `cargo test` only). One free model, in one round, with a scripted plan; it found the fault, changed `a - b` to `a + b` without touching the test, a reviewer checked it, and the proof was a `cargo test` that exited 0. The source repository was not touched, the copy was removed on discard, and no secret was found in the data folder. The run also found a bug, fixed on the way: `ranzip work continue` did not take up a round whose program had ended ([#177](https://github.com/LuisPeixoto/ranzip/issues/177)). Larger tasks, several rounds, other models and the assistant planning with a real model were not tried ([#161](https://github.com/LuisPeixoto/ranzip/issues/161), [#173](https://github.com/LuisPeixoto/ranzip/issues/173)).
- `exec.run` on a real **Windows** machine and the Work screen driven end to end ([#173](https://github.com/LuisPeixoto/ranzip/issues/173), [#175](https://github.com/LuisPeixoto/ranzip/issues/175)).
- The new texts in Portuguese, Spanish and Chinese read by native speakers ([#174](https://github.com/LuisPeixoto/ranzip/issues/174)).

## Gaps that remain

| Issue | What is not done |
|---|---|
| [#166](https://github.com/LuisPeixoto/ranzip/issues/166) | `/proc` readable on Linux, `setsid` escapes the process group |
| [#167](https://github.com/LuisPeixoto/ranzip/issues/167) | Dependencies are fetched with the whole network on |
| [#168](https://github.com/LuisPeixoto/ranzip/issues/168) | No resource limits on commands |
| [#169](https://github.com/LuisPeixoto/ranzip/issues/169) | The copy's `.git` is sealed only on macOS |
| [#170](https://github.com/LuisPeixoto/ranzip/issues/170) | The limit of agents at once is per delegation |
| [#171](https://github.com/LuisPeixoto/ranzip/issues/171) | Retention does not know which work a run belongs to |
| [#172](https://github.com/LuisPeixoto/ranzip/issues/172) | The proof is not tied to the criteria |
| [#173](https://github.com/LuisPeixoto/ranzip/issues/173) | Try work on Windows and Linux, and with a real model |
| [#174](https://github.com/LuisPeixoto/ranzip/issues/174) | Translations not read by native speakers |
| [#175](https://github.com/LuisPeixoto/ranzip/issues/175) | An end-to-end scenario for the Work screen, and 960×600 in every language |
