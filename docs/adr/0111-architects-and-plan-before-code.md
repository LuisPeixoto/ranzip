# ADR-0111: Architects close the design and the plan before any code

Status: accepted (Phase 26). Related: [ADR-0105](0105-requirements-and-screens-before-code.md), [ADR-0092](0092-work-and-its-rounds.md), [ADR-0110](0110-reviewer-is-not-the-author.md).

## Context

Before the build, a new system had requirements and screens, and a plan in prose that was checked for length. No API or data model was fixed, and
the build's tasks were a list the coordinator rewrote every round, with no acceptance criteria and no size. In a real run a third of the
delegations ended on their step limit.

## Decision

1. **A stage of its own**, *architecture*, between the screens and the person's review.
2. **How many architects is decided by Ranzip** from the confirmed summary (users, roles, data and rules): up to 8 items, only the
   `chief-architect`; up to 24, also `data-architect` and `backend-architect`, `frontend-architect` with screens and `security-architect` with two
   roles or more; above that, all of them and `product-architect`. A model cannot ask for more or skip one.
3. **Four files** under `docs/architecture/`: `decisions.md` (each decision with its owner and the files it is based on, conflicts settled by the
   chief, assumptions), `api.md`, `data-model.md` and `tasks.json`.
4. **Reading before deciding is checked from the record of the runs.** A file a decision is based on must have been read with `workspace.read` by
   its owner; `docs/requirements.md` must be among them; every architect of the team must have run, and after a change the chief must have run
   again.
5. **The plan is checked by rules, not by taste:** ids, dependencies without cycles, every `uses` of a contract after the task that `provides`
   it, every acceptance criterion, endpoint and entity in some task, owners that are agents of the build's envelope, and each task within 60% of
   its owner's step and tool call limit, at most 8 files, 6 acceptance criteria, 12 requirement criteria (a real model put the tests of all 24 in one task, which ran out of steps twice), 6 contracts it builds (a real model named every endpoint on the
   scaffold task to pass the rule that each is built once).
6. **One approval.** The plan is shown on the same review as the requirements and screens, in plain words (who does what, what each may reach,
   size and expected cost, assumptions), and its hash is part of the hash Start names.
7. **The build follows it.** `work.progress` changes only the state of existing tasks. A delegation names its `plan_task`; it is refused when the
   owner is another agent, what it waits for is not done, or a change holds it, and it gets the owner's limits. A run that ends on a limit marks
   the task too big and asks the architects to split it.
8. **Only the tasks build it** (a real model wrote the whole program in the coordinator's run and marked every task done). The coordinator
   changes only `docs/` with the file tools, and so does every run it asks without a task of the plan. A task is done only after a run of its
   owner, asked for it since the plan last touched it, ended well and did something: it wrote a file, or it ran a command that succeeded and
   every file the task names is there. The work is handed over only with every task done. So that an owner can do its task, its run reaches what the review said it may, in every permission mode; whether a
   call waits for a yes stays as the mode says.

The design rounds stay contained: they read, and write only under `docs/`; only the architects may be asked in the architecture stage.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| The coordinator builds the product itself, or calls done what nobody did | Its file tools change only `docs/`, as do those of a run asked without a task; done and handed over need the owner's run to have written or run something | `policy.rs`, `design.rs`, `work.rs` |
| Giving a task's owner the access of the review widens what an agent may do | Only for a task the gate holds to the approved plan, never more than the coordinator has or than the person saw; approvals stay as the mode says | `design.rs` |
| A model skips the architects, or adds agents | The team comes from the summary; the round's envelope holds only those agents | `architecture.rs`, `design.rs` |
| An architect claims to have read what it did not | Reads are taken from the tool calls of its runs | `design.rs` |
| Code runs before Start | Design rounds have no exec access and write only `docs/` | `design.rs` |
| A plan gives a task to an agent outside the envelope, or one too big for it | Refused at `stage_done` and again before the review | `architecture.rs` |
| The plan changes between reading and Start | Its hash is part of the review hash | `design.rs` |
| Text of a task or a decision carries instructions or control characters | It is data: shown on one line each, never executed; no tool result widens a permission | `work.rs` (CLI), `PlanDetails` |
| A round delegates past the plan | The delegation is checked by Ranzip against the plan before any run starts: names are trimmed, only the coordinator delegates, and an agent with write access that owns no task is not asked | `design.rs` |
| The coordinator starves an architect of steps or of files | In a design round, and for a task of the plan, the work decides the run's limits, what it reads and what it answers: the share, the `files` and the `expected_output` the coordinator chose are left aside, within the envelope as before | `design.rs` |

**Residual risks.** A command (`exec.run`) writes where the confinement lets it, so the run at the top can still write product files through one; the rule stops the file tools, and a task still needs its owner to act. A link inside `docs/` that points at another folder of the copy is followed. The checks read structure, not quality: a plan can be well formed and still wrong, which is what the person's review is for.
The estimate of a task is the architect's; a task can still end on a limit, and is then split. The expected cost uses what a step of this work has
cost so far, and says nothing when the models have no known price.
