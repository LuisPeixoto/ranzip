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
4. **A screen is compared with its approved one** in the same browser: every heading and at least 80 % of the controls of the approved screen
   must be found on the built page, and the built text must contain the approved words. Data text is ignored. Both pictures are kept.
5. **The gate.** For a work built from approved requirements, `hand_over` commits the copy, runs **all** the proofs again on that tree, and refuses with
   the list when any criterion has no proof that held on that tree (a person may have accepted it by name) or an approved screen was not found.
   `deliver_branch` checks again that the proofs held on the commit being delivered. A work that was not built from approved requirements keeps
   the old rule.
6. **A person may accept a criterion no machine can prove**, by name, recorded with who and when. An agent never can.
7. **Where no browser can be run confined to the system,** the screens are not compared, and the Review says so.

*Deviation from the plan:* a failing proof refuses the hand-over with the list of what failed instead of recording a high problem for each: the
refusal is the stronger stop and leaves no problem to verify by hand.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| A model writes "passed" | Only Ranzip's run is kept; the tool takes no result | `proofs.rs` |
| A proof that always passes | Programs that prove nothing are refused | `proof.rs`, `proofs.rs` |
| A proof ran on an older tree | Every proof is run again on the checkpoint being handed over; `deliver_branch` compares the tree | `proofs.rs` |
| An agent accepts its own criterion | `accept_criterion` refuses an agent's name; only the desktop and the CLI call it, from a person | `proofs.rs` |
| A page reached through a proof leaks | The proof uses the browser of ADR-0108 | `real.rs` |
| A picture path escapes | Pictures are named by hash, checked, under the work's folder | `proof_picture` test |
