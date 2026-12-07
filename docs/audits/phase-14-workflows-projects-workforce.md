# Audit: workflows, projects and workforce (Phase 14)

2026-11-30 · commit `f15a5a7` (v0.13.0) · audited by reading the code of Phases 7 to 9 against
[sections 2 to 14](../engineering-guidelines.md) of the guidelines, with the questions written in the
[template](README.md). Status: **closed** in v0.14.0: every finding is fixed on the branch named in its row, with a test that failed first.

## Scope

Looked at:

- **Workflows** (`ranzip-workflows`, the workflow parts of `ranzip-core` and `ranzip-store`): the engine, schedules and
  the missed-fire rule, webhooks and their signatures, unattended actions and their confirmations, budgets and what a
  run costs.
- **Projects** (`ranzip-projects`): the task rules and the ticker that starts task runs.
- **Workforce** (`ranzip-workforce`, `ranzip-core::org`, the autonomy rules of `ranzip-runtime`): levels, budgets and the
  figures derived from runs.
- **Skills**, as far as issue [#113](https://github.com/LuisPeixoto/ranzip/issues/113) builds on them: how a skill's
  files are used at run time.
- **Migrations 6 to 8** and their upgrade tests.
- The screens of the app for these areas, as far as they show wrong numbers or text outside the catalogue. The full pass
  over the interface is Phase 16.

Left out: providers, memory, tools and agents (Phases 11 to 13) except where they add up cost.

## Findings

A security finding is fixed first. Every finding is an issue in the milestone
[v0.14.0](https://github.com/LuisPeixoto/ranzip/milestone/5). A row marked **†** names a suspicion from reading the code:
it is proved with a test that fails at the start of its branch, which removes the mark, or dropped with a note here.

| # | Section | Finding | Severity | Issue | Fixed in |
|---|---|---|---|---|---|
| F1 | 6 | A captured signed webhook can be sent again with another delivery id and starts a new run. The signature covers the body only, and a repeat is recognised by the id header, which the sender of the replay chooses. Code: `crates/ranzip-workflows/src/webhook.rs`. | High | [#114](https://github.com/LuisPeixoto/ranzip/issues/114) | `fix/webhook-signature-replay` |
| F2 | 6 | The webhook token is compared with a function that folds the length difference into one byte, so the right token followed by 256 zero bytes is accepted. It needs the token, so it is a correctness defect. Code: `crates/ranzip-workflows/src/webhook.rs`. | Low | [#115](https://github.com/LuisPeixoto/ranzip/issues/115) | `fix/webhook-token-compare` |
| F3 | 6 | A **test run** of an unpublished draft posts an approval reminder to Slack. Test runs ask before every action, and the reminder is counted as unattended, but `remind` does not look at `run.test`. Code: `crates/ranzip-workflows/src/engine.rs`. | Medium | [#116](https://github.com/LuisPeixoto/ranzip/issues/116) | `fix/test-run-reminder` |
| F4 | 6 | The engine runs a step set to *runs without asking* without checking that the version holds a confirmation for it. Publishing and rollback require one, so no current path breaks this; the run itself trusts the stored record. Defence in depth. Code: `crates/ranzip-workflows/src/engine.rs`. | Low | [#117](https://github.com/LuisPeixoto/ranzip/issues/117) | `fix/engine-confirmations` |
| F5 | 6, 13 | A workflow run of a **hired worker** ignores the worker's level, its *still asks* list and its weekly budget: a worker set to *Suggest* changes things when a workflow runs it. The guide and ADR-0039 scope the levels to the runs the workforce starts; a restriction a person set on a worker should hold wherever the worker runs. Code: `crates/ranzip-workflows/src/engine.rs`. | Medium | [#118](https://github.com/LuisPeixoto/ranzip/issues/118) | `fix/workflow-runs-are-shaped` |
| F6 | 6 | A skill's files are not checked against their hashes when they are used: `skill.run` and `skill.read` serve whatever is in `skills/<hash>/`. Code: `crates/ranzip-agents/src/skills/`. | Medium | [#119](https://github.com/LuisPeixoto/ranzip/issues/119) | `fix/skill-files-verified` |
| F7 | 8 | After a pause, a fire that is still inside the two-minute grace is counted as missed when an earlier one was missed too, and does not run. Every 5 minutes, back at 10:05:30: 10:00 and 10:05 are both "missed". Code: `crates/ranzip-workflows/src/host.rs` (`fire_due`). | Medium | [#120](https://github.com/LuisPeixoto/ranzip/issues/120) | `fix/schedule-missed-fires` |
| F8 | 8 | A schedule whose run could not start still records "last fired". Code: `crates/ranzip-workflows/src/host.rs`. | Low | [#121](https://github.com/LuisPeixoto/ranzip/issues/121) | `fix/schedule-last-fired` |
| F9 | 10 | The next fire of a schedule with no time zone is kept when the computer's zone changes, so "daily 09:00" fires once at the old zone's 09:00. Code: `crates/ranzip-workflows/src/host.rs` (`reconcile`). | Low | [#122](https://github.com/LuisPeixoto/ranzip/issues/122) | `fix/schedule-zone-change` |
| F10 | 11 | A **wait until a time of day** has no time zone of its own: a workflow scheduled in another zone waits in the computer's. Code: `crates/ranzip-workflows/src/engine.rs`. | Low | [#123](https://github.com/LuisPeixoto/ranzip/issues/123) | `fix/wait-time-zone` |
| F11 | 12 | What a cancelled run cost is lost from its workflow step: a cancelled loop item counts as zero and lowers the step's cost. A task's stopped run lost it too. Code: `crates/ranzip-workflows/src/engine.rs`, `launcher.rs`, `crates/ranzip-projects/src/service.rs`. | Medium | [#124](https://github.com/LuisPeixoto/ranzip/issues/124) | `fix/cancelled-step-cost` |
| F12 | 7 | Steps that run side by side are each given the whole remaining budget of the run, so a run can spend several times its budget. Code: `crates/ranzip-workflows/src/engine.rs` (`cap`). | Medium | [#125](https://github.com/LuisPeixoto/ranzip/issues/125) | `fix/parallel-step-budget` |
| F13 | 12 | The sidebar's *Spend today* adds up only the runs the app has loaded, and the workforce stops reading at 5,000 runs: both undercount without saying so. Code: `apps/desktop/src/lib/shell.ts`, `crates/ranzip-workforce/src/service.rs`. | Low | [#126](https://github.com/LuisPeixoto/ranzip/issues/126) | `fix/spend-totals` |
| F14 | 9 | ADR-0039 says a *Full* worker is capped only by the organisation's budget; the guide and the code cap every level by the worker's budget too. The code is the stricter one, so the decision is amended. | Low | [#127](https://github.com/LuisPeixoto/ranzip/issues/127) | `fix/workflow-runs-are-shaped` |
| F15 | 5, 8 | A department's lead need not belong to the department. Code: `crates/ranzip-core/src/org.rs`. | Low | [#128](https://github.com/LuisPeixoto/ranzip/issues/128) | `fix/department-lead` |
| F16 | 4, 11 | *Org settings* shows the day the week starts as a disabled field reading "Monday": there is no setting. Code: `apps/desktop/src/lib/components/workforce/OrgSettingsModal.svelte`, `crates/ranzip-core/src/org.rs`. | Low | [#129](https://github.com/LuisPeixoto/ranzip/issues/129) | `fix/week-start` |
| F17 | 2, 10 | The upgrade tests from schemas 5, 6 and 7 insert records whose JSON is `{}` and never read them back through the stores, so a change that makes old records unreadable passes. Code: `crates/ranzip-store/src/schema.rs`. | Medium | [#130](https://github.com/LuisPeixoto/ranzip/issues/130) | `test/migrations-real-data` |
| F18 | 11 | "Budget", "No limit" and the other labels of the run's facts were written in the workflow run view instead of the catalogue. Code: `apps/desktop/src/lib/components/workflows/WorkflowRunView.svelte`. | Low | [#131](https://github.com/LuisPeixoto/ranzip/issues/131) | `fix/workflow-run-text` |
| F19 | 2 | The end-to-end sampling scenario sometimes leaves its run unfinished. The cause: a card's buttons are disabled while another answer is being sent, and the script clicked a disabled button, which does nothing without an error, and counted the request answered. | Medium | [#112](https://github.com/LuisPeixoto/ranzip/issues/112) | `fix/e2e-sampling-race` |
| F20 | 13 | A task given to a team counts in nobody's figures: open tasks and on-time share look only at tasks given to an agent by name. Code: `crates/ranzip-workforce/src/rules.rs`. | Low | [#132](https://github.com/LuisPeixoto/ranzip/issues/132) | `feat/teams-as-workers` |
| F21 | 8 | A loop whose list is written without braces (`trigger.payload.items`) passes the check and every run fails: the text itself is taken as the value. Code: `crates/ranzip-workflows/src/engine.rs` (`start_loop`). Found while fixing F5. | Medium | [#133](https://github.com/LuisPeixoto/ranzip/issues/133) | `fix/loop-bare-path` |
| F22 | 6 | With a system proxy on, the first request of a sign-in to an MCP server on this computer went to the proxy: the HTTP client reads the macOS proxy but not its exceptions. Model providers, the MCP transport, integrations and telemetry already connected directly. Code: `crates/ranzip-mcp/src/oauth.rs`, `crates/ranzip-hub/src/ocr.rs`. Found while running the tests with a proxy on. | Low | [#134](https://github.com/LuisPeixoto/ranzip/issues/134) | `fix/loopback-direct` |

## Checked, nothing found

| Section | What | How |
|---|---|---|
| 6 | Publishing and rolling back require a confirmation for every step that runs without asking, and a changed step loses it | `an_unattended_action_needs_a_confirmation_that_is_recorded_and_dropped_when_the_step_changes` (`ranzip-store/tests/workflows.rs`) |
| 6 | A test run asks before every action | `an_unattended_action_runs_without_asking_but_a_test_run_always_asks` (`ranzip-workflows/tests/engine.rs`) |
| 6 | A signature is checked before a delivery id is remembered, so an unsigned request cannot use one up | `an_unsigned_request_cannot_use_up_a_delivery_id` (`ranzip-workflows/tests/host.rs`) |
| 7 | A spent budget lowers a new run to *Ask* instead of stopping it: written in ADR-0039 and the workforce guide | `crates/ranzip-workforce/src/rules.rs` |
| 12 | The organisation's spend counts every top run, yours included: the field is documented as "spent by everything" | `crates/ranzip-workforce/src/service.rs` |
| 12 | A parent's cost already holds its children's, and figures subtract them once | `spend_counts_each_cost_once_leaves_out_evaluations_and_old_weeks_and_a_manager_includes_its_tree` (`ranzip-workforce/tests/service.rs`) |
| 8 | A schedule that never comes (`0 0 30 2 *`) is accepted and never fires, as the guide says | `docs/workflows.md` (cron), `ranzip-workflows/src/schedule.rs` tests |
| 8 | A schedule in another time zone counts each missed day once across a clock change | `the_missed_rule_counts_each_day_once_across_a_clock_change` (`ranzip-workflows/tests/host.rs`) |
| 8 | The *acted without asking* notice is found by the level at the end of the activity line, which works for every level | `crates/ranzip-workforce/src/service.rs` |

## Found after the audit

- The first Python program on a computer could not finish: compiling the downloaded runtime takes longer than a tool call is given,
  and each retry compiled it again. Found by the Phase 14 live checks; fixed on `fix/python-first-compile` (installing compiles it).

## Not verified

- The sampling scenario's race (F19) was found by reading the app and the script; it appears now and then on CI only, so the fix is confirmed by the runs that follow, not reproduced here.
- Webhooks received from a real GitHub or GitLab service.
- Schedules across a real daylight-saving change on a running computer (the rules are tested with a clock).
