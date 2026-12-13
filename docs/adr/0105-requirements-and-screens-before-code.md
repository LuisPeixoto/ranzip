# ADR-0105: Requirements and screens before code

Status: accepted (Phase 24). Related: [ADR-0090](0090-the-assistant-and-its-plans.md), [ADR-0092](0092-work-and-its-rounds.md), [ADR-0093](0093-the-envelope-and-the-policy.md), [ADR-0103](0103-permissions-without-interruption.md), [ADR-0106](0106-an-isolated-preview-of-the-screens.md).

## Context

Until Phase 23 a request for a new system went from one or two short questions straight to a `start_work` step, and the team began to write code on the first round. The person approved an envelope
(money, time, agents, access) without having seen what would be built: the requirements were in the model's head and the screens were whatever the first round wrote. When the result was not what the
person meant, the money was already spent and the code already written.

What the person should see before any code: the requirements, with criteria that can be checked; the screens, which they can click through; the plan; and the cost. And they should see it **without
setting anything up**, change it by talking, and approve it **once**.

## Decision

1. **A new kind of plan step, `design_work`**, proposed by the assistant after an interview. It carries the summary the interview reached, in sections that are all required: the **users**, their
   **roles**, the **data**, the **rules** and what is **out of scope**, whether the system has an **interface**, the names of the files the person attached, and the fields of a `start_work` for
   the build (title, goal, criteria, kind, repository, envelope, structure). A step with any section empty is refused when the plan is checked: the interview is not over until each is clear.
   Approving this plan is **confirming the summary**; it spends only what the design envelope (3) allows, and it is not the approval of the build.
2. **Stages of a work**, a field of the record, enforced by the platform: `requirements → screens → awaiting_approval → building`. A work made from `start_work` is in `building` from the start, as
   before (the field reads `building` when it is missing, so every work written before keeps working). A system with no interface skips `screens`.
3. **The design envelope.** A work in a stage before `building` runs on an envelope Ranzip writes, not the model: read the whole copy, write only under `docs/`, no command, no host, no outbox,
   no install, `contained`, and a money limit of its own (*Settings › Work › Limit for requirements and screens*, US$ 1.00 by default), with few rounds and little time. The envelope the build will
   use waits in the record as a **proposal** (`build`), not approved and not in force. On top of the envelope, `coordinator::grants` removes, before `building`, every grant to run a command, to
   write with git, to install, to reach a host or to queue a send, and every write outside `docs/`, whatever the envelope says (defence in depth).
4. **The platform checks each stage's output.** The coordinator ends a stage with `work.stage_done`; Ranzip reads the copy and refuses, with the reasons, unless:
   - `docs/requirements.md` has the sections *Users and roles*, *Data*, *Rules* and *Out of scope*, and requirements `R1 … Rn`, each with numbered acceptance criteria `Rn.1, Rn.2 …`;
   - for a system with an interface, `docs/screens/index.md` links every requirement to at least one screen in `docs/screens/` (or says why it has none), every screen it names exists, and no
     screen has a script or loads anything from outside;
   - `docs/plan.md` says, in words, how the build will go.
   `work.deliver` is not offered before `building`.
5. **The review is bound to its content.** On entering `awaiting_approval`, Ranzip computes the **review hash**: the canonical hash of the work's id, the SHA-256 of `docs/requirements.md`, of
   `docs/plan.md`, of every file under `docs/screens/` and of every other file under `docs/` (the build reads them all, so none slips in unseen; at most 200 other files and 20 MB), the hash of the proposed build envelope and the build's criteria. **Start** (`start_build`) is a person's act only: it is refused for an
   `agent:` name or an automatic decision, refused while a round runs (the work must wait for the person, be paused or stopped), refused unless the hash the person was shown is the hash Ranzip computes **again from the files** at that moment, refused when the build envelope does
   not fit the ceiling or the preflight finds something blocking. It then puts the build envelope in force, records the change of envelope like an extension (from, to), records who approved it
   and when, moves the work to `building` and starts the round. With no arrangement of agents approved for the build, the organisation's arrangement of the build's agents is
   taken, as for any work that starts. Before Start nothing can be delivered or sent: `deliver_branch` and `release` refuse, and the work
   screen shows no Deliver. The build's criteria include "every acceptance criterion of `docs/requirements.md` is met".
6. **Changes by talking.** On the review screen the person writes what to change (`work_revise`), or says it to the assistant, which proposes a plan step `revise_work` that the person
   approves like any other step. The assistant gets no tool that changes a work: it stays read-only, and an injected text can at most propose a step the person sees. The request goes in the record as the person's words, the work goes back to a design round under the same design limit, and a new review hash is computed when it is done. When
   Ranzip's own check finds a document wrong after a round, it sends the work back the same way, recorded as `ranzip` and cut to the length of a request,
   and the team's prompt labels it as Ranzip's check, not the person's words; the review screen lists only the person's requests. The new
   envelope of a `revise_work` step is checked before anything changes, so a refused one leaves no request behind. The
   assistant may also propose a different build envelope for the review; it is held to the ceiling and shown before Start.
7. **New system or adjustment.** The assistant says which it proposes. A `start_work` for software on a folder that is not a repository yet, or on a repository with no commit, is refused when the
   plan is checked, with "interview the person and propose `design_work`", unless it carries `skip_design: true`, which the assistant sets only when the person said it is an adjustment, and which
   the plan card shows. A small fix on an existing repository is a `start_work` as before.
8. **Nothing to set up.** When the summary names a folder that does not exist yet, confirming it creates the folder as a new git repository (the parent must exist; the folder must not exist or
   must be empty; nothing is configured in it). The preflight runs before the folder is made, and when the work cannot be made after all, the
   folder (or, for an empty folder that was there, the repository) is taken away again. The files the person attached during the interview are copied into `docs/sources/` of the copy. The requirements analyst and UX designer agents, and the
   ready-made agents the build's envelope names, are installed from the starters when the person does not have them, and the card says so. An archived
   agent is not brought back: the step is refused with the reason. The design envelope is held to the ceiling as well as to the design limit.

## Security review

Threat: **an agent that has been led astray before the person approved anything**, and a page that is shown inside the app.

| Threat | What stops it | Test |
|---|---|---|
| Code is written or run before Start | The design envelope grants writes only under `docs/` and no `exec:`; `coordinator::grants` strips them again before `building`; members only narrow their parent's grants; `access.request` finds no ancestor that holds `exec` | `ranzip-work` stage tests: `exec.run` refused in a contained work before `building`, a write outside `docs/` refused, `access.request` for `exec` refused |
| The design team spends without limit | The design envelope's money, rounds and time, from the settings; a revision runs under the same limit; when it is spent the work waits for the person | design-limit test |
| An agent starts the build | `start_build` refuses an `agent:` name and an automatic decision; no tool, MCP tool or plan operation calls it | `start_build` refusal tests; MCP and catalogue have no start |
| The files change after the person looked | The hash is computed again from the copy at Start; a different hash is refused as stale | test that edits a file after the review |
| The model widens the build envelope during the review | Every proposed build envelope is held to the ceiling and validated; it is shown on the review screen and is part of the hash | `revise_build` tests |
| An injected agent asks for a revision | Only the person revises: the Tauri command, the CLI (both need a terminal or the window), and a `revise_work` plan step the person approves; no agent tool revises | CLI refusal test; executor test |
| Creating the folder harms the person's files | Only a folder that does not exist or is empty, under a parent that exists, from the confirmed summary; `git init` with nothing configured | `ranzip-work` new-repository tests |
| A screen reaches the network or the app | [ADR-0106](0106-an-isolated-preview-of-the-screens.md) | |

**Residual risk, stated plainly.** The interview is guided by the prompt: the platform guarantees that the summary has every section and that no code is written before Start, not that the
questions were good. `skip_design` is set by the model; the card shows it, and a person who approves a plan that says it skips the design skips it.
