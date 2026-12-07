# Audit: the assistant and its plans (Phase 18)

2026-12-06 · commits `84f431f` (v0.17.0) to `3df3c15` · audited by the reviewers of each branch (Rust, TypeScript and a security review
for the plan model, the executor, the tools, MCP and the window's commands), by tests written to fail first, and by running the app
(debug build, throwaway data folder, scripted models) with the assistant screen and panel, light and dark.

## Scope

Looked at: the plan model and its rules of approval, the store (schema 26), the read tools, `plan.propose` and its validation, the
executor and its recovery, the built-in assistant, the command line (`ranzip assistant`, `ranzip plan`), the MCP tools
(`ranzip.assistant`, `ranzip.plans`, `ranzip.answer_plan`), the window's commands, the Assistant screen, the ⌘J panel, plans in the Inbox,
and the five examples the phase was asked to do, with text that tries to steer the assistant. The security review is in
[ADR-0090](../adr/0090-the-assistant-and-its-plans.md#security-review).

Left out: how well a **real** model plans (see *Not verified*), and the engine behind the runs a plan starts, audited in Phases 11 to 14.

## Findings

Found by review or by a test written for the branch, and fixed before that branch was merged, test first. They were not opened as
issues one by one, because none outlived its branch; the gaps that remain are issues, below.

| # | Section | Finding | Severity | Fixed in |
|---|---|---|---|---|
| F1 | 6 | Some steps that change what runs on its own, who a team is or who manages a project did not ask again; a task could name many dependencies, or one twice | High | `f64687a` |
| F2 | 6 | A cancelled MCP call could still start, or keep its run going, after the client gave up on it | High | `b8e080c`, `6ac8e0e` (`fix/mcp-cancel`) |
| F3 | 6 | Text that could hide, reorder or draw on a terminal reached the screen in plans, and a symbol selector after a control character slipped through | High | `633d2e3`, `e5811ec` |
| F4 | 8 | `ranzip assistant` showed no answer for a run that ended before the command looked; macOS CI also raced on it | Medium | `48b9b4f` (`fix/follow-finished-runs`) |
| F5 | 11 | The sentences of the assistant and of applying a plan could not be translated | Medium | `abbcbd3`, `28d8f7c` |
| F6 | 4 | The plan card's answers wrapped over two lines, and a creation was named by more than its verb | Low | `2f79a74` |
| F7 | 4 | The space between a page header and what is under it was twice the design's in Settings, Memory, Documents and Workforce ([#156](https://github.com/LuisPeixoto/ranzip/issues/156)) | Low | `4789261`, `2118c2d`, `65b5162` (`fix/page-title-gap`) |

F10 of the [Phase 17 audit](phase-17-interface.md) is the same finding as F7, fixed here. The controls under those headers are still
underline tabs where the design draws a segmented control; that is listed in
[design system](../design-system.md#known-differences).

## Checked, nothing found

- **An approval cannot be made up** (6, 13): automatic, anonymous, wrong-hash and replaced decisions are refused in the plan's own model,
  and a plan cannot skip, widen or alter what a person answered (`e8a9ca6`); the command line and MCP add their own refusals
  (`ba7b2b5`, `5680754`).
- **Injection** (6, 13): text that tries to steer the assistant, planted in agents, tasks, runs and the screen it is told about, changes
  nothing and is shown as data (`b68db90`).
- **Recovery** (8): plans applied, refused and interrupted against real services, the program ended between a step and its result, and a
  repository that fails the Nth write (`ae574b3`, `3311171`).
- **Bounds and data** (7, 10): plans are bounded, kept by tenant and by revision, refuse secrets and go with their runs (`6c00a92`); the
  upgrade from schema 25 starts from the committed `schema25.sql`.
- **The catalogue** (9): a missing operation, an example the validator refuses or a stale reference fails the build (`6b3bf90`).
- **Evaluations** (13): six cases of what a good plan has and lacks, each with a plan that passes and one that fails, so a case cannot
  quietly stop judging (`1c9300a`).
- **Interface** (4, 11): every screen of the window, the Assistant among them, fits the smallest, usual and wide windows in every
  language (`d991e3b`); the thread, the settings and the plan card's rows are tested as pure functions.

## Gaps that remain

| Issue | What is not done |
|---|---|
| [#158](https://github.com/LuisPeixoto/ranzip/issues/158) | An end-to-end scenario for the panel |
| [#159](https://github.com/LuisPeixoto/ranzip/issues/159) | Ctrl+J in WebView2 on Windows |
| [#160](https://github.com/LuisPeixoto/ranzip/issues/160) | The list of conversations reads only the newest 500 runs |
| [#161](https://github.com/LuisPeixoto/ranzip/issues/161) | A real model has not been tried |
| [#162](https://github.com/LuisPeixoto/ranzip/issues/162) | The assistant at 960×600 in every language, by eye |
| [#163](https://github.com/LuisPeixoto/ranzip/issues/163) | Renaming and deleting conversations |
| [#164](https://github.com/LuisPeixoto/ranzip/issues/164) | A test that the catalogue's "asks again" says what the sensitivity table does |

The choices that were made on purpose, and why, are listed in the ADR under *Left by design*.

## Not verified

- **A real model** has not planned any of the five examples; every test drives a scripted model, and the evaluations grade plans made by
  hand. How often a real model proposes a plan the validator accepts at the first try is unknown
  ([#161](https://github.com/LuisPeixoto/ranzip/issues/161)).
- **Windows and Linux** were not looked at by eye: they get the checks of the end-to-end job, and the window starts there. ⌘J on Windows is
  untried ([#159](https://github.com/LuisPeixoto/ranzip/issues/159)).
- **No screen reader** read the Assistant, the panel or the plan card; focus and keyboard behaviour were tested in code, and on macOS by hand.
- **960×600** in every language was covered by the end-to-end layout scenario, not looked at screen by screen
  ([#162](https://github.com/LuisPeixoto/ranzip/issues/162)).
- The machine this was built on spends about 26 seconds creating the first HTTP client (a macOS system call), so one test that cancels a
  stream was skipped there; it passes in CI.
