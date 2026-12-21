# Workforce

The workforce puts your agents in an organisation: each **worker** is an agent with a role, a department, someone to answer to, a level of **autonomy**, a weekly budget and a time for each task. It may also carry a **rank**, a **class of model** and a preferred model ([allocation](allocation.md)). A
**virtual manager** plans the week and writes the report on Fridays. The design is in [ADR-0038](adr/0038-workers-are-records-over-agents.md),
[ADR-0039](adr/0039-autonomy-is-decided-by-the-policy.md) and, for ranks and models, [ADR-0097](adr/0097-ranks-classes-and-structures.md) and [ADR-0098](adr/0098-allocation-and-escalation.md).

![The org chart](screenshots/workforce-chart-light.png)

## Workers and departments

- A worker is a record **over an existing agent or team**. Hiring does not change it: its tools, access and versions stay as they are, and removing the record changes nothing about it.
  One short name is one worker.
- A **team** that is a worker has its own level, budget and figures. Runs of the team (and everything they delegate) are held to its record, and still ask whatever its lead
  always asks about; they count for the team and not also for the lead or members. A team cannot be a manager, and nobody reports to one. Decision:
  [ADR-0071](adr/0071-teams-as-workers.md).
- Every chain of *reports to* ends at **you**. A worker cannot be freer than who it reports to, and its weekly budget cannot be larger than theirs (if the manager has a budget, the worker needs one).
  Lowering a manager below its reports is refused until the reports are lowered.
- A **department** groups workers for people to read, with an optional lead, who must be one of its workers (moving a lead elsewhere asks you to choose another first).
- In the *Departments* view a card is dragged to another department (or focused and moved with **M**, the arrows and Enter). Only the department changes, and a department's lead is not moved until the department has another.
- *Org settings* hold a weekly budget for everyone (empty means none), the level new workers start at (Ask) and the departments. A department with workers cannot be removed.

## Ranks, classes and models

- A **rank** says how much responsibility a worker carries: Strategic, Specialist or Operational. When a worker has none, it is Strategic if others
  report to it, and a Specialist otherwise.
- A **class** of model (Economy, Standard or Advanced) says how capable the model of its work must be. A **preferred model** is one its agent allows.
- None of them changes autonomy, budgets or who may be asked. They change only which model the worker's delegated tasks and runs use. The
  policy that decides this, and how it is recorded, is in [allocation](allocation.md).
- Set them in the worker's page or panel on the desktop, or with `ranzip worker hire` and `ranzip worker edit`. A plan step that sets one asks you
  first, as it does for a budget.

## Autonomy

Five levels, set for a worker, apply to the runs the **workforce starts**: a task's run, a manager's run and a scheduled one. A run you start yourself from *New task* is unchanged.

A **workflow** that runs a worker (an agent or team step, or a loop) holds it to its restrictions and gives it nothing: its level and its *still asks* list apply and its week's
money caps the run, but a call the default policy holds still asks even at Notify, Budgeted or Full, and the time for a task does not apply.

| Level | What it means |
|---|---|
| Suggest | Proposes; you act. A call that changes something does not run. It is recorded as a proposal with its exact arguments, and the model is told it was proposed |
| Ask | Every call that changes something asks, which is stricter than the default |
| Notify | A call that is held **only by the default policy** (a tool that can change data, or that asks without being person-only) runs without asking. It is recorded with the tool, the arguments and the level, and you are told |
| Budgeted | As Notify, within the weekly budget and the time for a task |
| Full | As Budgeted; reported in the weekly report |

What **never loosens at any level**: a tool only a person who is looking may approve (`tasks.move`, `memory.remember`), a call an explicit approval rule in the policy holds, and the access
patterns on the worker's own *still asks* list (such as `repo:acme/web:write`). A missing grant is still a denial. A delegated child runs at the level of the run that asked it.

**The agent's own permissions count too.** An agent may carry [permissions](agents.md#what-it-may-do-without-asking); of its
answer and the worker's level, the stricter wins. A new agent *reads freely*, so a worker at Notify, Budgeted or Full still asks
before a change until the agent is *trusted*. In a workflow, an agent whose level you chose is not held beyond what both allow.

**Limits.** Every run of a worker gets its time for a task. Its cost limit is the smaller of what was asked and what is left of the worker's weekly budget and of the organisation's. When either
week is spent, a new run **starts at Ask** and says why, so nothing changes without a person. A week starts on the day set in *Org settings* (Monday unless you change it), in the computer's time zone.

**Changed in 0.21: the weekly budget also caps the runs a worker delegates.** A delegated run is given a share of the money its parent has left, and the parent's
money is the cost limit above, so a worker's delegations cannot spend more than what is left of its week. Its spend is counted once, as before.

## What is measured

Figures are derived from projects, executions and evaluations, never stored: open **tasks**, the share done **on time** (tasks with a due date that went to Done in the last 30 days on or before it),
the latest finished **eval** score, spend **this week** and runs **waiting** for a person. A manager's figures include everyone who reports to it; a dash means there is nothing to measure yet.
Spend counts each cost once: a run's cost leaves out the runs it delegated, and evaluation runs are not counted.

## The manager's week

A worker marked as a manager can be asked to **plan the week** or **write the report**. Both start an ordinary run under its level and budget, with `org.team` (who reports to it, what each has open
and spent, how free each one is) and the projects it manages (`project:KEY:write` for the plan, read-only for the report). The answer is kept and sent to the Inbox. Every change the plan wants
still goes through `tasks.*`, so it asks or runs by the manager's level.

A manager has a **schedule**: plan on Mondays at 09:00 and report on Fridays at 16:00. It is **off** until you turn it on, runs only while the app or `ranzip serve` is open, does not catch up the
slots that went by while it was off, and records a missed slot instead of running it late.

## From a file

*Import* (or `ranzip org import FILE`) reads an `org/1` JSON file, as *Copy org file* or `ranzip org export` writes it, or a CSV whose
first line is exactly `name,role,department,reports_to,kind` (names are short names or what people call them; `reports_to` empty or
`you`; `kind` `agent` or `team`). It shows row by row what would happen, including every change to a level, budget, *still asks* list, manager flag,
rank, class or model, and applies **all of it or none**, only while the organisation is still as it was shown. Agents and teams are never
created, nobody is removed, and a department a JSON file lists is added when missing. A file is at most 1 MB. Decision:
[ADR-0072](adr/0072-org-chart-import.md).

## The screens

The *Workforce* entry of the sidebar opens the org chart, a list and the activity of the workers, with the selected worker's panel; a worker has a page with its figures, its autonomy, its schedule,
its open tasks and its week. *Hire a worker* and *Org settings* are modals. The Inbox has a section for what the workers did that is worth a look (plans and reports, proposals, calls that ran
without asking at Notify, budget warnings); it does not count in the bell, because nothing waits for an answer.

![A worker](screenshots/worker-page-light.png)

**Workforce › Allocation** is a tab of the screen. It holds the policy of [allocation](allocation.md#the-policy), which you can edit there, and
the figures of the usage ledger for a period of 1, 7 or 30 days, grouped by agent, team, project, work, activity, model or provider: spend, how each
model did on each kind of task, and what a cheaper class could have saved. The org chart and a worker's page show its rank and class as badges.

## The command line

```
ranzip org export [--out FILE] | import FILE [--apply]
ranzip org show | settings [--budget USD|none] [--level L] [--week-start DAY] | activity [--limit N] | notices [--read]
ranzip org policy [--on|--off] [--class CLASS=MODELS]… [--max-class CLASS] [--advanced-cap USD|none] [--escalation on|off] [--max-escalations N]
ranzip org dept add SLUG NAME [--description T] [--lead W] | edit SLUG [--name N] [--description T] [--lead W|none] | remove SLUG
ranzip worker list | show W | fire W | level W LEVEL | schedule W on|off
ranzip worker hire AGENT|TEAM [--team] --role R --dept D [--reports-to W|you] [--manager] [--level L] [--budget USD] [--task-time MIN] [--still-ask ACCESS]… [--rank RANK] [--class CLASS] [--model MODEL]
ranzip worker edit W [--role R] [--dept D] [--reports-to W|you] [--manager BOOL] [--level L] [--budget USD|none] [--task-time MIN] [--still-ask ACCESS|none]… [--rank RANK|none] [--class CLASS|none] [--model MODEL|none]
ranzip worker plan W [PROMPT] | report W [PROMPT]        # start a run and follow it
```

Everything but `plan` and `report` needs no engine, so it works while the app is open. `--json` prints the same facts.

`ranzip org policy` with no option shows the policy. `--class economy=openai/gpt-mini,local/small` sets the models of a class, best first, and
`--class economy=none` goes back to the connected models. `--advanced-cap 5` caps the advanced models at five dollars in the last seven days, and
`none` removes the cap. The rest of the options are described in [allocation](allocation.md#the-policy).

## Not here yet

People other than you and hiring them, and a daily budget (Phase 27, with the Command Center).
