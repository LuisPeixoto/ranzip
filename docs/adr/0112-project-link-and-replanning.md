# ADR-0112: The tasks of a plan are tasks of a project, and a change replans only what it touches

Status: accepted (Phase 26). Related: [ADR-0111](0111-architects-and-plan-before-code.md), [ADR-0092](0092-work-and-its-rounds.md).

## Context

A work's tasks were invisible to the Projects screen, and once a build had started nothing could be changed: `work revise` was refused, and the
only way was to stop and start again.

## Decision

### The link with a project

- At Start the plan is mirrored on a project: the one named on `design_work`, or one made from the work's title. One task per plan task, assigned
  to its owner, with its dependencies, criteria and contracts.
- The work moves those tasks (to do is Backlog, doing or blocked is In progress, failed is Review, done is Done). While the link is live, a person
  cannot move one, rename it, rewrite its text, change its assignee or dependencies or run it again, and the board starts no run for it. Once the
  work lets go of a task, nothing is written over it.
- The two crates do not know each other: a trait in `ranzip-core` (`WorkBoard`), implemented in `ranzip-projects` and given to the work service by
  the command line and the desktop app. A board that cannot be written does not stop the work; the failure is recorded.
- Database schema 32 (records only: tasks may carry the link).

### Replanning

- Only a person asks (`ranzip work replan`, the button, or an assistant step the person approves). An agent name or an automatic decision is
  refused.
- The next round is the architects': no command, only `docs/architecture/` written. Ranzip computes which tasks the change touches (added,
  changed, those whose contracts changed, and everything that waits for one of those) and holds only them; the others go on being built.
- The person sees only what changes: the decisions, endpoints and entities as they were and as they will be, the tasks, what each owner may
  reach, the size and expected cost and what the work has left. They approve it by a hash of the plan and the files. If the files move while it
  waits, it is read and proposed again.
- A done task is never rewritten. A contract it built may change when a task still to be done uses it and builds the change.
- Dropping the change writes the four files back as they were when it was asked, and resumes only a work that was waiting for that answer.
- While a change waits, the work is not handed over, and a work does not end over a change asked while it was closing.
- A split of a task that was too big is the same work, and is put in force without a question, only when it keeps the criteria, contracts and
  owner, leaves `decisions.md`, `api.md` and `data-model.md` exactly as they were and has at most five parts. A task found too big while another
  change waits is split after that one is settled.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| An agent or a model asks for or approves a change | Only a person; names starting `agent:` and automatic decisions are refused | `design.rs`, `live-architecture.sh` |
| The person approves one change and another is applied | The hash covers the plan and the files, which are read again at approval | `design.rs`, `live-architecture.sh` |
| A change undoes built work | A done task is never rewritten; a held task cannot be delegated, under its own name, another spelling or a review | `work.rs` (core), `design.rs` |
| A replanning round runs code or writes the system | It has no exec access and writes only `docs/architecture/` | `design.rs` |
| Putting the files back follows a link out of the copy | Only the four files, nothing when any folder on the way is a link, and before the record lets go of them | `replan.rs` |
| The person approves a contract they were not shown | The change lists what each contract and decision said and says, and names a file whose other text changed | `plan_view.rs` |
| What the files of the architecture say about passwords blocks the change, or a secret in them lands in the record | The record keeps the hash of each file; the text stays beside the work's copy and is checked against the hash when read. A task that reads as a secret is named when the plan is checked | `design.rs`, `architecture.rs` |
| A person's board edit fights the work | Refused while the link is live | `mirror.rs` |
| A later delivery rewrites a branch of the person, or one it stands for | It moves forward only a branch still at the commit delivered before, by a fetch that is not forced, so git refuses one that is checked out, being rebased or bisected; a name that is a symbolic ref is left alone, to move and to take back | `ranzip-tools/tests/copy.rs` |

**Residual risks.** The architects write `docs/architecture/` in place, so while a change waits, a builder of a task it does not touch can read
the proposed files. The words around the tables are named as changed, not shown. Tasks of a change that removes them keep their history on the
board, unlinked, with a comment.
