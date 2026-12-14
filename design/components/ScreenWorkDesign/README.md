# Work · Requirements and screens

What a person reads and decides before anything of a new system is built (ADR-0105). It is a Card at the top of the main column of the Work
screen while the work is in its requirements, its screens or waiting for review, above the goal; the build's own cards (what it made, the
Review) appear only once the build has started.

- Built from Card, Stepper, Tabs, Markdown, KeyValue, Badge, Callout, EnvelopeCard, Field (a textarea), Button and Skeleton.
- **Stages.** A Stepper with five steps: *Requirements*, *Screens*, *Architecture*, *Your review*, *Build*. The current one is marked with
  a word as well as the accent; *Screens* reads *Skipped* for a system without screens.
- **While the team writes.** One line under the stages says what the team is doing (*The team is writing the requirements. Nothing is run
  and nothing outside docs/ is written until you start the build.*), announced to a screen reader as a status, and what the design spent of
  its limit. When the work stopped to ask the person (a limit reached, a check that failed), a warn Callout *Waiting for you* shows why.
- **Your review** has four tabs:
  - **Requirements**: `docs/requirements.md` rendered by Markdown, untrusted (no raw HTML, links not followed), in a bordered region of
    at most 36rem that scrolls on its own and takes the keyboard focus, so the request box and Start stay close.
  - **Screens**: on the left the index, one row per requirement with its screens as buttons (or *No screen* and why), scrolling on its
    own past 32rem; a long screen name is cut with an ellipsis and shown whole in its title, and the selected one is the subtle button; on the right the
    preview, a frame of the selected screen, sandboxed with nothing allowed, served by `ranzip-preview:` with a policy that runs no script
    and fetches nothing from outside (ADR-0106). The person moves between screens with the links inside them. A caption says *A preview: no
    script runs and nothing is fetched from the internet.* The two columns are measured on the tab itself (a container of at least 40rem),
    not on the screen; narrower, the preview comes first and the index under it.
  - **Plan**: first the plan in plain words (ADR-0111): *Who does what* (one bordered block per agent with what it may reach as mono chips,
    and its tasks with id, title, what each waits for and *Done when*; a task the last request added or changed carries an info Badge), the
    size and expected cost in one muted line, *API and data*, *Assumptions* and *Decisions*. Then `docs/plan.md` rendered by Markdown (or *The team has not written the plan of the build yet.*), the EnvelopeCard of the
    envelope proposed for the build, and *Other files the build reads*: every other file under `docs/`, which the review covers too.
  - **Cost**: a KeyValue with what the requirements and screens spent of their limit, and the money, time and rounds the build may use.
- **Ask for a change.** When there is a plan, a ToggleRow *Only how it is built* sends the change to the architects alone. A textarea and
  *Ask for this change*. The request goes on record with the person's name; the team changes the
  documents and the review comes back. The assistant offers the same in the chat.
- **Start the build** is the one primary action of the card. It names what it approves: *Start the build: agents write the code inside the
  envelope above.* It is disabled, with the reason beside it and tied to it by `aria-describedby`, while the work is not waiting for the
  person (running, or done), while the documents changed since they were checked (*The documents changed:
  they are being checked again*) or a problem stands (each one listed in an err Callout).
- **States.** Loading (a Skeleton), the team writing (the line above, no tabs), review (tabs and actions), error (the documents could not be
  read: nothing can start), success (after Start the card closes and the Work screen shows the build), disabled (see above).
- While the work waits for this review the Work screen shows no build Review and no **Deliver**: Start is the one decision.
- The tab contents sit in a `tabpanel` named after the tab. The card is remade when another work is shown, so nothing of one work's review
  (the chosen screen, a request being typed) carries to another, and an answer read for an earlier state of the work is not shown.
- Everything the team wrote (requirements, plan, index rows, the names of screens) is data: plain text or rendered Markdown, never HTML of
  the app. Long words break; nothing scrolls sideways; the frame keeps a 16:10 ratio and never grows past the column.

## Plan of a build that started

A second Card, *Plan*, on the Work screen while the work builds from a plan (ADR-0112).

- With no change waiting: one line with the number of tasks, a ghost *Show the plan* that opens the same blocks as the Plan tab, and a
  textarea *Change what is being built* with *Ask for this change*.
- While a change waits: a warn Callout with the request; while the architects plan it, a status line says so and the other tasks go on. Once
  planned: only the tasks it touches, their size and cost, what the work has left, the fingerprint, **Drop the change** and the primary
  **Approve the change**, which is bound to the fingerprint.

On the project board, a task a work moves says *Moved by its work* where a card says who is at work.
