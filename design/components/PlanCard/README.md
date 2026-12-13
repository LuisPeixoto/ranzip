# PlanCard

A change the assistant proposes and a person answers: what will be reused, created and changed, what will still ask on its own, what
waits for the person and what Ranzip cannot do yet.

- The head names the plan, its state (a Badge with a word) and the number of steps. The summary under it is the assistant's own words;
  every row below is written by the interface from the plan's data, so it is translated and cannot be phrased by a model.
- Sections, in this order, each shown only when it has rows: **Reused**, **Create**, **Change**, **Remove**, **Run**, **Still asks you**,
  **Needs you**, **Not possible yet**. *Not possible yet* is plain text: no link and no control.
- A row has a tile with the area's icon, a title, one line of detail and at the right its state: *Exists* for what is reused,
  *Asks you* (warn, shield) before approval, then *Done*, *Applying* (live dot), *Waiting for you* (warn), *Failed* (err, with the
  reason in the detail) or *Skipped*.
- States: **Proposed** (accent border and halo; **Approve plan** primary, **Reject** secondary), **Applying** (**Stop**),
  **Waiting for you** (warn halo; the waiting step carries **Approve** and **Refuse**), **Done**, **Failed**, **Stopped**,
  **Rejected** and **Replaced** (muted, no actions, with a line that says a newer plan took its place).
- The footer shows the fingerprint of the plan in mono. The answer is bound to it and can be given once. There is no
  "do not ask again".
- To change a plan, the person writes in the conversation; there is no edit button.
- **A new system** (`design_work`, ADR-0105) is one row in **Create** that says *Requirements and screens first* and, under it, the summary
  of the interview the person confirms by approving: the system in one line, then *Users*, *Roles*, *Data*, *Rules* and *Out of scope*,
  each a short list, and whether it has screens. When the two ready-made agents (requirements analyst, UX designer) are missing, a line
  says they are added; a new folder is named with *A new project is made in*; attached files are listed. The build's envelope is shown
  as *Proposed for the build* and is not approved here: the person starts the build on the work's review.
- **A change asked during the review** (`revise_work`) is one row in **Change** with the person's words as its detail.
- **Start work** that says it is a small change (`skip_design`) carries the line *A change to something that exists: no requirements or
  screens first*, so a person sees what the assistant decided.
