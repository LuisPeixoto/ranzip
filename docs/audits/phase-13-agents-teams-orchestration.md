# Audit: agents, teams and orchestration (Phase 13)

2026-11-29 · commit `c8e184a` (v0.12.0) · audited by reading the code of Phases 5 and 6 against
[sections 2 to 14](../engineering-guidelines.md) of the guidelines, with the questions written in the
[template](README.md). Status: **closed** with v0.13.0: every finding is fixed or dropped with its reason.

## Scope

Looked at:

- **Agents** (`ranzip-agents`, `ranzip-hub`): versions, the agent file, import and export, archiving, the model allow-list and
  what a run is built from.
- **Skills**: folders and zips, their limits and how their files are read.
- **Evaluations**: isolation, checks, the judge and comparison.
- **Delegation and teams** (`ranzip-runtime`, `ranzip-agents`): limits, budgets, approvals and cancellation down the tree,
  recovery after a crash and what the tree costs.
- **The faces**: `ranzip mcp serve` for agents and teams, and the screens of the app for agents, teams, evaluations and the
  work tree.

Left out: workflows, projects and the workforce (Phase 14) except where they add up the cost of a tree, and the full pass
over the interface (Phase 16).

## Findings

A security finding is fixed first. Every finding is an issue in the milestone
[v0.13.0](https://github.com/LuisPeixoto/ranzip/milestone/4). A row marked **†** names a suspicion from reading the code: it is
proved with a test that fails at the start of its branch, which removes the mark, or dropped with a note here.

| # | Section | Finding | Severity | Issue | Fixed in |
|---|---|---|---|---|---|
| F1 | 6, 13 | The root's list of models does not hold below the first level of delegation. The planner checks a child's model against its immediate parent's binding only, and `AgentBinding::of` keeps the child's own list. A lead allowed only `demo` asks B (default `demo`, allowed `*`), and B asks C (default another provider): C runs. MCP sampling inside a child uses the child's own list too. Code: `crates/ranzip-agents/src/delegation.rs`, `crates/ranzip-runtime/src/run.rs`. | High | [#90](https://github.com/LuisPeixoto/ranzip/issues/90) | `fix/model-list-down-the-tree` |
| F2 (dropped) | 6 | A zipped skill can pass the total size limit by lying in its headers. `Budget::take` is given the size from the zip header; the real read is capped per file only (2 MB). A zip claiming 0 bytes per entry passes 200 files of 2 MB, past the 10 MB total. Code: `crates/ranzip-agents/src/skills/library.rs`. **Dropped:** the zip reader refuses an entry larger than its header says, for stored and deflated entries, so the total holds. The test stays as a guard (`a_zip_cannot_pass_the_total_size_by_lying_in_its_headers`). | None | [#91](https://github.com/LuisPeixoto/ranzip/issues/91) | `fix/skill-zip-sizes` |
| F3 | 6 | Importing an agent file can widen its access unseen, and `--skills` joins an unchecked name. Importing over an existing slug makes a new current version with whatever tools and access the file holds, and nothing says what widened. `ranzip agent import --skills DIR` joins a skill name from the file to DIR before it is validated (`..` or an absolute name). The file is read without a size limit, and CRLF in the instructions changes the version hash. Code: `crates/ranzip-cli/src/agents.rs`, `crates/ranzip-agents/src/format.rs`. The line-ending part was dropped: the reader already turns CRLF into LF before it hashes. | Medium | [#92](https://github.com/LuisPeixoto/ranzip/issues/92) | `fix/agent-import` |
| F4 | 6 | Archived agents still run directly, and so does a team with an archived member. The planner refuses an archived agent, but `prepare_agent_run` and `prepare_team_run` do not look, so the CLI, the app and `ranzip.run_agent` run one. Code: `crates/ranzip-hub/src/agents.rs`, `crates/ranzip-hub/src/teams.rs`. | Medium | [#93](https://github.com/LuisPeixoto/ranzip/issues/93) | `fix/archived-agents` |
| F5 | 8, 13 | Cancelling a run while it is delegating can be undone. `delegate()` does not look at the cancellation between planning, creating the children and suspending. The cancel waits 15 seconds, then cancels the children, whose end wakes the parent, which resumes with *cancelled* results. Code: `crates/ranzip-runtime/src/run.rs`, `engine.rs`. | High | [#94](https://github.com/LuisPeixoto/ranzip/issues/94) | `fix/cancel-during-delegation` |
| F6 | 6, 8 | Siblings that delegate at the same time pass the cap of 32 runs per tree. The count of descendants is read and the children are created without anything holding the two together, so eight siblings can each add eight. Code: `crates/ranzip-runtime/src/run.rs`. | Medium | [#95](https://github.com/LuisPeixoto/ranzip/issues/95) | `fix/delegation-cap-race` |
| F7 | 8 | A crash between suspending the parent and starting its children leaves the tree stuck for ever. The parent is committed as waiting before the children are started, and `recover` does not include runs still `Created`. A crash before the commit leaves created children that count against the cap, so the retry can be refused. Code: `crates/ranzip-runtime/src/run.rs`, `engine.rs`. | High | [#96](https://github.com/LuisPeixoto/ranzip/issues/96) | `fix/delegation-recovery` |
| F8 (dropped) | 7, 8 | A run waiting for its children has no time limit of its own. A child that never settles holds the whole tree for ever. Code: `crates/ranzip-runtime/src/engine.rs`. **Dropped:** with F7 fixed, a child fails to settle only while it runs inside its own limits, or while it waits for a person (an approval or a pause) who is the one to answer. A time limit on the parent would answer for them. Written in the guide. | None | [#97](https://github.com/LuisPeixoto/ranzip/issues/97) | `fix/delegation-recovery` |
| F9 | 6, 7 | The time and step limits of a run are not shared by the tree. Every child gets the parent's whole remaining active time and full iteration count, and children's active time is not added to the parent, so a root limited to 60 seconds can work for minutes. ADR-0030 and `docs/orchestration.md` say otherwise. Code: `crates/ranzip-agents/src/delegation.rs`. Also found: the active time of a run did not include its last step. | Medium | [#98](https://github.com/LuisPeixoto/ranzip/issues/98) | `fix/tree-limits` |
| F10 | 7 | Sharing a nearly spent budget gives each child at least one unit. A parent with one tool call left gives eight children one each. Code: `crates/ranzip-agents/src/delegation.rs`. | Low | [#99](https://github.com/LuisPeixoto/ranzip/issues/99) | `fix/tree-limits` |
| F11 | 12 | What a cancelled tree spent never reaches its root. `reconcile_children` stops when the parent is no longer waiting, so the department spend undercounts and the root's own cost shows as less than it was. Code: `crates/ranzip-runtime/src/engine.rs`, `crates/ranzip-workforce/src/service.rs`. | Medium | [#100](https://github.com/LuisPeixoto/ranzip/issues/100) | `fix/cancelled-tree-cost` |
| F12 | 13 | The children of an evaluation read and write their own agent memory. The evaluator turns agent memory off for the case's run, but the planner does not pass it on, so an evaluation with delegation is not isolated. Code: `crates/ranzip-agents/src/evals/run.rs`, `delegation.rs`. | Medium | [#101](https://github.com/LuisPeixoto/ranzip/issues/101) | `fix/eval-isolation` |
| F13 | 13 | Evaluation checks about tools look only at the first run of the tree. `tool_used`, `tool_not_used` and `max_tool_calls` ignore the children's calls, so *did not use shell* passes when a child did; `max_cost_usd` passes on a model with no known price. Code: `crates/ranzip-agents/src/evals/checks.rs`. | Medium | [#102](https://github.com/LuisPeixoto/ranzip/issues/102) | `fix/eval-isolation` |
| F14 | 13 | A child is told about agents and skills its narrowed access does not give it. The prompt of a child is built from the agent's own access, not from the grants left after narrowing; a root run without an agent skips the model and loop checks. Code: `crates/ranzip-agents/src/runner.rs`. The second half of the suspicion (a run without an agent skips the model and loop checks) was dropped: such a run has no list to enforce and is in no chain. | Low | [#103](https://github.com/LuisPeixoto/ranzip/issues/103) | `fix/model-list-down-the-tree` |
| F15 | 11 | Interface text on the agent, team and run screens is outside the catalogue, and the lint misses it. Plurals built with a suffix, key names and short words are written in the components, so they stay in English in every language. `tools/check-text.mjs` does not see them. The lint was tightened and found 182 such texts across the app; the ones on agent, team and run screens are fixed, the rest are [#111](https://github.com/LuisPeixoto/ranzip/issues/111) (Phase 16). | Low | [#104](https://github.com/LuisPeixoto/ranzip/issues/104) | `fix/agents-text` |
| F16 | 11 | The case and team editors find the wrong field by matching English error words. `CaseEditor.svelte` and `TeamEditor.svelte` mark a field by looking for `name` or `slug` in the backend's sentence. | Low | [#105](https://github.com/LuisPeixoto/ranzip/issues/105) | `refactor/reasons-agents` |
| F17 | 4, 8 | Agent screens show empty or incomplete states while loading or after an error. Evaluations say there are no cases before loading; the run view hides a failure to load the tree, so approvals waiting below can be missed; a team's recent work shows only runs already in memory. | Medium | [#106](https://github.com/LuisPeixoto/ranzip/issues/106) | `fix/agents-screens-states` |
| F18 | 11 | The work tree lacks set positions, and a delegation error is announced on every poll. `TreeView` items have no `aria-setsize` or `aria-posinset`; the `role=alert` of `DelegationCard` is announced again at each refresh. | Low | [#107](https://github.com/LuisPeixoto/ranzip/issues/107) | `fix/agents-screens-states` |
| F19 † | 9 | Guides about agents and orchestration say what the code does not do. The time given to children (`docs/orchestration.md`), a Skills page that does not exist (`docs/skills.md`), every interface string being in the catalogue (guidelines), team versions and remaining budget per child (`design/surfaces.md`). | Low | [#108](https://github.com/LuisPeixoto/ranzip/issues/108) | `docs/phase-13` |
| F20 | 2, 13 | Evaluation suites never run in CI, and the command line cannot evaluate with a scripted model. No job runs the starter agents' suites, and `ranzip eval run` registers only the demo model. | Medium | [#109](https://github.com/LuisPeixoto/ranzip/issues/109) | `feat/quality-suites` |
| F21 | 2 | End-to-end tests cover no chat, delegation, work tree, evaluation matrix or team editor. The only scenario that touches agents and teams opens the two pages and looks for an alert. | Low | [#110](https://github.com/LuisPeixoto/ranzip/issues/110) | `test/e2e-phase-13` |

## Checked, nothing found

| Section | What | How |
|---|---|---|
| 6 | A child's grants are the intersection of its agent's and its parent's, by what each grant covers | `ranzip-core/src/permission.rs` tests, `ranzip-agents/tests/delegation.rs` |
| 6 | An answer to an approval must name the call and the run it belongs to | `ranzip-runtime/src/engine.rs` (`decide`), `ranzip-runtime/tests/delegation.rs` |
| 6 | The depth of a delegation comes from the stored parent, never from what the model sent | `ranzip-runtime/src/run.rs`, depth-limit test |
| 6 | Skill paths cannot leave the skill, and links are refused | `ranzip-agents/tests/skills.rs` |
| 13 | The judge wraps and defuses the rubric, the task and the answer, and reads the reply strictly | `ranzip-agents/src/evals/judge.rs` tests |
| 12 | Every run, sub-runs included, records the agent version it used | `ranzip-agents/tests/delegation.rs`, `ranzip-hub/tests/agents.rs` |

## Not verified

- Reasoning, batches and the new provider requests against the **real** Anthropic, OpenAI, Gemini and Ollama services: they are tested against mock servers with the documented shapes; no keys were used.
- Borrowing between sub-runs under real concurrency with slow models; it is tested with one worker, and the lock that guards it with the engine's tests.
- The end-to-end scenarios run on Linux only (macOS has no WebDriver for its web view; Windows is [#27](https://github.com/LuisPeixoto/ranzip/issues/27)). The new screens were looked at in the app on macOS: the replay comparison, reasoning and shared notes, a team's page and the evaluations tab. Not looked at in the app: the replay dialog, the team versions list in full, importing a team file, an evaluation waiting for a batch, and the smallest window.
- Migrations 18 and 19 are tested from databases built by the tests, not from a copy of a long-used data folder.
