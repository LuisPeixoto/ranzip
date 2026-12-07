# Teams

A **team** is a lead and the agents it may ask. It is a convenient way to say "this agent leads, these may be asked" once, to run it
from one place, and to see it as a unit. It is a plain record, not a new kind of agent: running a team runs its lead, with permission to
ask the members. How asking works is in [orchestration](orchestration.md).

![The Teams gallery](screenshots-0.6.0/teams-gallery-light.png)

## What a team is made of

| Part | Meaning |
|---|---|
| `slug` | Its short name (lowercase letters, digits and dashes, up to 48) |
| `name`, `description`, `avatar` | What people see |
| `lead` | The agent that receives the work. It is **not** also a member |
| `members` | The agents the lead may ask (up to 12). They must exist |

be traced. Deleting a team leaves its agents alone; deleting an agent that a team lists leaves a hole that the team page and
`ranzip team show` report, and a run on that team is refused until it is fixed.

## Running a team

- **Command line**: `ranzip run --team research-desk "…"` (not together with `--agent`). The lead's run is marked *team research-desk*.
- **App**: *Chat with the team* on the team page opens the lead's chat in team mode; *New run* has the teams under **Run as**.
- **MCP**: `ranzip.run_agent` takes `team` ([mcp](mcp.md)).

What changes for the lead: it gets permission to ask each member (`execute agent:MEMBER` and `use_tool agents.delegate`, narrowed like any
grant by the lead's own), and its instructions end with an `<available_agents>` index, one line per agent it may ask: name, slug and
description. Descriptions are the only thing a model reads to choose, so write them for that.

![A team page](screenshots-0.6.0/team-page-light.png)

## The ready-made team

`ranzip team add --template research-desk` (or *Add from templates* in the app) installs the **research desk**: the lead
`research-lead`, and `researcher` and `writer` as members. It adds only the agents that are missing and **never overwrites** one you
already have. `research-lead` carries a skill, *delegating-well*, about splitting a question into independent parts, writing tasks a stranger
could do, and checking what comes back; three evaluation cases include one that must delegate (`delegated` check, see [evals](evals.md)).

The starter members use the app's default model like any other starter agent; set one with `--model provider/model` or an alias before
the first run.

## From the command line

```
ranzip team list | show NAME | create NAME --lead AGENT [--member AGENT]… [--name N] [--description D]
ranzip team edit NAME [--lead AGENT] [--add-member AGENT]… [--remove-member AGENT]… [--name N] [--description D]
ranzip team remove NAME --yes | add --template NAME | templates
ranzip run --team NAME [--model M] "…"
```

## Versions and files

Every change of a team is a new version; saving the same content makes none, and a run records which version it was made with.
`ranzip team versions desk`, `diff desk 1 2` and `rollback desk 1` show, compare and go back (a rollback is a new version with the
old content); the team's page has the same under *Versions* ([ADR-0060](adr/0060-team-versions-and-files.md)).

A team travels as one file:

```markdown
---
ranzip: team/1
slug: desk
name: "Research desk"
description: "Finds and writes up."
avatar:
  emoji: "🗂️"
  color: "accent"
lead: research-lead
members:
  - researcher
  - writer
version: 2
---
```

`ranzip team export desk --output desk.md` writes it and `ranzip team import desk.md` reads it (the app: *Import a file* on the
Teams page). Over a team you already have, a file that adds a member or changes the lead is refused until you accept it
(`--accept-wider`).
