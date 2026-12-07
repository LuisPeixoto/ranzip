# ADR-0085: Memory that learns

Status: accepted. Amends [ADR-0013](0013-memory-model-scopes-approval.md) and [ADR-0026](0026-agent-memory-scope.md).

## Context

An agent only remembered what a person typed or approved one proposal at a time, so in practice its memory stayed empty and it
did not get better with use. Saving what a model concludes without asking is also the easiest way to plant something in an
agent: a web page, a ticket or an MCP server only has to say "remember that…".

## Decision

- **Chosen per agent.** `learning` in the definition is absent (off), `suggest` or `automatic`, with an optional model of its own.
  New agents, drafts and templates learn on their own; the agents that existed stay as they were. It needs the agent's own
  memory. Turning it on, or naming another model, counts as a wider definition when a file is imported.
- **After the run, never in it.** When a run completes, a background task makes one model call with a schema for the answer.
  It cannot delay or fail the run. Evaluations, replays, sub-runs, runs that did not complete, runs with long-term memory
  switched off and runs started by the workforce are skipped, as is the simulated `demo` model.
- **What the model is shown.** The person's message and the answer (4,000 characters each), what the person allowed or refused
  with their notes, and up to 20 of the agent's own memories. **Never what a tool returned.** What looks like a credential is
  removed first, and every part is wrapped in tags its text cannot close. The call keeps the run's list of allowed models.
- **What it may ask for.** Add a fact, a preference or a *learning*; confirm one again; correct one; link two. It names
  memories only by handles it was given.
- **The code decides what is saved at once.** In `suggest`, everything waits. In `automatic`, a change waits when the run was
  not asked by a person, or when the run read outside content and the change is not *grounded* in the person's words:
  - *asked by a person* means the desktop chat or *New run*, or the command line with a terminal as input. The label that says
    so is set by the runner and removed from anything a caller sends. A message with more than 2,000 characters of the
    person's own text does not count;
  - *outside content* means an attached file, a task input, a fenced or quoted block in the message, any tool call, recalled
    documents or past work, or an earlier run of the conversation with any of these;
  - *grounded* means the quote the model gave is really in the person's message (fenced and quoted blocks aside), is at least
    12 characters, turns nothing around (same number of negations), holds at least three in four of the memory's words with no
    more than two missing, and every address, path or number in the memory was written by the person.
- **A person's memory is not replaced without them.** Correcting something a person typed or approved always waits.
- **Only the agent's own scope**, checked where it is written. Nothing global, nothing of a project, nothing of another agent.
- **What waits is not used.** It is `waiting`, no run sees it, and it appears in the Inbox, in the agent's memory and in
  `ranzip memory waiting`, to keep or refuse.
- **Everything can be taken back.** Each learned memory keeps the run, the model and the quote. *Undo* removes it and brings
  back what it had replaced; *Forget since* does it for everything from a day on.
- **Limits**, counted in the same transaction that writes: 5 changes a run, 50 a day for an agent, 300 active learned
  memories (past that, new ones wait), 100 waiting.
- **Cost is recorded** for each pass, shown on the agent and counted in the day's spend.
- **Deleting a run** removes what it proposed and was never approved, and the quote from what stays; the cost stays. Deleting a
  conversation can also forget what was remembered from it.

## Seeing it

What was learned is shown as a graph. It is built once, in `ranzip-memory`, from what the store already keeps (items, links,
changes, vectors), and drawn by the app and printed by the command line. The app draws it on a canvas with a small layout of its
own, which keeps a graph library out of the program; the layout is pure and tested, and gives the same picture for the same
memory. Reading it changes nothing. It is read inside one tenant, and a conversation is named with credentials hidden.

## Security review

| Risk | What stops it |
|---|---|
| A page, ticket or server tells the agent to remember something | The learner is never given what tools returned; once a run used any tool or file, only what is grounded in the person's own words is saved, the rest waits |
| The answer of the agent repeats the planted sentence | The answer is shown to the learner but vouches for nothing: grounding looks only at the person's message |
| The model invents a quote | The quote has to be found in the message |
| A true quote is used to vouch for more than it says | Word cover, the count of negations and every number, address and path are checked |
| Text pasted from somewhere else passes for the person's words | Fenced and quoted blocks and long messages do not count; see the limit below |
| A script or a scheduled job writes memory | Only runs a person asked for can save anything at once, and a caller cannot set that label |
| A key said in the conversation is stored | It is redacted before the call and a memory that looks like a secret is dropped; redaction recognises known shapes only |
| A run teaches another agent, or everything | The scope is fixed by the code from the run's agent |
| The learner uses a model the run was not allowed | The call carries the run's allowed models |
| Memory grows without end, or costs do | The limits above; each pass is one call with a bounded answer and a 90 second limit |

## Known limits

- **Text pasted into the line, not fenced or quoted, counts as the person's words.** The grounding rules still apply, but a
  person who pastes a sentence that says "always do X" into a short message has said it.
- Grounding compares words, not meaning. It errs towards waiting.
- Runs of the workforce do not teach: their budget would not see what learning costs.
- A pass that is still going when the desktop app closes is lost; nothing goes back to learn it. The command line waits for it
  before it exits.
- What learning costs is in the day's spend, not in a worker's or a project's budget.
- An exported agent file carries whether the agent learns, never what it learned.

## Consequences

- An agent that learns costs one more model call for each of its runs that completes, workflow runs included (what those
  teach waits for a person).
- ADR-0013's "a person approves every write" still holds for what a model proposes during a run. Learning after the run is a
  second way in, with its own checks, that a person turns on for each agent.
