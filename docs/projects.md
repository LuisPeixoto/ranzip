# Projects

A project holds **tasks** for you and your agents. A task given to an agent or a team makes it work: moving the task to *In progress* starts an ordinary run, and when the run ends the task
goes to *Review* with the answer as a deliverable. Decisions: [ADR-0036](adr/0036-projects-and-tasks-are-records-that-create-runs.md) (records that create runs) and
[ADR-0037](adr/0037-project-tools-and-the-manager.md) (the tools of a manager).

A task adds no new way to run a model. Its run is an **ordinary run**, with its tree, approvals, cost and events, linked back by the metadata `project` and `task`. The run view says
*From task OPS-38* with a link.

## The shape

- A **project** has a **key** (2 to 5 capitals or digits, starting with a letter: `OPS`), a name, a description, an optional **manager** (an agent), optional start and due dates, and an optional
  **cost limit for each task run**. The key never changes and is never reused. A project can be archived, which hides it and keeps everything.
- A **task** has a key from its project (`OPS-38`, numbers are never reused, not even after a delete), a title, a description, a **state**, a priority, who has it, progress, dates, what it waits for,
  links, deliverables, its runs and its history.
- The **states** are *Backlog*, *In progress*, *Review* and *Done*. The rules below depend on them. The board shows them as four lanes, which a project can
  [change](#lanes).
- **Priority** is urgent, high, normal or low, shown as a flag, a word and a tone.
- **Who has it** is *you*, an agent, a team (through its lead), or nobody. There are no accounts until Phase 27, so *you* is the only person and there is no *Share*.
- **Dates** are days with no time zone. A late due date turns red and says *Today* or *2 days late*.

## Lanes

A project can have its own lanes (*Edit lanes* on its page): up to 12, in your order, each with a name and what it **counts as**, one of
the four states. Moving a task into a lane gives it that state, so moving into a lane that counts as *In progress* starts an agent's run.
Each state keeps at least one lane, so Ranzip can always move a task on: a run that finishes sends its task to the first *Review* lane.
Removing a lane, or changing what it counts as, never changes a task's state; the task shows in the first lane of its state. Decision:
[ADR-0068](adr/0068-project-lanes.md).

## Repeating tasks

A task can come back: in its drawer, *Repeats* is daily, on weekdays, weekly or a [cron expression](workflows.md#cron-expressions), in
a time zone (the computer's by default). At each time a copy (title, description, priority, assignee and links) is made in the first
Backlog lane while the app or `ranzip serve` runs; the original keeps the schedule, even once it is Done. A copy starts nothing: move it
to start an agent, or let a [workflow](workflows.md#tasks) do it. A time that passed while nothing was running is counted as missed and
not made up, and an archived project makes nothing. Decision: [ADR-0069](adr/0069-repeating-tasks.md).

## Files

*Copy file* in a project's settings, or `ranzip project export KEY`, writes the project: its settings, lanes and tasks, with what each
waits for, links and repeats. Runs, costs, deliverables and history stay behind. *Import* (or `ranzip project import FILE`) shows what
the file would make, then makes a **new** project, under another key when the file's is taken. Everything is checked first and nothing
is written unless all of it is right. Tasks of agents or teams that do not exist here become yours, a missing manager is left out,
nothing starts a run, and the imported tasks do not start *Task changes* workflows. A file is at most 5 MB. Decision:
[ADR-0070](adr/0070-project-files.md).

## What moves a task

| Move | What happens |
|---|---|
| To **In progress**, a task an agent or a team has | A run starts, with a prompt made from the task, its project and what it builds on. It may spend at most the project's limit for a task run (on top of the agent's own limits) |
| To **In progress**, a task you have or nobody has | Nothing starts; it is a card in a lane |
| A run **finishes** | The task goes to **Review**, its progress is 100 and the final answer becomes a deliverable. It *needs you* |
| A run **fails** | The task stays in *In progress*, marked *Run failed* with the reason. It needs you. *Run again* starts a new run, with an optional note |
| To **Review**, from the drawer | It needs you until you act |
| **Send back** (Review to *In progress*) with a note | The agent runs again, and the note is in its prompt |
| To **Done** | Progress is 100. A task under a manager asks like any other change (see below) |
| Out of *In progress* while a run is going | Ranzip asks first, then stops the run. What the run already produced stays |
| To **In progress** while a task it **waits for** is not Done | The card says *Waiting for OPS-31*; the run starts by itself once it is Done |

A task made from the plan of a [work](planning.md) is moved by its work: while the work is going, it is not moved, renamed, rewritten, reassigned
or run by hand, its dependencies do not change and it starts no run of its own. Its card says so.

A task has **dependencies** on tasks of its own project, with no cycles. The timeline draws them. *Needs you* is never stored: it is read from the task (in Review, a failed run, a run waiting for an
approval) and it also puts an item in the **Inbox**.

## The manager

A project can have a **manager**: an agent that plans it. *Ask the manager* starts a run of that agent with access to this one project, and while it is going the project says it is planning. It
works through tools:

| Tool | What it does | Asks? |
|---|---|---|
| `tasks.list`, `tasks.get` | Read the tasks of the project | No |
| `tasks.create`, `tasks.update`, `tasks.comment` | Plan and write | Yes, every call |
| `tasks.move` | Move a task, a move to Done included | Yes, and only a person looking at it can approve: no automatic mode can |

The grant is `project:KEY` (read) or `project:KEY:write` (plan). A manager cannot touch another project. History records "asked to move OPS-33 to Done, approved by you".

A run a task started gets `task:KEY` and nothing wider: `task.report_progress`, `task.add_deliverable` and `task.note` on that one task, which only change the task's own record and so do not ask.
This is where real progress (64%) and an agent's own deliverables come from.

## Views

*Projects* sits in the Work group of the sidebar.

- **Projects** lists them as cards: key, name, progress ("18 of 29 tasks"), the manager, the due date, who has tasks, and how many need you. *Active* and *Archived*.
- **Board** shows the four lanes. Drag a card with the pointer (it tilts and lifts), or with the keyboard: Space picks it up, the arrows move it between lanes and places, Space drops it and Escape
  lets it go; each step is said in a live region. *Add task* is at the foot of each lane. Filters: *Everyone*, *Agents*, *People* (the tasks you have) and *Urgent and high*.
- **List** is the same tasks as a table you sort by key, priority, state, progress or due date.
- **Timeline** draws each dated task as a bar from its start to its due date, filled by progress and tinted by priority or state, with a line for today, in *Days*, *Weeks* or *Months*. An arrow
  joins a task to the one that waits for it, and is red when the later one starts before the first is due. Tasks with no dates are listed under the grid.
- **Deliverables** lists what the project produced, by task: an agent's answer (it opens in place), a link, a file's text.
- **History** is everything that happened, newest first, in sentences, with filters for moves, runs and approvals.
- The **task drawer** edits a task in place (fields, dependencies, links), shows the run with its cost and *Open run*, the deliverables, the activity and a note field, and has the buttons that
  move it. A link to a pull request shows its number, and its state (open, merged, draft) when a GitHub or GitLab connection can read it.

Search (⌘K) finds projects and tasks by key and title. The design system's [known differences](design-system.md#known-differences) are listed, and the screens this phase added to it are
logged in `design/local-additions.md`.

## The command line

```
ranzip project list [--archived] | create KEY NAME [--manager A] [--due D] [--cost-limit USD] | show KEY | edit KEY … | archive KEY | restore KEY | remove KEY
ranzip project lanes KEY [--set NAME:STATE]…   shows the lanes, or replaces them in this order
ranzip project export KEY [--out FILE] | import FILE [--key K] [--dry-run]
ranzip project ask KEY [PROMPT]       asks the manager to plan, and follows its run
ranzip task list [KEY] [--state S] [--mine] [--needs-you]
ranzip task add KEY TITLE [--assign WHO] [--priority P] [--start D] [--due D] [--after OPS-31] [--state S]
ranzip task show T [--full] | edit T … | comment T TEXT | link T URL | deliver T (--text | --file | --url) | remove T | history KEY|T
ranzip task move T LANE|STATE [--note TEXT] [--stop-run] [--no-wait]    follows the run; exit 3 when it waits for a person
ranzip task restart T [--note TEXT]
ranzip task edit T --repeat "0 9 * * 1" [--timezone Europe/Lisbon]   (--repeat none stops it)
```

Managing works while the desktop app is open, because it needs no engine. Moving a task to *In progress*, `task restart` and `project ask` start a run, so they need the engine and with it the
data folder: close the app, or do it there. The app and `ranzip serve` keep tasks moving on their own (a finished run sends its task to Review; a task that waited for another starts).

## Persistence

Schema 7: `projects` (with the counter that numbers tasks), `tasks` (with a revision for optimistic writes) and `project_events` (the history). Since schema 32 a task may name the work task it mirrors. See [persistence](persistence.md).

## Limits

No *Share* or other people (Phase 27). Weekly planning and the autonomy levels are in the [workforce](workforce.md) guide.
