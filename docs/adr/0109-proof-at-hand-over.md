# ADR-0109: Proof at hand-over

Status: accepted (Phase 25). Related: [ADR-0105](0105-requirements-and-screens-before-code.md), [ADR-0108](0108-loopback-sandbox-and-browser.md).

## Context

A deliverable needed one command that exited 0 and no open critical problem. Nothing tied an acceptance criterion (`R1.1`) to a proof, nothing
checked that an approved screen exists in the built system, and a broken interface did not stop a delivery.

## Decision

1. **Proofs belong to criteria and screens.** The coordinator adds them with `work.prove` (a command that must exit 0, or a walk: start the system,
   open a page, do the steps a person would, look for words) and `work.prove_screen`. A program that proves nothing (`echo`, `true`, `sleep` …) is
   refused. A criterion that is not in the approved requirements is refused. The latest proof of a criterion is its proof.
2. **Ranzip runs them.** A model cannot write a result. A proof is a recipe; the run is Ranzip's, in the sandbox, with the pictures it kept.
3. **A broken interface fails a proof:** an uncaught exception, a `console.error`, a failed or ≥ 400 request to the application's own origin, or a
   blank page.
   A 400 or 422 that answers what a step typed or clicked is the system refusing the input, not a broken one (found in the real run: a form
   that rightly answered an empty submission with 400 failed its own screen proof). The same holds for 401, 403 and 409 (found in the real
   run of Phase 26: an approved "wrong password" screen could never pass). Opening a page that answers any of them, a 404 and a 5xx stay
   broken, and so does a 401, 403 or 409 in a walk that names no words to find: nothing else would tell it from a sign-in that fails.
4. **A screen is compared with its approved one** in the same browser: every heading and at least 80 % of the controls of the approved screen
   must be found on the built page, and the built text must contain the approved words. Data text is ignored. Both pictures are kept.
5. **The gate.** For a work built from approved requirements, `hand_over` commits the copy, runs **all** the proofs again on that tree, and refuses with
   the list when any criterion has no proof that held on that tree (a person may have accepted it by name) or an approved screen was not found.
   `deliver_branch` checks again that the proofs held on the commit being delivered. A work that was not built from approved requirements keeps
   the old rule. **A proof leaves nothing behind:** the team's work is committed before each proof and the copy is put back to that commit
   after it (what `.gitignore` names stays). Found in the real run of Phase 26: the built system kept its data in its own folder, each proof
   changed it, each hand-over committed it, and the review was always of an older commit.
6. **A person may accept a criterion no machine can prove**, by name, recorded with who and when. An agent never can.
7. **Where no browser can be run confined to the system,** the screens are not compared, and the Review says so.

*Deviation from the plan:* a failing proof refuses the hand-over with the list of what failed instead of recording a high problem for each: the
refusal is the stronger stop and leaves no problem to verify by hand.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| A model writes "passed" | Only Ranzip's run is kept; the tool takes no result | `proofs.rs` |
| A proof that always passes | A short list of programs that prove nothing is refused (`echo`, `true`, `sleep` …), and so is code on the command line (`node -e`, `sh -c` …): a real run "proved" two criteria with a quoted `node -e` script that did nothing; a browser walk needs words the page itself shows. The list stops a careless agent, not a determined one: that a proof is a real check is what the person reviews, with every proof shown and the latest replacing earlier ones | `proof.rs`, `proofs.rs` |
| A proof ran on an older tree | Every proof is run again on the checkpoint being handed over; `deliver_branch` compares the tree | `proofs.rs` |
| An agent accepts its own criterion | `accept_criterion` refuses an agent's name; only the desktop and the CLI call it, from a person | `proofs.rs` |
| The team bends the product to satisfy a drawing (a fake error state, a mockup note shipped as content) | A screen proof can walk to a state with `steps`; the coordinator is told never to show what the system would not; the reviewer is told to flag code that exists only to pass a check; a person accepts a screen by name instead. Instructions, not a guarantee: seen with a free model in the real run | `proofs.rs`, `real.rs` |
| A page reached through a proof leaks | The proof uses the browser of ADR-0108 | `real.rs` |
| The team changes the requirements or an approved screen so that less is asked | What is asked comes from the hashes of the review the person approved; a document that is no longer what was approved, or that cannot be read, refuses the hand-over | `proofs.rs` |
| A proof runs a program nobody approved | `work.prove` needs `exec:workspace` (a command) or `exec:browser` (a page) in the envelope, and a command runs only where the system confines it | `proofs.rs` |
| What a proof writes ends up in the deliverable (test data, password hashes, session tokens of a built system) | The copy is put back after every proof | `proofs.rs` |
| Putting the copy back throws away the wrong files | It runs only on a folder under Ranzip's own copies, with its own `.git` and on the work's branch, right after the commit of what the team did; tool calls run one at a time, so nothing else writes meanwhile | `proofs.rs` |
| A picture path escapes | Pictures are named by hash, checked, under the work's folder | `proof_picture` test |

**Residual risks.** A screen proof has no expected words, so a 401, 403 or 409 that answers one of its steps is taken as a refusal: a page whose headings and controls render while its data call is refused passes, and behaviour is what the criteria proofs are for. A walk whose expected words were already on the page before its steps does not tell a failed sign-in apart. What the team writes while it tries the system is committed with the work unless the repository ignores it, and a team may commit test accounts so that a screen finds its sample records: the team is told not to, nothing enforces it, and the person reads the branch before merging. Files the repository ignores are not put back after a proof, so proofs share them. A criterion accepted by a person stays accepted after the tree changes (it is the person's word about the requirement, not about a commit); a screen is compared by its headings and controls, not by how it looks; where no browser can be run the screens are not compared, and the hand-over records that in the work's events and in the Review.
