# Journal of phase 28

One entry per step of [the script](../../phase-28-script.md), in the order they happen.

The run: macOS, the application built from `main` on a throwaway data folder, OpenCode Go with `deepseek-v4.1-flash`, everything in English.
The model's key was given to the application as an environment variable and is in no file of this folder. What a person approves was
approved by the developer's AI assistant, acting on the window.

## 01 · Preparation

- **Date:** 2026-12-23
- **Expected:** a new data folder, OpenCode Go connected from the application with the key in an environment variable, the default model chosen.
- **Happened:** connected under **AI models › Other provider**; the default model was chosen. Pressing **Test** replaced the catalogue's
  entries of the provider with what the provider's list says: every price became "price not informed" and every context 128k, and the model
  count went from 17 to 40. With no price, a money limit cannot hold. Also: the card says the key is "Stored in the system keychain" although
  it was given as an environment variable, and **Test** says nothing when it ends.
- **Pictures:** `ranzip/01-preparation.png`
- **Problem:** not opened yet. The prices are fixed in this phase (`fix/discovery-keeps-catalogue`); the other two are for Phase 29.

## 02 · Interview

- **Date:** 2026-12-23
- **Expected:** the assistant reads the attached shop description, asks what is missing and proposes a design step.
- **Happened:** it read the file, restated users, data and rules correctly, and asked three short questions (what is out of scope, the photo
  limit, anything it must not do). Answered in one message.
- **Pictures:** `ranzip/02-interview.png`, `ranzip/02b-questions.png`
- **Problem:** none.

## 03 · Plan

- **Date:** 2026-12-23
- **Expected:** an envelope that can be read before approving it.
- **Happened:** requirements and screens first, then a build proposed at $6.00, 180 minutes and 10 rounds with `software-engineer` and
  `code-reviewer`. The rules are one dense block of text joined with ";.", hard to read. The reply before the plan took several minutes of
  reasoning with only "Thinking..." on screen.
- **Pictures:** `ranzip/03-plan.png`, `ranzip/03b-plan-bottom.png`
- **Problem:** not opened yet (readability of the plan).

## 04 · Requirements and screens

- **Date:** 2026-12-23
- **Expected:** requirements with checkable criteria and one drawing per screen, readable before any code is written.
- **Happened:** round 1 took 36 minutes and wrote `docs/requirements.md` (twelve requirements with numbered criteria) and fourteen screens,
  each as text and as static HTML. The quality is high; one question was left open for the person (whether a rejected or expired quote can
  be revised) and screen 08 shows the **Account** link twice. Behind the result, nine executions stopped at a limit: 32 tool calls, 24 model
  steps or 5 minutes of active time. The round still ended as done.
- **Pictures:** `ranzip/04-design-progress.png`, `oficina/04-design-progress.png` (customer's quote page), `ranzip/04b-screen-order.png`,
  `oficina/04b-screen-order.png`
- **Problem:** not opened yet (limits of the design agents with this model).

- **Then:** the requirements, screens and plan were ready after round 4. The review page offers them in four tabs. The screens tab lists
  every screen file twice, and the preview is a small window over a phone-sized page.
- **Pictures of the review:** `ranzip/04c-review.png`, `oficina/04c-review.png`, `ranzip/04d-review-screens.png`,
  `oficina/04d-review-screens.png`

## 05 · Architecture

- **Date:** 2026-12-23
- **Expected:** API and data model closed and the build broken into small tasks, with its expected cost.
- **Happened:** rounds 2 to 4 wrote the product, data, API, front-end and security designs, the decisions and 22 tasks, the last two of them
  reviews. The **Cost** tab says: planning $2.41 of $2.75, build expected at $3.31, at most $6.00, 180 minutes, 10 rounds. Planning took 157
  minutes of work and 17 of its 41 executions ended as failed.
- **Pictures:** `ranzip/05-architecture.png`, `oficina/05-architecture.png` (security design)
- **Problem:** not opened yet (cost and time of the planning with this model).

## 06 · Change before Start

- **Date:** 2026-12-23
- **Expected:** a change asked on the review page is made in the documents and the review gets a new fingerprint.
- **Happened:** asked, with **Ask for this change**, to answer the open question (no **Revise quote**; a state never goes back) and to remove
  the second **Account** link of screen 08. Fingerprint before: `3b8c…854f`. Round 5 started.
- **Pictures:** `ranzip/06-ask-change.png`, `oficina/06-ask-change.png` (screen 08 before the change)

## 11 · Widen the envelope (during planning)

This step happened before the build, earlier than the script has it.

- **Date:** 2026-12-23
- **Expected:** the planning fits in the $1.00 the design step was given, or says it needs more.
- **Happened:** the money ran out in round 2, with the data model written and the API, front-end and security documents still to do. The
  work stopped, said so, and offered **Widen envelope**. The dialog came filled in with 21 rounds, above the person's own ceiling of 20,
  and the application refused it; with 20 it was accepted ($2.00) and round 3 started. The same dialog says "Any command runs inside the
  copy" while the work's page says no command runs under this envelope.
- **Pictures:** `ranzip/11-widen-envelope.png`, `ranzip/11b-widen-dialog.png`, `ranzip/11c-widen-refused.png`,
  `oficina/11-widen-envelope.png` (the data model that existed when it stopped)
- **Problem:** not opened yet (the dialog proposes a value the application refuses; the two sentences about commands disagree).
- **Again:** round 3 (31 minutes, $1.00) used all of the $2.00 with two activities left (settle the conflicts, stage check). The dialog this
  time filled in 30 rounds, against the same ceiling of 20. Widened to $2.75; round 4 started.
