# Work

Where the work the agents do in rounds is followed: a list on the left, the piece of work that is open on the right.

- Built from List, Card, Badge, MetricTile, KeyValue, Callout, Avatar, Tabs and the three cards of this phase: WorkCard (its compact form is the
  row of the list), ActivityList and EnvelopeCard. An item **Work** sits right under *Assistant* in the sidebar, with a warn count of what
  waits for the person.
- **List.** Newest first, with the tabs *Open* and *All*. A row has the title, one line (the round and the money, or *asks you one
  question*, or *branch ready*) and the state as a Badge with a word. A piece of work that waits for the person is listed first among the open ones.
- **Header.** The title, kind, when it started and the conversation it came from (a link), the state, and the actions: **Pause** and **Stop**
  while it runs, **Continue** when it can go on. *Stop* asks nothing: it keeps the copy.
- **Body, left.** The goal and how to tell it was met; four MetricTiles (**Money**, **Time**, **Rounds**, **Agents**, each *used of limit*);
  the **Activities**; the **Rounds**, each with its state, one line and its cost.
- **Body, right.** **What it made**: the branch, where it started, what changed so far, *See changes* (the diff, file by file) and *Open the
  copy*; once handed over it also lists the proof, the commands that exited 0, and offers **Deliver**, which opens the Review (see ScreenWorkReview). Under it the
  **Envelope** with what is used.
- **Waiting for you.** A question, or an envelope that is spent, is a warn Callout at the top of the body with its own action
  (see ScreenWorkDecision); the same item appears in the Inbox and in the bell.
- **Empty.** *No work yet. Ask the assistant for something that is worth a few rounds.* with a button that opens the assistant.
- **Failed** says why in one sentence at the top of the body; the copy is kept and *Continue* is offered while the envelope has room.
- **Discard** (delete the copy, keep the record) is in a menu of the header, with a confirmation that says what goes and what stays.
- Everything a model or a person wrote (a goal, a summary, an activity, a question) is one line of data, cut at the end.
- **Organisation** (see ScreenWorkOrganisation) sits above the activities when more than one agent works.
