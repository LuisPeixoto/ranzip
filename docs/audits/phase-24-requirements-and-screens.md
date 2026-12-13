# Audit: requirements and screens (Phase 24)

2026-12-12 · branch `docs/roadmap-phase-24` before its merge · the engineer who built it, with read-only review agents for Rust, silent
failures, security and TypeScript (a different pass from the one that wrote the code).

## Scope

The promise of [ADR-0105](../adr/0105-requirements-and-screens-before-code.md) and [ADR-0106](../adr/0106-an-isolated-preview-of-the-screens.md):
a new system starts with an interview, its requirements and screens come before any code, the person changes them by talking, and **Start**
is the only approval of the build, bound to what they reviewed; the screens are shown in a preview that runs nothing. Looked at: the core
and work crates (stages, envelopes, the review hash, Start), the assistant (the interview, `design_work`, `revise_work`, `skip_design`), the
preview protocol, the review screen, the CLI, and **one real run with a real model** on a throwaway home. Left out: Windows and Linux by hand.

## The real run

On a throwaway home, with OpenCode Go's free models (`beam-contributor`; `iceman-contributor-free` was tried once and answered with
nothing usable), from the command line, as a person would:

1. **The interview.** "I want a system to book meeting rooms", with `rooms.csv` attached. The assistant asked three questions at a time
   (users and roles, rules, what stays out, screens or not), and proposed `design_work` with the whole summary once the answers were in.
   On the way it lost the file (finding 1), called the plan tool with no fields until the description said what it takes (2), and chose
   an agent that does not exist (3). Approving the summary made the work, installed `requirements-analyst` and `ux-designer`, and put the
   file under `docs/sources/`.
2. **Requirements and screens**, one round of 9 minutes: `docs/requirements.md` with R1 to R12, each with numbered criteria and the sample
   rooms of the file; 14 HTML screens with their stylesheet and `docs/screens/index.md`; `docs/plan.md`. The analyst ran out of steps on the
   plan, recorded it as a problem, and the coordinator finished it. The copy's `git status` showed nothing outside `docs/`.
3. **A change, by talking**: "add a waiting list". One more round rewrote the three documents (the waiting list is R13, with its criteria,
   screens and a test of two people joining at once), still nothing outside `docs/`, and the review's hash changed.
4. **Start.** Start with the first hash was refused (*That is not the review of what the documents say now*); with the new one the build
   began on the build envelope the person had seen (`exec:workspace`, `software-engineer` and `code-reviewer`, installed ready-made, the
   arrangement taken from the organisation). The free model then built for 8 rounds and 116 minutes: a Node server with no dependencies and
   its services (auth, rooms, bookings, availability, the waiting list) and validation, about 900 lines in 15 files, but **no tests**: its
   agents ran out of their 200 steps writing them, left scratch files in the repository, and asked the person how to go on. After the
   answer one more round changed nothing, and Ranzip stopped the work on its own (*2 rounds in a row changed nothing*), with $0 and
   64 minutes left. Nothing was handed over without a passing check. The stages did what they promise; the build's quality is the
   free model's.
5. **The small fix**, on a second throwaway home and a repository with one commit: "fix the typo *libary* in the README". The assistant
   proposed `start_work` at once: no interview, no stages; the work fixed the one word in its first round. It could not hand it over: it
   was software with no command to prove it (finding 18). With the fix, on a clean home, the same request was refused twice at the
   proposal (*Software is handed over only with a check that passed…*); the model then gave the work `exec:workspace`, and it fixed the
   word, proved it with `grep`, and was handed over in its first round, with only `README.md` changed.

The money spent shows as US$ 0.00: the free models report no price.

## Findings

| # | Section of the guidelines | Finding | Severity | Fixed |
|---|---|---|---|---|
| 1 | 13 (AI quality) | **A question that went on did not see the files attached earlier in the conversation.** The person attached `rooms.csv` in the first message; in the third, the model said it had no file. A run only carried the files of its own message. | High for the promise (the interview "takes the files they attach") | A run now reads the files attached earlier in its conversation (the newest copy of each name), within the same limits; a test plants a run of another conversation and checks it is ignored |
| 2 | 13 (AI quality) | **A free model sent `{"op":"design_work"}` with no fields 23 times** and used up its steps: the refusal said only "missing field `brief`", and the schema of `plan.propose` named nothing but `op`. | High with weaker models | The refusal of a step that cannot be read now gives the operation's example; the schema says the fields are listed by `platform.describe`; a test checks that every example in the catalogue parses |
| 3 | 13, 3 (product) | A refused missing agent said only "create it in an earlier step"; a model spent its steps looking for how, and the build agents it chose (`software-engineer`, `code-reviewer`) were not installed with the step. | Medium | The refusal names `agent_from_template`, and says when the agent is ready-made; the ready-made agents a `design_work` build names are installed with the step, an archived one is refused |
| 4 | 6 (security) | Start was possible while a design round was still writing, so the build could start on documents being changed. | Medium | Start is refused while a round runs or the work does not wait for the person (core and service), with tests |
| 5 | 6 (security) | The review hash covered the requirements, the plan and the screens, but **the build reads every file under `docs/`**: a note the team left there was not shown and not bound. | Medium | The hash covers every file under `docs/` (bounded: 200 files, 20 MB, no links), and the Plan tab lists them |
| 6 | 6 (security) | The screen check missed spellings without whitespace (`<img/onerror=…>`, `<meta/http-equiv=…>`) and schemes written as entities (`https&colon;`); `docs` itself could be a link out of the copy. | Low: the preview runs no script and fetches nothing anyway | Patterns widened, entities refused, `docs` and `docs/sources` must be plain folders; tests for each |
| 7 | 8 (resilience) | Making a new project ran `git init` before the preflight; a refusal or a later failure left the folder with a repository in it, and the same plan could not be approved again. | Medium | Preflight first; a failure takes away what was made (the folder, or only the repository when the empty folder was there); test |
| 8 | 8 (resilience) | Checks that failed were silent in several places: the review swallowed errors, a document that could not be read counted as missing, a settle that failed was tried again on every pass, a preview fault answered "no such screen". | Medium | Each now reaches the person (the review's problems, the work waits with the reason) or the log, with tests where it can be shown |
| 9 | 6, 13 | Ranzip's own request after a failed check was recorded like the person's and shown as theirs. | Low | Recorded as `ranzip`, cut to the length of a request, labelled in the team's prompt, hidden from the person's list |
| 10 | 6 | The design envelope took the design limit even when the person's ceiling was lower. | Low | Held to the ceiling (money, time, rounds, disk); test |
| 11 | 3, 10 | After a change asked before the screens were drawn, the work skipped the screens; `extend` could widen a design envelope; an arrangement of agents given for the build applied to the design. | Medium | `screens_drawn` in the record, `extend` keeps the design envelope, the arrangement waits in the build proposal and applies at Start |
| 12 | 3 | `ranzip work show` said *commands: any, inside the copy* for a design round, which runs none; the live view printed an empty reason for a call refused before it ran. | Low | *none (no exec access)*; the reason is read from where the runtime writes it |
| 13 | 11 (i18n), 4 (UX) | The stepper's screen-reader words were English in every language; the review could show one work's answer on another, keyed lists by text the team wrote, and lacked a tab panel and a described Start. | Low | Translated; keyed by work and by position; sequence guard; `tabpanel`, `role="status"`, `aria-describedby`; tests for the pure parts |
| 14 | 3 | Files attached in one conversation stayed for the next, and a file added while a message was sending was dropped with it. | Low | Cleared on a switch; only the files sent are taken off |
| 15 | 6, 4 | **Looking at the screen with the real work:** while waiting for Start, the work screen also showed its build Review with **Deliver** (a second primary action, which would hand over a branch of documents), because the team's recorded access requests counted as something to review. | High for the promise (Start is the only decision) | The Review is shown only once the build runs, and `deliver_branch` and `release` refuse before it; test |
| 16 | 4 (UX) | The preview was squeezed to a sliver: the two-column layout of the Screens tab asked a container query of the whole screen, not of the card beside the envelope. In one column the frame came after a long index, and Start sat below the whole requirements. | Medium | The tab measures itself; in one column the preview comes first; the requirements and the plan scroll inside a region of their own |
| 17 | 3 | The envelope card said *Any command runs inside the copy* for a design envelope, which runs none. | Low | *No command runs: this envelope gives no exec access* |
| 18 | 1, 2 | **Found by the small fix of the real run:** the model proposed a one-word fix as software with no command. The work made the fix in round 1, then could not hand it over (software needs a check that passed) and asked the person how to prove it. Older than this phase; the small path of Phase 24 made it likely. | High | Refused when proposed (`start_work`, `design_work`) and when made (`WorkService::create`, `check_build`); tests in both crates, the work test shown to fail without the rule |

## Checked, nothing found

- **No code before Start.** Before the build the coordinator is given no `exec`, no `git` write, no host and no `work.deliver`, whatever the
  record's envelope says (`ranzip-work/tests/design.rs`).
- **Only a person starts.** `start_build` refuses an `agent:` name in any spelling and an automatic decision; no MCP tool and no model tool
  starts a build.
- **The preview runs nothing.** `sandbox=""`, a policy with `script-src 'none'` and `sandbox`, `nosniff`, a path resolver with no link, no
  `..` and no hidden part, the page checked again when served.
- **Secrets.** The key was passed through the environment of one command only; this report, every file of the phase and the throwaway home
  were searched for it.

## Not verified

- **Windows and Linux** by hand. The preview's Windows address (`http://ranzip-preview.localhost`) is tested as a string, not in WebView2.
- **The screens on a display**: the review was looked at in the real app (debug build, the throwaway home of the real run, pt-BR, light
  and dark, 1280×820): the stages, every tab, the preview of the team's screens and moving between them, the request box and Start; three
  findings came of it (15 to 17). Not looked at: 960×600, the longest language (es), a screen reader, the chat's Attach on a display.
- The design system has a README for the review screen and no `preview.html` (nor has the review of Phase 23), so `design/screens/` has
  no image of it.
- The layout scenario of the end-to-end suite does not reach the review: no command creates a work in a design stage from outside, so it
  cannot be seeded ([known gaps](../engineering-guidelines.md#known-gaps)).
- Models other than the free ones named above. A real model with a **price**: the free models report $0.
- The interview's quality beyond one conversation: the platform enforces the sections of the summary, not the questions asked.
