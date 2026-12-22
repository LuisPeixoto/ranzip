# Workflows

A workflow is a graph of **triggers** and **steps** that runs by itself and stops where a person must decide. It starts an agent or a team, branches on what they said,
waits for an approval, and sends a message. Decisions: [ADR-0033](adr/0033-workflows-are-versioned-graphs-that-create-executions.md) (graphs and versions),
[ADR-0034](adr/0034-the-workflow-host-and-triggers.md) (the host and triggers) and [ADR-0035](adr/0035-people-steps-and-unattended-actions.md) (people and unattended actions).

A workflow adds no new way to run a model. An agent or team step creates an **ordinary run**, with its tree, approvals, cost and events, linked back by the metadata
`workflow_run` and `workflow_step`. The run view shows *From workflow …* with a link.

## The shape

- **Triggers** start it: a schedule, a webhook, an event, another workflow ending, or a person (manual). A workflow has at least one.
- **Steps** do the work. At most 50. An arrow joins one step to the next. The graph goes one way: no loops (use a *loop* step to repeat).
- A step with several inputs waits for the inputs that were not skipped. That is how parallel branches join.
- A **condition** has two arrows, `yes` and `no`. The branch not taken is *skipped*, and the skip passes on until a step has an input that ran.
- Up to 8 steps run at the same time.
- A workflow may have a **budget per run**. Each agent step gets at most what is left of it; steps that start together share it equally, and while a step works its share
  is held, so side by side they cannot spend more than the run's budget. A step whose money is all held waits for what the others leave.
- A workflow may also have a **budget per day, week or month** (in the computer's zone; a week starts on Monday). A new run gets at
  most what is left, and while it works it holds its limit, so runs at the same time cannot spend more than the period allows (give
  runs a limit of their own to let several work at once). A run's cost counts in the period it started. With nothing left, nothing
  starts: a run asked by hand says why, and a trigger leaves one failed run a period that says the same.

| Kind | What it does |
|---|---|
| Schedule | Every N minutes (at least 5), at times on chosen days ("Weekdays 08:00"), or a [cron expression](#cron-expressions), in a time zone (the computer's by default, and it follows the computer when that changes) |
| Webhook | Starts when a request arrives. A *filter* (a condition over the body) ignores requests; *signed* requires `X-Hub-Signature-256` |
| Event | An agent or team run ended well, failed, or either, optionally one agent. Runs that workflows started do not start workflows |
| After workflow | Another workflow finished, failed or ended. A chain is cut at 4, and a workflow never follows itself |
| New ticket | An issue was created in a GitHub or GitLab repository or a Jira project, looked for every few minutes while the app or `ranzip serve` runs ([below](#new-tickets)) |
| Task changes | A task of a project is made, or moves (into one lane or any), by anyone ([below](#tasks)) |
| Manual | `ranzip workflow run`, *Test run*, the list, or *Run as › Workflow* in New task. What you write there arrives as `trigger.payload.prompt` |
| Agent, Team | Ask an agent (a version, a model and a cost limit are optional) or a team through its lead |
| Run a workflow | Runs another workflow's published version and waits for it ([below](#a-workflow-inside-a-workflow)) |
| Condition | A yes/no expression |
| Loop | For each item of a list (at most 8), ask an agent |
| Wait | For a while, or until a time of day in a time zone (the computer's by default). A durable timer |
| Approval | Stops until a person approves. Shows chosen values; a time-out, then *refuse* or *continue*; an optional reminder in Slack |
| Ask a question | Stops until a person answers in words; a default answer and a time-out are optional |
| Make a task | Puts a task on a project's board, with an assignee and a lane ([below](#tasks)) |
| Send message | Slack or Discord |
| HTTP request | `GET`, `POST`, `PUT`, `PATCH` or `DELETE` |
| Pull request | Opens a pull or merge request on GitHub or GitLab, as a draft or not. The repository and the target branch are written in the step; the head branch, title and description may use values |

Not yet: an on-call rotation as the approver.

## A workflow inside a workflow

*Run a workflow* starts the other workflow's **published** version, with `input` as what its trigger receives (its manual trigger
when it has one), and waits. Its steps' outputs arrive as `{{steps.NAME.output.steps.STEP.…}}`, its cost counts in the step, and
the step's cost limit and this run's budget narrow it. The other workflow's own confirmations apply to what it sends. Cancelling
this run cancels it; a test run tests it too, so nothing goes out without asking. A workflow cannot run itself, directly or through
others (checked when publishing), and at most four may start one another. If Ranzip stops in the middle, the step takes up the
run it had started instead of starting a second one.

## Tasks

*Make a task* writes the title and description from `{{…}}` values; the project, assignee and lane are written in the step. The
task's key arrives as `{{steps.NAME.output.result.task}}`. A task that puts an agent or a team to work (that lane is *In progress*)
may cost money, so publishing asks you to confirm it, like an action that runs alone; other tasks are made at once. A test run
asks before making any. The run the task starts is the task's own: its cost counts in the project, not in the workflow, and it is
held to what the workers may do.

*Task changes* starts a run when a task is made or moves, looked at every beat while the app or `ranzip serve` runs, at most 20
changes a trigger at a time. The payload has `task`, `title`, `project`, `event` (`created` or `moved`), `from` and `to`. Turning
a workflow on starts from then: what happened while it was off does not start it. To stop loops, the runs of a task a workflow made
never start *Event* triggers, a workflow does not start on its own tasks, and workflows making each other's tasks are cut at 4.

## Cron expressions

Five fields: minute, hour, day of month, month, day of week. Each is a list of items: `*`, a number or a name (`jan`, `mon`, in any case), a range (`1-5`, `mon-fri`) and a step (`*/15`, `10-50/10`). Sunday is 0 or 7, so `mon-sun` is the whole week.
`0 8 * * 1-5` is 08:00 on weekdays; `*/15 9-17 * * mon-fri` is every quarter of an hour in office hours. When the day of month and the day of week are both given, a day matches if **either** does (`0 0 13 * 5` is every Friday and the 13th); a plain `*`
leaves it to the other. Nothing else is accepted: no seconds, no `L`, `W`, `#` or `?`, no `@daily`; the editor says which part is not understood.

**When the clocks change** (the schedule runs in its own zone): a schedule of fixed times (`30 2 * * *`) fires, for a time the clocks skip, at the first instant after the skip (03:00), and once in an hour that happens twice (the first time). A schedule that repeats
(`0 * * * *`, `*/15 * * * *`) keeps its beat: it does not fire for a skipped minute and fires every time through the repeated hour. *At times on chosen days* moves a skipped time forward to the first hour that exists (02:30 becomes 03:30)
and takes the first of a time that happens twice. A date that never comes (`0 0 30 2 *`, the 30th of February) never fires; the 29th of February is found up to nine years ahead.

## Values and expressions

Steps pass values with `{{path}}`: `{{trigger.payload.issue.title}}`, `{{steps.triage.output.text}}`, `{{run.cost_micros}}`, and inside a loop `{{item}}` and `{{index}}`.
A path that points at nothing is an **error, never an empty string**, so a typo cannot send an empty message. A step can only read steps that run before it, and Ranzip checks
this when you save.

What a step writes as `output`: an agent or team, `text` and `structured`; a loop, `items`; a condition, `value`; an approval, `approved` and `by`; a question, `answer`.

Conditions and webhook filters use a small language: paths, numbers, `"text"`, `true`, `false`, `null`, `== != < <= > >=`, `contains` (text, case-insensitive, or a list),
`and`, `or`, `not` and parentheses. Nothing else: no calls, no assignment. An expression always ends and can only read.

## Versions

A workflow has one **draft** (what the editor changes, saved a moment after each edit) and immutable **published versions**. *Publish vN* makes a new version; the next
trigger uses it, and runs that are going keep the version they started with. A move on the canvas is not a change. Rolling back publishes an old definition again as a new
version. *Versions* shows a diff of the readable outline (one fact per line, positions left out). A draft can be invalid while you work; it says why it was not saved and keeps
your edits.

A **test run** runs the draft, is marked as a test, and **asks before every action**; it sends no reminders either. It does not count in the list.

## People

An approval or a question is a **wait**, not tied to a tool call. It shows exactly what the step chose to show, with a **fingerprint** of it. The answer names that fingerprint, so
it cannot be applied to anything else, and a wait can be answered once. Waits appear in the **Inbox** and in the run view. A time-out follows the step: refuse, or go on
(an approval counts as approved; a question takes its default answer).

An agent step's own tool approvals still rise to its run, as in [orchestration](orchestration.md); the step shows *waiting for a person*. A step that runs a hired worker
is held to the worker's level, *still asks* list and weekly money, and gives it no extra freedom ([workforce](workforce.md#autonomy)).

**Actions ask first by default.** A message or request step makes a wait showing the tool and its arguments, and nothing is sent until a person agrees. A step set to *runs without
asking* (`ask: never`) needs a **confirmation when publishing**: the version records who confirmed, when, and the hash of each step. Editing a confirmed step drops its confirmation. A run checks the confirmation again before it
sends alone: a version whose record lost it asks instead.
A reminder in Slack on an approval counts as unattended too. Resource grants still apply: the message goes only to the channel the step names, a pull request only to the repository it names ([ADR-0055](adr/0055-pull-requests.md)), and a request only to the host in its address. **That host is written in the step** (with its port, if it has one: `https://api.example.com:8443/x` is granted for that port only): `https://api.example.com/{{trigger.payload.id}}` is fine, but `https://{{trigger.payload.host}}/…` is refused when you save or run it, because a payload that could name the host would aim a published step at any machine, this computer's own services and your local network included. An action is also held to what a run's tool calls are held to: its arguments are checked against the tool's schema (a channel that is not an id never reaches Discord), and the policy's refusals (forbidden actions, blocked tools, tools that reach outside this computer where that is not allowed) apply.

If Ranzip stops while an action is running, the action is **not repeated**: it becomes a wait that says it may already have happened and asks what to do.

## The host

Schedules, events, webhooks, timers and runs that were waiting need something awake. That is **the desktop app while it is open**, or **`ranzip serve`** (headless, for a server). Only
one program owns the data folder, so only one host exists.

- A schedule that fires while nothing runs is **skipped and recorded** ("Missed 3 runs while Ranzip was closed"), not replayed: a morning report is not sent at night.
- Webhooks are **off** until you turn them on (Settings › Other apps, or `ranzip serve --webhooks`). They listen on `127.0.0.1:7788` unless you give another address.

### New tickets

A *New ticket* trigger ([ADR-0056](adr/0056-new-ticket-trigger.md)) names the service, the repository or project, how often to
look (5 minutes by default) and optionally a condition such as `title contains "crash"`. The first look only marks where to
start. Each ticket starts the workflow once, with `trigger.payload.title`, `.body`, `.author`, `.labels`, `.number`, `.url`;
that text was written by whoever opened the ticket, so treat it as data. It uses your connection (GitHub's public issues need
none), keeps within the service's rate limits and waits longer after failures.

### Webhooks

`POST /hooks/<workflow>/<secret>`. The secret is made per workflow and kept in the keychain; `ranzip workflow webhook NAME` and the editor show the address, and *make a new one*
replaces it. A wrong secret, an unknown workflow and a workflow that is off all answer the same `404`. A body over 1 MB answers `413`. With *signed*, a request needs a valid
`X-Hub-Signature-256` (HMAC-SHA256 of the body with the signing secret, as GitHub sends) or it answers `401`. The body is JSON (anything else arrives as `{"body": "…"}`) and
reaches steps only through templates: it is data, never an instruction: in an agent's prompt every value a template puts in is wrapped as `<data … untrusted="true">`, so what a payload says cannot pose as the workflow's own words. **A repeated delivery is recognised.** When the sender names each delivery (`X-GitHub-Delivery`, `X-Gitlab-Event-UUID`, `Webhook-Id` or `Idempotency-Key`), an id
that was already received in the last 24 hours answers `200 {"duplicate": true}` and starts nothing, whatever its body; a signature is checked first, so an unsigned
request cannot use up an id. The id is not covered by the signature, so a **signed** request that names its delivery is also remembered by its signature: the same
signed body sent again, with another id or none, is a duplicate for 24 hours (a sender that legitimately repeats a body should put something that changes in it, such as a
time). A sender that sends no id cannot be told apart from a new delivery (a timer may legitimately post the same body again and again), so each one starts a run: a signed
request from such a sender captured on the way can be sent again until the signing secret is replaced. To receive from the internet, put a tunnel or a reverse proxy in front: Ranzip does not open itself to it.

## The command line

```
ranzip workflow list | show NAME | create NAME | edit NAME | import FILE | export NAME [--version N] [-o FILE]
ranzip workflow versions NAME | diff NAME FROM TO | publish NAME [--note TEXT] [--confirm-unattended] | rollback NAME N
ranzip workflow enable NAME | disable NAME | remove NAME --yes [--stop] | templates | add TEMPLATE | webhook NAME [--reset]
ranzip workflow run NAME [--input JSON] [--test] [--trigger STEP]     follows the run; exit 3 when it waits for a person
ranzip workflow runs [NAME] | run-show RUN | cancel RUN | run-delete RUN --yes [--stop] | waits | answer WAIT --approve | --refuse | --text "…"
ranzip serve [--webhooks] [--bind ADDRESS]
```

Managing needs no engine, so it works while the desktop app is open. `run`, `answer` and `cancel` need the engine and so the data folder: close the app, or use the app or
`ranzip serve` for them. A workflow is a file, `<name>.workflow.json` (`"ranzip": "workflow/1"`), strict about unknown keys and written the same way every time. Three starters add
as drafts that are off: `daily-digest`, `incident-triage` and `weekly-report`.

## In the app

*Workflows* in the sidebar. The **list** shows what starts each workflow, its last 14 runs (a bar per run, as tall as it was long: green finished, amber waited for a person, red
failed), its version and state, and an On switch. The **editor** has a palette (click or drag to add), a canvas (drag a step to move it, drag from its bottom dot to another step to join
them, drag the background to pan, Ctrl/⌘ and scroll to zoom, Delete, arrow keys and undo; the steps are also listed as text for screen readers), an inspector per kind, *Versions*,
*Runs*, *Test run* and *Publish*. The **run view** is the same canvas read-only with the state of every step, and an approval, a question or an action card for the step that waits.
The design system's *Workflow run* screen was specified for this phase in `design/` ([what was added](../design/local-additions.md)); [known differences](design-system.md#known-differences) are listed.

## Deleting

A **run** is deleted from the list of a workflow's runs or from its own page (`workflow run-delete RUN --yes`): what it received
and produced, its steps, approvals and answers, and what its agents did are removed. A **workflow** is deleted from its row in the
list or from the editor (`workflow remove NAME --yes`), with its versions, triggers and runs; the question first names the
workflows that run it or start after it. What the runs cost stays, so the budget of a period cannot be won back by deleting, and a
trigger does not start a second run for something it already handled. Nothing goes while a run is still going, unless you let it be
stopped first (`--stop`) ([ADR-0086](adr/0086-deleting-what-a-person-chooses.md#deleting-workflows-and-their-runs)).

## Limits

An `agents.delegate` tree is open-ended; a workflow is fixed on purpose. Equal budget shares per loop item, one definition per name, one host at a time,
and a missed schedule is never replayed.
