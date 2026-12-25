# Phase 28: building Oficina from the application

**Status: the exit criterion is met on macOS.** Oficina was delivered, every step of [the script](../evidence/phase-28-script.md) has its
pictures, and the [illustrated document](../evidence/phase-28/README.md) is complete. It was not reached without changing Ranzip on the way:
two defects blocked the run and were fixed during it.

The run: the application built from `main`, a throwaway data folder, OpenCode Go with `deepseek-v4.1-flash` until the money of the phase was
nearly spent, then that provider's free models. What a person approves was approved by the developer's AI assistant, acting on the window.
The terminal was used to start the application, to turn models off, to export rounds, to read records, and to merge, clone, run and test what
was delivered. The full account is in the [journal](../evidence/phase-28/journal.md).

## The steps

| # | Step | Result |
|---|---|---|
| 01 | Preparation | Done. 16 models were turned off with the command line. |
| 02 | Interview | Done. The assistant asked no question and went to the plan. |
| 03 | Plan | Done. The envelope proposed was above what the request allowed. |
| 04, 05 | Requirements, screens, architecture | Done after two widenings of the envelope. |
| 06 | Change before Start | Done, at four rounds and about USD 1.10. |
| 07 | Start | Done. |
| 08 | Close and reopen | Done. The round went on with nothing asked, twice (once by accident). |
| 09 | Questions | The work asked three, two of them to have screens accepted. |
| 10 | Change during the build | Done, planned in the next round and approved. |
| 11 | Envelope | Widened six times in all. |
| 12 | Errors | Tasks too big were split; three blocking defects went back to the team. |
| 13 | Proofs and review | 12 screens accepted by name. Proofs and review had passed a broken system. |
| 14, 15 | Delivery, undo, deliver again | Done. The delivered tree is the reviewed one. |
| 16 | Real use | Done from a clean clone, every screen in every role, at 390 and 1280 px. |
| 17 | Maintenance | Done: one round, delivered, the earlier behaviour intact. |

## What was built

A Node web system with no dependency outside Node: 121 files, 28,497 lines, 26 tasks, 28 rounds (7 of design). Its tests, run outside the
work's sandbox from a clean clone: **252 of 252** at delivery and **253 of 253** after the maintenance.

## Cost

| | |
|---|---|
| `deepseek-v4.1-flash` | USD 9.35 (3,104 calls) |
| Free models (`beam-contributor`, `iceman-contributor-free`) | USD 0.00 (865 calls) |
| Tokens of all calls | 46.0 million in, 5.6 million out |
| A first run, lost before its build | about USD 2.56, not counted above |
| Agents at work on the build | 652.7 minutes |

The Home screen says USD 9.61 where the usage records add to 9.35; why was not investigated. The plan estimated the build at about USD 1.60
and its envelope had spent USD 6.07 at the end.

## The measures of Phase 29 and after

| Measure | This run |
|---|---|
| Delegated runs that failed | 47 of 133 (35%) |
| Calls made by the coordinator | 1,681 of 3,927 (43%) |
| Money spent by the coordinator | USD 5.56 of 9.34 (59%) |
| Questions between Start and delivery | 3, and several stops for the envelope |
| Blocking defects found after "done" by use | 3, then 1 introduced by the fix |

## Findings

| Severity | Finding | Where |
|---|---|---|
| Critical | Tests written around defects pass the proofs and the review: the system was handed over unable to open an order without a photo | [#202](https://github.com/LuisPeixoto/ranzip/issues/202) |
| High | Text typed into a question was erased by the screen's refresh, so it could not be answered | Fixed |
| High | The temporary file of an interrupted write was committed to the work's checkpoint and would have been delivered | Fixed |
| High | A permission with a star in the middle covers nothing and says nothing | [#203](https://github.com/LuisPeixoto/ranzip/issues/203) |
| High | A third of delegated runs fail; estimates are far below what tasks need | [#209](https://github.com/LuisPeixoto/ranzip/issues/209) |
| Medium | Testing a provider replaced the prices of its catalogue (found in the first run) | Fixed |
| Medium | A question with options offered a box whose text was always refused | Fixed |
| Medium | Turning a model off fails the runs using it | [#204](https://github.com/LuisPeixoto/ranzip/issues/204) |
| Medium | Rounds that announce a delegation and call nothing; the stop is explained wrongly | [#205](https://github.com/LuisPeixoto/ranzip/issues/205) |
| Medium | Envelope proposed and widening dialog with wrong or unexplained values | [#206](https://github.com/LuisPeixoto/ranzip/issues/206) |
| Medium | A small change before Start walks every design stage again | [#207](https://github.com/LuisPeixoto/ranzip/issues/207) |
| Medium | Stale notes and offers; six problems still open and nine set to "wont_fix" at delivery | [#208](https://github.com/LuisPeixoto/ranzip/issues/208) |
| Low | Raw Markdown, a title as long as the input, a commit that does not exist, two totals, a narrow review | [#210](https://github.com/LuisPeixoto/ranzip/issues/210) |

Smaller findings of the export script and of the Website workflow were fixed on their own branches.

Left in Oficina and not sent back: after a quote is sent, "Send quote" with an unsaved line says to add a line; the new-user form asks for
"Your name"; a request that names an order number answers with a bare error page instead of the form (the work's problem 21). The six
problems the work left open were not checked one by one.

## Security review of the fix to checkpoints

A checkpoint now takes out of the index any path matching `.<name>.ranzip-<16 characters>.tmp`, the name of the temporary file of a write by
the workspace tools. The pattern is fixed in the code and takes nothing from a model or a person. It removes from the index only, never from
the disk, and nothing it does widens what a work may reach. A file of the project with exactly that shape of name would be left out. The test
failed before the change.

## Not verified

- Windows and Linux.
- A real phone: phone sizes were a headless browser at 390 px.
- Two people using Oficina at once from two machines.
- Accessibility of Oficina, and a security review of it beyond the refusals listed in the journal.
- The fixes to Ranzip on a second run from nothing: that is Phase 29.
- Whether another model would have done better: one model did the design and most of the build.
