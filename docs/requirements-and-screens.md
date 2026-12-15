# Requirements and screens

When you ask Ranzip for a **new system**, no code is written first. The assistant interviews you, the team writes the requirements and draws the
screens, and you review all of it on one screen before anything is built. Pressing **Start** there is the only approval of the build. A small
change to something that exists skips all of this, and a system with no interface skips the screens.

The decisions behind this page are [ADR-0105](adr/0105-requirements-and-screens-before-code.md) (the stages and the approval bound to the
content) and [ADR-0106](adr/0106-an-isolated-preview-of-the-screens.md) (the preview of the screens). The work that follows is described in
[work](work.md).

## The flow

1. **You ask.** *I want a system to book the meeting rooms of the office.* You can attach files (a spreadsheet of the rooms, notes from a
   meeting) with **Attach** under the assistant's message box.
2. **The interview.** The assistant asks, in plain words and at most three questions at a time, until it knows who uses the system, what each of
   them may do, the data it keeps, the rules it follows, what is left out and whether people use it through screens.
3. **The summary.** The assistant proposes one plan step, *Requirements and screens for …*. The card lists what the interview found, the folder
   (and whether a new project is made there), the files the team reads and the envelope proposed for the build. Approving it confirms the
   summary and starts the design stages; it does **not** approve the build.
4. **Requirements.** The requirements analyst writes `docs/requirements.md` and `docs/plan.md`.
5. **Screens.** The UX designer draws the screens in `docs/screens/`, with an index that links every requirement to its screens.
6. **Architecture.** Architects close the API and the data model and break the build into small tasks ([architects and the plan](planning.md)).
7. **Your review.** The work screen shows the requirements, the screens (clickable), the plan and the cost. Ask for any change in your words;
   the team changes the documents and you review them again.
8. **Start.** Pressing **Start the build** approves the build with exactly what you read. The work then runs like any other
   [work](work.md), and its criteria include that every acceptance criterion of `docs/requirements.md` is met.

The assistant says whether it took your request as a new system or as an adjustment. A request for software in a folder that is not a
repository yet, or in a repository with no commit, is a new system unless you said it is a small change; then the step says *A change to
something that exists: no requirements or screens first*, and you can refuse it.

## What the team writes

| File | What it must have |
| --- | --- |
| `docs/requirements.md` | Sections for users and roles, data, rules and what is out of scope, and requirements headed `R1`, `R2` …, each with numbered acceptance criteria `R1.1`, `R1.2` … At most 200 requirements and 256 KB. |
| `docs/plan.md` | The plan of the build in words. At most 128 KB. |
| `docs/screens/*.html`, `*.css`, images | The screens, in HTML and CSS, linked to each other. No script, no event attribute, no embedded page, no `@import`, nothing loaded from outside the folder. At most 150 files, 5 MB each and 20 MB in all. |
| `docs/screens/index.md` | A table with one row per requirement: its screens, or *no screen* and why. Every requirement appears once, and every screen it names exists. |
| `docs/sources/` | The files you attached, copied as text by Ranzip, for the team to read. Each gets a plain name (`rooms.md`); at most 10 are copied, and the journal says when some were left out. |
| Any other file under `docs/` | Allowed, and part of what you review: the build reads it as it reads the requirements, so it is bound to Start too (at most 200 files and 20 MB together, no links). |

The section headings may be written in any language of Ranzip (*Usuários e funções*, *Datos*, *规则* …). Ranzip checks these rules itself
when the team says a stage is done (`work.stage_done`), and again before you review and before the build starts; the team is told what is
missing and fixes it. A system with no interface has no screens and no index.

## What the team may do before Start

Before the build, the work runs with an envelope Ranzip writes, not the one proposed for the build:

- it reads the project and writes **only under `docs/`**;
- it runs **no command**, reaches **no host** and sends nothing out;
- it may hand nothing over (`work.deliver` is not offered);
- it has a cost limit of its own, 14 rounds and 180 minutes.

This is enforced where the round is prepared, from the stage in the record, whatever the record's envelope says: an edited record or an
agent that asks for more cannot widen a design round. The agents the step needs (the requirements analyst, the UX designer and the [architects](planning.md)), and the
ready-made agents the build's envelope names (such as `software-engineer` and `code-reviewer`), are added to your agents when you do not
have them, and the card says so. One you have archived is not brought back for you: approving the step says so and stops.

## What it costs

The requirements, screens and plan of one system may spend at most **US$ 1.00** unless you change it:

```sh
ranzip settings set design.max_cost 2.50
```

The limit is more than zero and at most US$ 50, and a new system takes the value in force when its summary is approved. It is held to your
ceiling ([the envelope](work.md#the-envelope)) too: with a ceiling of US$ 0.50, the stages before the build spend at most that. When it is spent,
the work stops and asks you, like any [envelope limit](work.md#the-envelope): widen its money (**Widen** on the work screen, or
`ranzip work extend`) and it goes on. With an envelope that also runs commands or writes outside `docs/`, no round starts until the build. The cost
of the design rounds is shown on the review and is not counted against the build's envelope.

## Review and Start

The review is the work screen of the system while it waits for you:

- **Requirements:** `docs/requirements.md` as it is now.
- **Screens:** the index of requirements and their screens, and a preview of the chosen screen. Move between screens with their links.
- **Plan:** who does what and after what, what each may reach, the API and data, the assumptions and decisions ([architects and the
  plan](planning.md)), then `docs/plan.md` and the envelope proposed for the build.
- **Cost:** what the design spent and the most the build may spend in money, time and rounds.

Below them, **Ask for this change** sends your words to the team, and **Start the build** approves the build. The review has a hash made
from every file you are shown, the proposed envelope and the criteria. Start is bound to that hash: if a file changed after it was shown,
Start is refused and the review is made again. Only a person starts a build; an agent, a model, an automatic decision or an MCP client
cannot.

The preview runs no script and loads nothing from the internet: the screens are served by the app itself, only from `docs/screens/` of this
work's copy, in a frame with no access to the app. See [ADR-0106](adr/0106-an-isolated-preview-of-the-screens.md).

From the command line:

```sh
ranzip work review 01JX…            # the documents, the cost and the hash
ranzip work revise 01JX… "Put the admin screen first"
ranzip work revise 01JX… "Comments as their own task" --plan
ranzip work start 01JX… --hash 4f9c…
```

`work start` and `work revise` need you at a terminal. MCP clients see the stage and the review hash of a work, and cannot start or revise
it ([MCP](mcp.md)). You can also ask the assistant for a change while you review; it proposes an *Ask for a change to …* step that you approve.

## Limits

- The interview is led by the prompt. Ranzip enforces that the summary has every section before the stages begin, not that the questions
  were good ones.
- The preview shows HTML and CSS only: links between screens work, anything that needs a script does not.
- The checks read structure (headings, numbers, links, files), not whether a requirement is right. Read them.
- Whether a request is a small change is the assistant's call, shown on the card; refuse the step when it is wrong.
- A revision runs under the same design limit; when it is spent, widen the money of the work or start with what you have.
- Translations of the new screen have not been read by native speakers.

## Troubleshooting

- **Start is greyed out.** The text beside it says why: the documents are not ready, they changed and are being checked again, they have
  problems (listed above the tabs), or a round is still going.
- **“That is not what the requirements, screens and plan are now”.** A file changed after the review was shown. Look at it again; Start then
  uses the new hash.
- **The assistant went straight to `start_work` for a new system.** It said it took the request as a small change. Refuse the step and say it
  is a new system.
- **“has nothing committed yet, so this is a new system”.** The assistant proposed a plain `start_work` in an empty repository; it should
  interview you and propose the requirements and screens instead.
