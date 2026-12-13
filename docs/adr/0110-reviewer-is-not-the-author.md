# ADR-0110: The reviewer is never the author

Status: accepted (Phase 25). Related: [ADR-0092](0092-work-and-its-rounds.md), [ADR-0109](0109-proof-at-hand-over.md).

## Context

"Have another agent review what one agent made" was a sentence in the coordinator's instructions. Nothing recorded who wrote what, the reviewer was
not given the diff, and a hand-over did not need a review.

## Decision

1. **Authors come from Ranzip's record of the runs.** An agent (or the coordinator) is an author when any of its runs in any round made a successful
   call to a tool that changes the copy or runs something in it (`workspace.write`, `workspace.edit`, `exec.run`, `exec.install`, `exec.fetch`,
   `git.commit`, `git.branch`, `code.run_in_workspace`). A reviewer that ran a command counts as an author: what a command wrote is not known, so the
   rule leans to the safe side.
2. **A reviewer has two tools,** given by the access `review:code`: `review.diff` returns what the work changed, prepared by Ranzip (files, lines,
   the patch up to 256 KB), and `review.verdict` gives `approve` or `changes` with findings. The coordinator cannot write a diff for the reviewer.
3. **The caller is who the record of the run says it is.** An author, or the coordinator, is refused both tools. A review is kept with the commit it
   is about; its findings become problems of the work.
4. **A review that approves holds no critical or high finding.**
5. **The gate.** A work built from approved requirements, whose approved envelope holds `review:code`, is handed over only with an approving review of
   the tree being handed over by an agent that is not an author, and no non-approving review of it. A change after the review makes it stale.
6. **Proposals.** A system proposed by the assistant names at least two agents and holds `review:code`; otherwise the proposal is refused before
   anyone is asked.

*Deviation from the plan:* there is no `work.review` tool that starts the review itself; the coordinator asks with `agents.delegate` and Ranzip
checks the result from its own records, which keeps the delegation machinery in one place.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| The author reviews its own work | Authors are read from the record of the runs; both tools refuse them | `review.rs` |
| The coordinator hands a reviewer a doctored diff | The reviewer reads `review.diff`, made by Ranzip from the copy | `review.rs` |
| A review of an older tree is reused | A review is about one commit; the gate compares it with the tree handed over, and `deliver_branch` compares it again with the commit it delivers. A verdict is about the tree the reviewer last read with `review.diff`: without a read, or after the tree changed, it is refused | `work.rs`, `review.rs` |
| A reviewer approves despite a serious finding | Refused when a critical or high finding is present | `code_review.rs` |
| A finding or a diff contains instructions | They are data; no tool result widens a permission | tool descriptions, `review.rs` |
| An agent claims to be a reviewer by name | The name is the run's own binding, never an argument | `review.rs` |

**Residual risks.** Who wrote is read from a list of tools that change the copy or run a program in it (including `app.start`); a call that failed may still have written, so it counts. A tool added later that writes must be added to that list. A reviewer that read only part of a long diff (the diff is cut at 256 KB) can approve it; the cut is said to the reviewer.
