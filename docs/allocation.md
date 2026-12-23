# Allocation

Allocation chooses the **model** for work Ranzip starts on your behalf: the tasks an agent delegates to other agents, the rounds of a piece of
[work](work.md), and the runs the [workforce](workforce.md) starts for a worker. It gives each task the cheapest **class** of model that is enough,
tries a task again on a stronger class when it fails for want of capability, and keeps the record of what each model cost and how often it got
things right the first time.

The decisions are [ADR-0097](adr/0097-ranks-classes-and-structures.md) (ranks, classes and structures),
[ADR-0098](adr/0098-allocation-and-escalation.md) (choosing and escalating, with the security review) and
[ADR-0099](adr/0099-the-usage-ledger-and-quality.md) (the ledger and quality).

Two things to know first:

- **Allocation only narrows.** It picks a model from the ones the agent, the run above it and your policy already allow. It never adds a
  model, a permission, money or autonomy.
- **It is on by default, and it never changes a run you start yourself.** A run you start with a model of your own keeps that model. Turn
  allocation off with `ranzip org policy --off`, and delegated tasks use their agent's own model again, as before.

## Ranks

A **rank** says how much responsibility a worker carries. It is optional on every worker.

| Rank | What it means | The class it starts from |
|---|---|---|
| Strategic | Plans, decides and coordinates others | Advanced for planning and hard work; Standard for its other tasks |
| Specialist | Does specialised work | Standard |
| Operational | Does routine work | Economy |

A worker with no rank gets one from the organisation: a worker that others report to is Strategic, and any other is a Specialist. A rank does
not change autonomy, permissions, budgets or who may be asked. It changes only which model is chosen.

## Model classes

A **class** says how capable a model must be. A model's class comes from the catalogue's tier (1 and 2 are Economy, 3 is Standard, 4 and 5
are Advanced). A model whose tier is unknown is Standard. If you list a model under a class in the policy, that class wins over the tier. A
model belongs to one class only.

A worker may also carry a class of its own and a **preferred model**. The preferred model must be one its agent allows. Ranzip checks that
when you save it and again when a model is chosen.

## The policy

There is one policy for the whole organisation. Change it in **Workforce › Allocation** on the desktop, with `ranzip org policy`, or by asking
the [assistant](assistant.md).

| Setting | Default | What it does |
|---|---|---|
| Choose models | On | Off: delegated tasks use their agent's model, as before |
| Models by class | None | The models of each class, best first. With none, the connected models are sorted into classes by tier, and the cheapest priced model comes first |
| Most a task may reach | Advanced | No choice goes above this class |
| Advanced cap | None | The most the advanced models may cost in the last seven days |
| Try again on a stronger model | On | See [escalation](#escalation) |
| Most tries | 2 | How many times one task may be tried again (0 to 4) |

When the assistant changes the policy, or a worker's rank, class or preferred model, the change is a step of a plan that asks you before it is
applied. A higher class costs more, so a person decides it.

## How a model is chosen

Each delegated task, each round of a piece of work and each workforce run goes through the same steps. The first step that decides, decides.

1. **The worker's preferred model** is used when it is allowed, fits the money the task has, has not done this kind of task badly, and no
   failed attempt asks for a stronger class.
2. **The class** comes from the first of: the class the work's structure sets for the agent, the worker's own class, and the class of its
   rank. The rank is the one the structure gives the agent in that work, or else the worker's own (derived when it has none). A hard task
   (complexity or risk high) goes one class up. An easy one (complexity and risk both low) goes one class down.
3. **The policy holds the class down.** No choice goes above the most a task may reach. With an advanced cap, the advanced class is used only
   for a task that has a money limit, and only when the week's spend plus that limit stays under the cap. Otherwise the choice falls back to Standard.
4. **The record may step down.** If the cheaper class has at least five tasks of the same kind and complexity in the last 30 days, and at least
   90 % of them were right the first time, the cheaper class is used. Never for a high-risk task.
5. **A small share of choices is measured one class lower.** About one choice in twenty tries a cheaper class, so that the record can learn
   from harder work too. Which choices are measured comes from a number made from the task itself, so a restart plans the same task the same
   way. Never for a high-risk task.
6. **Money.** When a task has a money limit, a class whose cheapest model cannot make at least three calls within its share goes down. A
   model with no known price is never given a limited share: its calls would be recorded as free, and no limit could stop them.
7. **A model of that class.** The models you listed for the class come first, in order. Then the cheapest priced model. A model that got
   fewer than half of its recent tasks of this kind right the first time (at least five tasks) is skipped.
8. **Nothing usable in the class.** The nearest class with a usable model is used. If there is none, the agent's own model is used and the
   record says so.

The answer is then checked against the lists. The chosen model must be allowed by the child's agent **and** by the run that asked for it, and
every model its name could fall back to must be allowed too. If any check fails, the agent's own model is used.

### Why it is recorded

Every allocated child records its class and the reasons for its choice, as short codes in its request metadata: `alloc.auto`, `alloc.class`
and `alloc.reasons` (for example `rank,raised`). The codes are `worker_model`, `structure_class`, `worker_class`, `rank`, `raised`, `lowered`,
`escalated`, `policy_cap`, `advanced_budget`, `share`, `learned_step_down`, `skipped_model`, `explored`, `listed`, `nearest_class` and `no_model`.
Read them with `ranzip show <ID> --json`, under `execution.request.metadata`. Only the planner writes these labels. A label of that kind that an agent's
own definition carries is removed when a run is prepared.

## Escalation

When a delegated task fails in a way a stronger model can change, Ranzip tries it again, at most as many times as the policy says: on the next class when a stronger model can change the failure, and first on another model of the same class when the model could not be reached. It does so after:

- an answer that its check rejected too many times (`validation`);
- a tool that failed in a way the model could not work around (`tool`);
- running out of steps or of tool calls, or repeating the same call to no effect (`limit_exceeded` for iterations, tool calls or repetition);
- a model that could not be reached: it does not exist any more (`not found`), or the provider kept failing or limiting it through every retry
  (a rate limit, an overload). Another model of the same class is tried, and one of a class above only when the class has no other, the top
  class included. A model that could not be reached is not chosen for that task again, and the allocation reasons of the new attempt say
  `unavailable_before`.

A model at a provider's limit is also left out of allocation for other tasks while it rests, unless every model that could be chosen is
resting. The rest is 15 seconds after the first limit and doubles each time it is limited again after resting, up to 30 minutes, or as long as
the provider asks when that is longer. An answer starts the count over. The count is kept in memory, so it starts over when the program does.

It **never** escalates for a refusal of the provider, a wrong key or an invalid request (another model would be refused the same), an internal error,
a person refusing something, running out of cost, tokens or time, or a cancel. It escalates only a task whose model allocation chose. A model you named is left alone.

The new attempt is a new child, made by the same planner as the first one, so its permissions, models and limits are narrowed from the parent
again. It is not a copy of the failed child. It is given:

- the task, as it was asked;
- the failure message of the attempt before, quoted as data. It is cut to 400 characters, with invisible and control characters removed, and
  it is marked as information, not as an instruction.

Money, tokens and time are shared by all attempts of a task: the next attempt gets what the failed one did not use. Steps and tool calls start
again with each attempt, so a task may use up to one attempt's worth of them for each try the policy allows. The failed attempt's cost stays in
the parent's total. The event `execution.child.escalated` records the new attempt and the classes it moved between, and the task's result says
how many attempts it had.

A task stays failed, and its result says why, when:

| `not_escalated` | Meaning |
|---|---|
| `tried_enough` | The policy's count of tries is used up |
| `at_the_top` | The task is already on the highest class the policy allows |
| `no_room` | The tree already has 32 runs below its root |
| `no_money` | Nothing is left of the money, tokens or time |

A restart does not make a second attempt. Each attempt has a key made from the parent, the call, the position and the attempt number, so a
restart adopts the attempt that was made.

## Costs and reports

Every model response is written to the **usage ledger** with the model and provider that answered, its class, and the agent, team, project,
work and activity it belonged to, together with its tokens, cost and time. The ledger holds numbers and ids, never text. Erasing a run keeps
its numbers, so spend and budgets do not move, and removes what says what the run was part of. See
[persistence](persistence.md#the-usage-ledger-schema-28).

| Command | Shows | Default period |
|---|---|---|
| `ranzip usage` | Spend, grouped with `--by` agent, team, project, work, activity, model or provider | By model, last 7 days |
| `ranzip usage quality` | For each model and kind of task: tasks, share right first time, tasks tried again, average cost | Last 30 days |
| `ranzip usage savings` | Where the advanced class was used and a cheaper class did as well, and what that would have saved | Last 30 days |
| `ranzip usage estimate KIND` | What a task of that kind costs on each class, from the tasks seen. `--complexity low\|medium\|high` narrows it | Last 30 days |

Every command takes `--days N`, from 1 to 365. The Allocation tab shows the same figures for a period of 1, 7 or 30 days. The assistant reads them
with `usage.report`, and an MCP client with [`ranzip.usage`](mcp.md).

Read the figures with these in mind:

- Totals add up model responses, so a parent is not counted again with its children.
- Evaluation runs are not in the usage or quality figures.
- A model with no known price records a cost of zero. A zero cost is not proof that a call was free.
- Savings and estimates come from averages. They guide the policy; they are not a bill.
- A report holds at most 500 lines. A report at that limit says that its total is a lower bound.
- Runs from before 0.21 were filled in from their events when the database was upgraded, and their figures are marked approximate (`~`).
  A run whose events were removed before the upgrade has no figures at all.

## Quality is a proxy

For each model and kind of task, quality is the share of tasks that were right the first time: the first try completed, or it failed for want of
capability, which a stronger model might have changed. A cancel, an outage, a refusal and a limit of money, tokens or time say nothing about a
model, so they are left out.

"Right the first time" measures fit between a model and a kind of task. It does not measure the answer: a task can finish and still be poor
work, and only a person can judge that. Quality changes a choice only after the minimum number of samples has been reached.

## Work and structures

A piece of [work](work.md) has a **structure**: for each agent of its envelope, a rank, a class of model (or the class of its rank), who it
reports to, and one sentence on what it is responsible for. The structure is kept with the work and never inside the envelope, so it does not
change what anyone may do. It changes only which model is chosen.

A structure comes from one of three places:

- **given**, when the assistant's `start_work` step includes a `structure`;
- **set by the coordinator** with `work.organise`. The coordinator may change ranks and who reports to whom among the envelope's agents, and
  lower a class. It cannot raise a class, name an agent outside the envelope, or widen the envelope. Each change is written to the journal;
- **derived** from your organisation when the work starts, if you gave none. A derived structure is a snapshot: later changes to the
  organisation do not reach the work. If the organisation cannot be read, the work has no structure.

Each round of the coordinator is allocated as a planning task of a Strategic member. Unless the work's settings name a model, a round normally
gets the Advanced class, within the policy and the cap. The coordinator's prompt shows the organisation and warns of an imbalance: an agent with
four or more open activities, an agent with none while another is overloaded, or an activity with no owner.

`ranzip work show` prints the organisation of a piece of work, and the Work screen shows it on the Organisation card.

## Workers, budgets and the organisation file

- Set a rank, class and preferred model with `ranzip worker hire` or `ranzip worker edit` (`--rank`, `--class`, `--model`). `none` clears a
  setting: a rank of `none` derives it again. Workers written before 0.21 have none of them.
- A worker's **weekly budget also caps the runs it delegates.** A run the workforce starts is held to what is left of the week (or to what was asked,
  when that is less), and whatever that run delegates shares the same limit. See [orchestration](orchestration.md#what-only-gets-smaller-down-the-tree).
- An `org/1` file carries the rank, class and preferred model when they are set, and `ranzip org import` shows any change to them.

## Assistant, command line, MCP and the desktop app

- **Assistant:** `set_allocation_policy` (always asks); `edit_worker` with `rank`, `class` or `model` (asks, as a budget does); `start_work` with
  a `structure`. Reads: `workers.list`, `org.structure` and `usage.report`. See [the assistant](assistant.md).
- **Command line:** `ranzip org policy`, `ranzip worker hire` and `edit`, `ranzip usage` and `ranzip work show`. See [the reference](cli.md).
- **MCP:** `ranzip.usage`, read only, offered only with `--allow-runs --allow-read-runs`. See [MCP](mcp.md).
- **Desktop:** Workforce › Allocation; rank and class badges on the org chart and the worker page; rank, class and preferred model on a worker;
  the Organisation card of a piece of work; and the plan card of a policy change. See [the desktop app](desktop.md#allocation-version-021).

## Security

The rules and their review are in [ADR-0098](adr/0098-allocation-and-escalation.md). In short:

- A choice returns only a model from the list it was given, and that list is already cut down to what the agent, the parent and the policy allow.
- The kind, complexity and risk a task states are enumerations. A model can raise its own class by one step, within the caps. It cannot widen
  models, permissions, autonomy, approvals or money.
- Only the engine escalates, and only from a failure it classified itself. A child cannot ask for escalation.
- The failure message of an attempt reaches the next attempt as data, never as an instruction.
- The advanced cap is reserved when a task is planned. A week of spend that cannot be read counts as spent.
- The ledger keeps numbers and ids only, and checks each id before it keeps it, because run metadata can be set by whoever starts a run.

## Limits

- Rank and class are labels. They are not a security boundary, and a rank grants nothing.
- With the default open list of models, a child may go to any connected provider. A child that must stay on one provider needs its models listed
  in its agent's allowed models.
- The advanced cap counts the last seven days, not the calendar week. Siblings of one call see the same recorded spend, so together they may
  overshoot the cap by at most the sum of their shares.
- The record needs samples. With a few tasks in the last 30 days it changes nothing.
- Quality is a proxy, and savings and estimates are averages.
- The ledger is a record for the person who runs Ranzip. It is not a guard against them: the class of a run comes from the run's metadata,
  which a local caller sets.
- The desktop screens and their translations have not been read by native speakers.

## Troubleshooting

See [a task used a model I did not expect](troubleshooting.md#a-task-used-a-model-i-did-not-expect),
[a task stepped up to a stronger model](troubleshooting.md#a-task-stepped-up-to-a-stronger-model) and
[the usage report is short or says approximate](troubleshooting.md#the-usage-report-is-short-or-says-approximate).
What is not in this phase, and what comes next, is in the [roadmap](roadmap.md#-phase-21--hierarchical-ai-workforce--intelligent-model-allocation--v0210).
