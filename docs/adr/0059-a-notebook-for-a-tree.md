# ADR-0059: A notebook shared by the runs of one tree

Status: accepted (Phase 13). Builds on [ADR-0029](0029-delegation-and-waiting-for-children.md).

## Context

Sub-runs of one call could not see each other. What one found had to be passed through the lead, in a later call.

## Decision

- Three tools, `scratch.list`, `scratch.read` and `scratch.write`, over a table `tree_notes` (migration 18) keyed by the tenant,
  the **root** of the tree and the note's name. A run finds its tree from the runtime (`ToolContext.root`), never from the model.
- A write names the version it read (`expected_version`, 0 for a new note) and is refused when the note has moved on, in one
  transaction, so no sibling's write is lost unseen.
- Bounds: 64 notes, 8 KiB each, 256 KiB in a tree.
- They are ordinary tool grants: a run has them only if its agent lists them, and a sub-run only if its parent has them too.
  They ask no approval: nothing outside the tree sees them and they change nothing else.
- The run view shows them. Retention removes them with the tree's record, compacted or deleted.

## Security review

- The tree comes from the stored run, so no argument can name another tree or tenant; a test reads from a stranger and is refused.
- A note is written by a model and read by a model: it reaches a reader as a tool result, wrapped and marked untrusted like every
  tool result, and the screen shows it as plain text.
- Secrets are redacted before they are stored.
- Sizes and counts are bounded in the store itself, whatever the schema check did.
