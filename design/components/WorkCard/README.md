# WorkCard

A piece of work the agents do in rounds, as a card: what it is, where it stands, what it has used of the envelope a person approved
and who is on it. It is the same card in the Work list, in the assistant's thread and in the Inbox.

- The head has the title, the kind (an outline Badge: *software*, *research*, *automation*) and the state (a Badge): **Running** (live
  dot, accent), **Waiting for you** (warn, alert icon), **Paused**, **Done** (ok), **Failed** (err) or **Stopped** (muted).
- The body is the goal in the person's words, then three meters: **Money**, **Time** and **Rounds**, each *used / limit*. A meter turns
  warn when 80% is used and err when it is spent; the number is always written, so colour is never the only signal.
- Under the meters: the agents working (a stack of avatars) and one line of what is happening now, written by the interface from the
  record, never by a model.
- **Waiting for you** has a warn border and halo, and its first action is **Answer**. **Done** shows what it changed and the command
  that proved it, and its first action is **Take the branch**. **Failed** says why in one sentence and keeps the copy.
- Actions: **Pause** while it runs, **Open** always, **Continue** when it can go on. There is no *Delete* here: discarding the copy
  is in the work's page, with its own confirmation.
- A goal, a title or a summary came from a person or a model: it is shown on one line, cut at the end, as data.
