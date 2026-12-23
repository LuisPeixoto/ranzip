# Journal of phase 27 (rehearsal)

The work is `01a2a243-edd5-760d-8fc6-eca5541b1f4c`. Steps keep the numbers of the [phase 28 script](../phase-28-script.md).

## 01 to 07 · From the request to the start of the build

- **Date:** 2026-12-23
- **Expected:** an interview, a plan to approve, requirements and screens to read, a change applied before Start.
- **Happened:** as expected, from the application.
- **Pictures:** `ranzip/01-preparation.png` to `ranzip/07-start.png`
- **Problem:** none.

## 01 · Preparation from the application (second rehearsal)

- **Date:** 2026-12-23
- **Expected:** a new data folder, a model connected and the agents added, all from the application.
- **Happened:** **failed**. The model (the scripted one, on LM Studio's port) was found and added under **AI models › Local servers**, and the
  agents were added from the ready ones. There was then no default model, so the plan was refused ("The coordinator cannot use default"), and
  the application has no way to set one: it exists only with an Anthropic key or with `[alias] default` written in `providers.toml`. It was
  written by hand to go on. The chat also offers the catalogue's models for the local server, not the one the server has.
- **Pictures:** `ranzip/01-preparation-local-server.png`, `ranzip/01b-no-default-model.png`, `ranzip/03-plan-from-the-app.png`
- **Problem:** not opened yet (two problems). Both were fixed later in the phase (01b below), except the catalogue models listed beside the server's.

## 01b · Preparation from the application (third rehearsal)

- **Date:** 2026-12-23
- **Expected:** the step that failed, after the fix.
- **Happened:** as expected, from the application and with no file edited: the server was added under **Local servers**, its own model was
  chosen under **AI models › Default model**, the request was answered, the plan approved, and the design waited for review. The Inbox had
  said its envelope was spent; it now says it waits for review.
- **Pictures:** `ranzip/01c-default-model.png`, `ranzip/03b-plan-with-the-default-model.png`, `ranzip/04b-inbox-waits-for-review.png`
- **Problem:** none opened; fixed in the phase.

## 08 · Close and reopen (second rehearsal)

- **Date:** 2026-12-23
- **Expected:** the application is closed in the middle of a round and the round goes on when it opens.
- **Happened:** as expected: round 6 finished after the restart, with no approval asked. The record showed the coordinator being told "Round 6
  of at most 2"; fixed in this phase.
- **Pictures:** `ranzip/08-close-and-reopen.png` (before closing)
- **Problem:** none opened; the counting was fixed in the phase.

## 10, 16 and 17 · Not rehearsed

A change during the build, real use and maintenance were not rehearsed: the scripted model has no turns for the first and the last, and builds
no system that runs.

## 09 and 11 · Question and envelope

- **Date:** 2026-12-23
- **Expected:** the question is answered and, with the rounds spent, the envelope is widened.
- **Happened:** the card counted the rounds of the design against the build, so the suggested new limit was refused, and **Continue** was offered
  while a limit was spent. Both were fixed in this phase and the step was repeated.
- **Pictures:** `ranzip/11-envelope.png`
- **Problem:** none opened; fixed in the phase.

## 12 and 13 · A reported problem, proofs and review

- **Date:** 2026-12-23
- **Expected:** the problem is left as it is with a reason, the screens are accepted by name, a file with an account is not handed over.
- **Happened:** as expected. The title of the proofs ran under its count, two confirmations and the text of the problem were squeezed into narrow
  columns, and **Deliver** was offered before anything was handed over. Fixed in the phase.
- **Pictures:** `ranzip/12-held-back.png`, `ranzip/13-proofs-and-review.png`
- **Problem:** none opened; fixed in the phase.

## 14 · Delivery

- **Date:** 2026-12-23
- **Expected:** a branch without the test data, also in its history; undo and deliver again.
- **Happened:** as expected. `git log --all -p` of the repository does not hold the password and no commit names `data/users.json`.
- **Pictures:** `ranzip/14-delivery.png`
- **Problem:** none.

## Seen and not fixed

- The sentences in which the platform says why a work waits are in English in a translated application.
