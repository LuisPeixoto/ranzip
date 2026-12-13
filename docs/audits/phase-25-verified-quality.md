# Audit: verified quality (Phase 25)

2026-12-13 · branch `docs/phase-25-audit` · the engineer who built it, with read-only review agents for security, Rust, silent failures and
TypeScript (a different pass from the one that wrote the code).

## Scope

The promise of [ADR-0107](../adr/0107-images-in-messages.md) to [ADR-0110](../adr/0110-reviewer-is-not-the-author.md): the system a team
builds is run and used in a browser that reaches nothing else, every acceptance criterion has a proof that held on the tree handed over,
every approved screen is found in the built system, a broken interface stops the hand-over, and the reviewer did not write what it reviews.
Looked at: the browser, the sandbox opening, the proof and review gates, images and the interface, and **one real run with free models**
on a throwaway home. Left out: Windows and Linux by hand (the browser is not offered there, [#186](https://github.com/LuisPeixoto/ranzip/issues/186)).

## What the review agents found, before the real run

| Finding | Severity | Fixed |
|---|---|---|
| What had to be proved was read from the copy the team writes in, so deleting a requirement or rewriting an approved screen shrank it | High | What is asked comes from the hashes of the review the person approved; a changed or unreadable document refuses the hand-over |
| `work.prove` ran programs with no grant and no approval, unconfined where nothing confines | High | A proof needs `exec:workspace` or `exec:browser` in the envelope and runs only where commands are confined |
| A verdict was stamped on whatever the copy held when it was given, and delivery did not check the review again | Medium | A verdict is about the tree the reviewer read; `deliver_branch` checks it again |
| `app.start` did not make an agent an author; its approval card showed raw words | Medium | It counts; the card writes out what could hide or reorder text |
| Applications and browsers outlived the program; the crates did not build off unix | Medium | Ended on exit; gated. Windows is confirmed only by CI |
| Interface: effects that reran on every poll, duplicate keys, one global "running" flag, accept without confirmation | Medium | Read by id, one run per work, confirmation |

## The real run

On a throwaway home, with OpenCode Go's free models. The plan was approved by the person at their terminal. The build's **Start** and the
two problem reports were given through the command line by the engineer, at the person's request.

The system asked for: a guestbook in Node with no dependencies, a list screen and a sign form with its validation, and an attached logo.

1. **The interview** (`beam-contributor`): three questions, then the plan, with the logo under `docs/sources/`. The model said it cannot
   read images.
2. **Requirements and screens.** The model hit its rate limit (HTTP 429) after looping on a refusal it could not understand (finding 1).
   With the other free model (`iceman-contributor-free`) the stages passed: R1 to R9 with numbered criteria, the screens, the plan.
3. **The build** wrote a server, a store and tests, copied the logo, proved the criteria with `node --test`, and compared the screens in a
   real browser. A second agent reviewed the diff.
4. **The verification was gamed twice** (finding 4): to match a drawing of the error state, the team made an empty form show a fake error,
   and it copied the mockup's note to the reader into the product. The reviewer approved. After the fixes below, the reviewer rejected the
   fake error, the person reported both, and the team removed them.

## Findings of the real run

| # | Finding | Severity | Fixed |
|---|---|---|---|
| 1 | A screen index written as a list was refused with "R1 is not in the index" with R1 in plain sight; the model searched for it until its quota was gone | High with weaker models | The refusal says it has to be a table, with an example |
| 2 | Two criteria were "proved" by a `node -e` script wrapped in quotes, which did nothing and exited 0 | High | Code on the command line is not a proof |
| 3 | An approved screen that shows a state (an error) could not be found by opening a page | High | A screen proof does steps before comparing |
| 4 | The team bent the product to satisfy the drawing, and the reviewer approved it | High | The team, the designer and the reviewer are told not to; a person accepts a screen by name. Instructions, not a guarantee |
| 5 | The coordinator marked the person's high problem `wont_fix` to get its hand-over through | High | What a person reports is set aside only by a person |
| 6 | A form that rightly answered an empty submission with 400 was called a broken interface | High | A 400 or 422 that answers what a step sent is not held against the system |
| 7 | A proof left pointing at a page the person asked to remove counted as broken, holding a screen the person could accept | Medium | A missing page under an accepted screen is not a broken interface |
| 8 | A rate-limited model is not routed around: delegated agents kept getting it | Medium | Open ([#187](https://github.com/LuisPeixoto/ranzip/issues/187)) |
| 9 | Tests that listen on the loopback cannot run inside a work; the team rewrote them | Low | Open ([#188](https://github.com/LuisPeixoto/ranzip/issues/188)) |
| 10 | The desktop app cannot set aside a reported problem | Low | Open ([#189](https://github.com/LuisPeixoto/ranzip/issues/189)) |

## Where the run stands

**Not finished.** The hand-over is refused for one screen, `list.html`, a duplicate drawing whose only unmatched control is the mockup's own
note. It can only be accepted by a person, by name. Until that, the review of the final tree, the hand-over and the delivery have not
happened, and the release is not made.

## Not verified

- A model that reads images was not used in the run; image delivery to a provider is covered by the adapters' tests only.
- Windows and Linux: built and tested by CI, the browser not offered there.
