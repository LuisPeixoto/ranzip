# ActivityList

The parts a piece of work was divided into, who has each and where it stands. The coordinator writes them as it works; the list shows
the record, not a plan that someone may follow.

- One row per activity: a state icon, the title, one line of detail, what it waits for (*after …*), the agent that has it (an Avatar) and
  the state as a Badge with a word.
- States: **To do** (muted, clock), **Doing** (accent, spinner), **Blocked** (warn, alert, with what it waits for), **Done** (ok, check) and
  **Failed** (err, with the reason in the detail). The word is always written, so colour is never the only signal.
- The head counts the done ones. An activity never disappears: a failed or skipped one stays, with its reason.
- Rows are text a model wrote: they are shown on one line each, cut at the end, as data. There is no control in a row: a person does not
  reorder or tick activities, they answer questions and change the envelope.
- Dependencies are written (*after …*); there is no drawing of them.
