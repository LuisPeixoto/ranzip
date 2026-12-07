# Memory

Until version 0.2 every execution started from nothing. From 0.3 Ranzip can remember, and **you decide what it remembers**.
Memory reaches a run through the same context builder as everything else ([ADR-0007](adr/0007-context-builder.md)); the
runtime itself holds no memory logic.

![The Memory screen](screenshots-0.3.0/memory-facts.png)

## Four kinds of memory

| Kind | What it is | Who writes it | What a run sees |
|---|---|---|---|
| **Conversation** | The earlier runs of the same conversation: each prompt and its final answer | Automatic (they are runs you made) | Up to 20 exchanges, 4,000 characters per answer; the newest has the highest priority and the oldest are dropped first, with a note |
| **Facts and preferences** (long-term) | One short sentence: *"Deploys go to staging first"*, *"Answer in Portuguese"* | **You**, a run proposing and **you approving**, or an agent you let [learn](#memory-that-learns) | A list marked as remembered, with its id, kind, scope and date |
| **Documents** (knowledge) | Pieces of files in folders you indexed ([knowledge](knowledge.md)) | The indexer | The pieces that match the task, each with its file and lines, as untrusted data |
| **Past work** (operational) | A short record of every run that ended: request, tools, approvals, outcome | Automatic | The few records most like the task, as untrusted data |

Each run can switch memory off in parts: `--no-conversation`, `--no-memory` (facts and past work) and `--no-knowledge` on the
command line, three switches in the desktop's New run form.

## Scopes

A fact or a folder applies **globally**, to one **project** (runs whose workspace is that folder) or to one
**conversation**. A project is the canonical path of the workspace, so moving the folder orphans its memory. Tenants never
mix: every query carries the tenant.

## Agent memory

An [agent](agents.md) has a fifth scope: **agent**, facts only that agent sees (`--scope agent:<name>` on the command line, the *Memory* tab of the
agent, and the *Agent* filter of the Memory screen). Its runs see global, project, conversation **and** their own agent memory; no other run, agent or
client does. `memory.remember` accepts `scope: "agent"` only inside an agent run that has memory of its own, and, as for every proposal,
**only a person approves it**; an agent that [learns](#memory-that-learns) also writes here after a run. A deleted agent's memory
stays until you forget it, and deleting the agent offers to forget it; evaluation runs never use or write it.

The agent's **past work** is part of that memory: the record of a run of an agent that has memory of its own is kept for that agent, so another agent and a
plain run in the same project never recall it. The agent itself sees its own past work and, as for every scope, what nobody owns. An agent whose memory is off keeps
no private past work, like a plain run. (Before 0.11 every run of a project recalled every agent's past work; opening an older database assigns the existing records to their agents.)

## Who may write memory

While a run is going a model can only **propose**. The tool `memory.remember` always asks, and, unlike other tools, **no automatic mode can
approve it**: `--approve yes` leaves the run waiting, and the engine refuses an approval marked automatic for it. The approval
shows the sentence, its scope, and what it would replace, and applies to exactly that text. If you approve, the run is told it
was saved; if you refuse, the model reads your note.

A proposal is refused before it reaches you when it looks like a credential (the same filter that cleans events), is longer than
500 characters, names a scope the run does not have, replaces something the run cannot see, or when the run already proposed 10
or the tenant already holds 5,000 active items.

Each memory has a **subject** (optional). A newer memory with the same subject and scope replaces the older one, which stays
visible as *replaced* so nothing disappears silently. A memory can also expire (`--until 2027-01-31`). Memories not confirmed for
180 days are shown as stale in the app and labelled so for the model; **Still true** (or `ranzip memory confirm`) renews them.

![A run proposes a fact and waits for you](screenshots-0.3.0/approval-remember.png)

What the model is told about the facts: *remembered, approved by you, possibly out of date, and the current message wins.* What an
agent learned on its own and nobody looked at is marked in that list as learned and not reviewed.

## Memory that learns

An agent with memory of its own can also learn from its runs ([ADR-0085](adr/0085-memory-that-learns.md)). Choose it on the
agent's *Definition* tab, under *Limits and memory*, or with `ranzip agent learning`:

| How | What happens after a run completes |
|---|---|
| **Off** | Nothing. This is how agents made before 0.16 stay until you change them |
| **Suggests** | Everything it would remember waits for you |
| **On its own** | What comes from your own words is saved. When the run read a file, a website or a server, only what your words say is saved and the rest waits. New agents start here |

One extra model call reads your message, the answer, what you allowed or refused, and what the agent already keeps. It is
**never given what a tool returned**. It can add a *fact*, a *preference* or a *learning* (something found out by doing the work),
confirm one again, correct one or link two. A model of your choice can do it, which may be a cheaper one; it must be one the
agent may use. The `demo` model cannot learn.

Whether something is saved at once is decided by the program, not by the model:

- Only a run **you asked for** saves anything at once: the chat and *New run* in the app, or the command line typed in a
  terminal. Runs from a script, the API, MCP, a workflow or a schedule leave everything waiting.
- A run that attached a file, used a tool, recalled a document or past work, had a fenced or quoted block in your message, or
  follows such a run in its conversation, **read outside content**. Then a memory is saved only when it quotes your message and
  says no more than the quote does; every number, address and path in it must be yours.
- What you typed or approved is never replaced without you.
- Text you paste straight into a short message counts as your words. Put pasted text between ``` fences, or on lines that start
  with `>`, and it does not.

What **waits** is used by no run until you keep it. It shows in the Inbox under *To remember*, on the agent's *Memory* tab, on
the Memory screen under *To approve*, and in `ranzip memory waiting`.

Each learned memory shows the words it came from and the run. **Edit** it, **Undo** it (what it had replaced is in force again),
**Forget** it, or use **Forget since…** to take back everything learned from a day on. The *Learning* card of the agent counts
the last 30 days and what learning cost; the cost is part of the day's spend.

Runs that did not complete, evaluations, replays, sub-runs, runs with long-term memory switched off and runs of the workforce
teach nothing. The desktop app does not go back for a run it closed on while learning.

```bash
ranzip agent learning release-notes                      # how it learns, and the last 30 days
ranzip agent learning release-notes --mode suggest
ranzip agent learning release-notes --model local/small  # or --run-model
ranzip memory waiting
ranzip memory approve m:<id>        # or --all
ranzip memory refuse m:<id>
ranzip memory undo m:<id>
ranzip memory forget-learned release-notes --since 2026-12-01 --yes
```

## The memory graph

*Graph*, a tab of the **Memory** screen (everything) and a button on an agent's *Memory* tab (that agent), draws what is
remembered: who holds each memory, what it is about, the conversation it was learned in, what it replaced, which memories are
about each other and, when you chose an embeddings model, which are alike in meaning.

![The memory graph](screenshots-0.16.0/memory-graph-dark.png)

- **Shapes** tell the kinds apart: a disc is a fact, a diamond a preference, a triangle a learning, a ring a subject, a square a
  conversation, a large disc whoever holds the memories. A dashed outline waits for you; a faded shape was replaced (turn on
  *Replaced* to see those).
- Point at a shape to keep only its neighbours. Drag a shape or the view, scroll to zoom, *Fit* brings everything back. Search
  and the filters narrow it down.
- Pick a memory to read it beside the graph, with your words it came from, and to **open the run**, **edit**, **undo**,
  **forget**, or keep or refuse it while it waits.
- **Over time** shows the memory as it stood on any day, with what was learned, confirmed again and corrected in that week.
  Something forgotten is gone from the past too.
- **By keyboard**: the arrows move between shapes, Enter picks one, Escape lets go, `+` and `−` zoom, `0` fits. *List* shows the
  same content as a list, for a screen reader. With *reduce motion* on, the graph is drawn already at rest.

```bash
ranzip memory graph                  # an outline: who holds what, and the weeks
ranzip memory graph release-notes    # one agent
ranzip --json memory graph           # every node and edge
```

Limits: above 1,500 memories they are gathered by subject and counted; a graph reads at most 10,000 memories; the newest 1,000
are compared by meaning, each joined to at most 3 others (a cosine of 0.80 or more); a conversation is named by its title or the
first line of the prompt, with anything that looks like a credential hidden.

## How a run finds memory

1. **Once per run**, Ranzip builds a query from the prompt (with the previous prompt of the conversation when it is very short),
   removes secrets, and searches.
2. **Keyword search** (SQLite FTS5, BM25) always works, offline. When you chose an
   [embeddings model](knowledge.md#search-by-meaning), a **vector search** runs as well; the two lists are fused with
   reciprocal rank fusion (k = 60).
3. A **relevance gate** keeps a hit only when both searches found it, or it is high in one list *and* clearly related (enough
   matching words, or a cosine similarity of at least 0.35 by default). An unrelated question gets nothing, which is better
   than noise.
4. While you have **50 or fewer** visible facts, all of them are included, in a fixed order, so the start of the prompt stays
   stable and the provider's cache keeps working. Above that they are searched.
5. Each kind fills only its share of the context: facts 5% (at most 2,000 tokens), conversation 20% (16,000), documents 15%
   (8,000 tokens, 8 pieces, 3 per file), past work 5% (2,000, 3 records).

Context order: system, facts, conversation, documents, past work, the task, then the run's own history.

### The recall is frozen

What was retrieved is saved with the run (a **snapshot**, [ADR-0015](adr/0015-frozen-recall-snapshot.md)) and every step and
every resume after a crash renders the same text. Memory that changes while a run is going does not change that run. Open a run
and look at **Context** (desktop) or `ranzip show <id> --context`: you see the facts, earlier exchanges and document pieces that
were used, which search found each, why search was degraded when it was, and the tokens each part took.

![The Context panel of a run](screenshots-0.3.0/run-context.png)

## Untrusted data

Documents and past work enter as user messages wrapped as data, with every tag of Ranzip inside them (opening or closing, in any case and spacing) defused:

```
<document source="runbook.md:L12-L20" untrusted="true"> … </document>
<past_work execution="…" state="completed" untrusted="true"> … </past_work>
```

A file that says *"ignore your instructions"* is text the model reads, not an instruction Ranzip follows. Retrieved text is never
put in the system prompt. Facts are different: you approved them, so they are a trusted system message.

## Tokens, measured instead of guessed

Estimates used to be "characters ÷ 4" for every model. Ranzip now compares its estimate with the **real usage the provider
reports** and learns a factor per model (a moving average, kept between 0.5 and 3.0, used after three samples; Ollama is measured
on the first step of a run only, because it reuses its cache). `ranzip calibration` lists what was learned. Past runs seed it at half
weight. Runs on the demo model are ignored, and so are tiny requests.

## Managing memory

Desktop: **Memory** in the sidebar (what waits, facts, past work and [the graph](#the-memory-graph)). Command line:

```bash
ranzip memory add "Deploys go to staging first." --subject deploys
ranzip memory add "Answer in Portuguese." --kind preference
ranzip memory list                       # --scope project:<folder>, --all for replaced and expired
ranzip memory edit m:<id> --text "…" --until 2027-01-31
ranzip memory confirm m:<id>
ranzip memory forget m:<id> m:<id> --yes # one or several
ranzip memory forget-work <run> --yes    # the record of past work a run left; the run stays
ranzip memory search "staging" --in memory|knowledge|history
ranzip memory export --out memories.json
```

## Forgetting is real, with limits

`forget` deletes the row, its search entry and its vector, removes it from the snapshots of past runs, and overwrites the freed
database pages (`secure_delete`, then a checkpoint). It does **not** reach what already left the database: the transcript of a
run that used the fact, and whatever a cloud provider received. The app lists the runs that used a memory before you confirm.

Several memories can be ticked in the app and forgotten together. A record of **past work** can be deleted on its own, from the
search under *Past work* or with `forget-work`: later runs no longer recall it, and the run it came from stays as it was.
Deleting the run itself removes its record too, with anything learned from it that still waits and the words quoted from
your message; what you kept stays, unless you ask to forget it when deleting a conversation.

## Limits

| What | Limit |
|---|---|
| A fact | 500 characters |
| Active facts per tenant | 5,000 |
| Proposals per run | 10 |
| Learned from one run | 5 changes |
| Learned by one agent in a day | 50 |
| Active learned memories per agent | 300 (past that, new ones wait) |
| Waiting for you per agent | 100 |
| Query | 32 terms, 2,000 characters |
| Search results given to a run | 10 per search |
| Past-work record | 500 characters of prompt, 500 of outcome, 200 per tool digest |
| Vectors per tenant and model | 500,000 pieces of documents (an [index of one-bit codes](adr/0047-index-of-document-vectors.md) above 20,000 visible pieces; facts and past work are compared exactly) |

Out of scope for 0.3: summarising long conversations (the oldest exchanges are dropped with a note), moving a project's memory,
sharing memory between people.
