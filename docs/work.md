# Work

You give Ranzip a goal. It prepares a place to work, coordinates agents, does the work, follows it to the end and hands you something you can
check. This page is the guide; the decisions behind it are [ADR-0092](adr/0092-work-and-its-rounds.md) (work and its rounds),
[ADR-0093](adr/0093-the-envelope-and-the-policy.md) (the envelope and the policy), [ADR-0094](adr/0094-commands-and-the-isolated-copy.md)
(commands and the copy) and [ADR-0095](adr/0095-looking-things-up-on-the-web.md) (the web).

## Start work

Work starts from a **plan step**. Tell the [assistant](assistant.md) what you want (*make the rate limit count per user, with tests*, or *compare
three queue libraries and recommend one*); it proposes one `start_work` step with the smallest envelope that does it. The step is always sensitive:
approving it **is** approving the envelope, and the card shows the envelope whole. The step may also arrange the agents of the envelope (a
*structure*: each one's rank, class of model and who it reports to); left out, Ranzip derives one from your organisation.

A **new system** starts differently: the assistant interviews you and proposes `design_work`, and the work writes its requirements and screens under
`docs/` first, with no command and a cost limit of its own, until you review them and press **Start**. Read [requirements and screens](requirements-and-screens.md).
Before the review, architects close the API and the data model and split the build into small tasks, which the build then follows and which you
can change while it runs: [architects and the plan](planning.md).

## The envelope

| Part | What it limits |
| --- | --- |
| Money, time, rounds | The most the work may spend. A spent limit stops it and asks you. |
| Agents, agents at once | Which agents it may ask, and how many in one call. |
| May reach | The folders and services its agents may use (the same entries an agent has). |
| Commands | The start of a command line it may run without asking, such as `cargo test`. A shell, an interpreter with inline code and commands that fetch or publish are refused. |
| Web | The hosts it may reach. With none, it has no web at all. |
| Packages | `exec:install:npm` in *May reach* lets its agents add npm packages of the public registry with `exec.install`, without install scripts ([ADR-0100](adr/0100-installing-packages-inside-the-envelope.md)). |
| Disk | The size its copy may grow to. |

**A work is approved once**, with its plan and its envelope, and then it should run without you. The envelope has a **permission mode**, chosen when you approve the work, that decides what happens to a call the envelope does not allow on its own
([ADR-0102](adr/0102-permission-modes-of-a-work.md), [ADR-0103](adr/0103-permissions-without-interruption.md)):

| Mode | What happens to such a call |
| --- | --- |
| `contained` (what a plan the assistant writes gets) | Nobody is asked, ever. Any command runs inside the copy and the operating system's sandbox with the network off; a call the envelope does not allow is refused and the agent is told what it can do instead; what would leave the computer waits in the **outbox** for you ([the end of a work](#the-end-of-a-work)). Where the system cannot confine a command (Windows today) a command asks, as before. |
| `manual` | It waits for you. `work continue --wait` stops with the exact `ranzip approve` line. |
| `automatic` (the default) | The coordinator, the agent at the top, decides: it approves what stays inside the copy of the repository (running a command, reading or changing files), refuses what does not serve the goal (the agent reads why and goes another way), or hands it to you. It can never approve what reaches outside, or what only a person may approve. Its decisions and what they cost are on the record (`work show`, `work report`). |
| `bypass` | Nobody is asked. A call that would wait runs, and every agent of the work may use all the envelope grants, not only its own access. A tool only a person may approve is refused. Use it with a narrow envelope. |

Change the mode with `ranzip work mode <ID> manual|automatic|bypass` (it shows the change and asks you), or with `work extend`. In every mode the grants stay the envelope: nothing goes past its access, hosts, money and time, the copy of the
repository, the operating system's confinement, or `work deliver`, which only you can do. Never allowed, whatever the mode: pushing, opening a pull request, sending a message, deleting, connecting something and fetching dependencies
(`exec.fetch`; adding npm packages is the one network step an envelope can allow). The list of commands is hygiene, not a wall: `cargo test` runs what the project says. An interpreter may be named (`node`) so that it runs the files of the
project, never with code on the command line (`node -e`). To check that a script is well formed without running it, agents have `code.check` ([ADR-0108](adr/0108-loopback-sandbox-and-browser.md)).

A work is not handed over while a critical or high problem stands (open, investigating, or fixed without a command that proves it); each is proved, or left on purpose with the reason (`wont_fix`).

Software is handed over only with a check that passed (the tests, the build), so a software work whose envelope runs no command
(`exec:workspace`) is refused when it is proposed and when it is made: it would do the job and then wait for ever. A change that runs no
check, such as a word in a README, is proposed as kind `other`.

The agents a work delegates to each get at least 120 steps, whatever the coordinator has left; their money share, the time, the tool calls and the 32 sub-runs of the work still bound them. Each waits for one model call as long as the work does (3 minutes), unless its definition gives its own `model_timeout_ms`.

## Proof and review

A work built from approved requirements is handed over only when every acceptance criterion has a proof that held on the tree being handed over, every
approved screen was found in the built system, and an agent that wrote none of the work approved it ([verified quality](verification.md)).

## Permissions without interruption

Approving the plan is the only approval a contained work needs. What follows is checked or decided by Ranzip, and recorded.

- **A ceiling you set once.** The most money, time, rounds, agents and disk a work may ask for, the access families, the hosts it may read from, the kinds of action that may wait in the outbox and whether dependencies may be fetched. The first
  plan that starts a work proposes one and approving the plan saves it; after that only you change it (Settings › Permissions, or `ranzip allowance show|set` at a terminal). A plan past it is refused before anyone is asked.
- **Each agent gets what it needs.** The envelope may carry a **crew**: for each agent the access it gets, inside the envelope's own access. The assistant writes it when it builds the plan.
- **Agents above answer requests from below.** An agent that lacks an access calls `access.request`; the nearest agent above that holds it gives it, at once, by rule, and it is on the record (`work show`: judgements `superior`, and the approval
  `decided_by: agent:<name>@<run>`). Nobody approves their own request, nobody grants what they do not hold, and nothing outside the envelope or the copy, no send and no `exec:fetch` is ever granted. A request nobody can answer is refused with what
  to do instead.
- **Every refusal says what the agent can do instead**, and who refused: a person, the coordinator or an agent above.
- **The coordinator sets the limits of a task.** A task of `agents.delegate` may carry `limits` (`steps`, `tool_calls`) inside a work, never more than the delegating run has left.
- **Everything is checked before the start.** The ceiling, the coordinator's model, the programs the project needs, the size of the repository, the tools the outbox names and the remotes a push goes to. What is missing is said in one list; a
  blocking item stops the work from being made. A warning (a system that cannot confine commands) goes to the journal.

## The end of a work

A contained work never sends anything. What the agents asked to **push, publish, post or send** waits in the **outbox**, stored exactly as asked and bound to the hash of that call; the agent is told it is queued and goes on.
When the work is finished you see one screen (the **Review** section of the Work screen; `work show`, `work diff` and `work outbox list` in a terminal): what changed, the problems, what agents above decided, and what waits. One confirmation
(**Deliver**) adds the branch to your repository and sends the items you chose, each once. Only you do it: no agent, coordinator, mode or MCP client can. An item found *being sent* after a crash, or whose send failed in any way after the call was made (a timeout, a lost connection, an error the tool reports), may have gone out; it is never sent again by itself, you say whether
it did. `work undo` (or **Undo delivery** in the app) takes the branch back out of your repository, only while it is still what was delivered and you are not on it.

```text
ranzip work outbox list <ID>                       # what waits, with what each would do
ranzip work outbox send <ID> --item 3fa9c1 …       # or --all; asks per item, at a terminal
ranzip work outbox discard <ID> --item 3fa9c1
ranzip work outbox doubt <ID> 3fa9c1 [--sent]      # an item that may or may not have gone out
ranzip work undo <ID>
```

What can wait is what the envelope names in `outbox` (`git-push:origin/feat/*`, `repo:github:owner/repo:write`, `chat:slack:#releases:write`, `http:hooks.example.com`, `mcp:server`, `jira:KEY:write`, `db:NAME:write`) and the ceiling admits.
A call the outbox does not name is refused; a call whose arguments hold a secret is refused, never kept. A push needs its branch in your repository first, so Deliver adds the branch, then sends.

### What a work hands over

Your repository gets the files that were reviewed and their history, not what the team went through to get there ([ADR-0114](adr/0114-what-a-work-hands-over.md)):

- A system that is started to be tried (`app.start`, a proof with a page or a screen) runs in a throwaway copy of the files.
- A hand-over and a delivery are refused while the work holds a file that running the system wrote, a database, or a data file with an account and its password, a password hash or sessions. The **Review** lists them, and so does `work proofs`; you accept one that is meant to be delivered with its **Accept** button or `work proofs <ID> --accept <path>`. An agent cannot.
- The delivered branch has the same commits, but data files appear only as reviewed and a file that did not reach the end appears in none of them.

This goes by the form of the data, so read the branch before you merge it: an account written into code, or a password in a plain text file, is not recognised.

## What happens

1. For a repository, Ranzip makes **a copy** (a clone, on a branch of its own, from the last commit; your uncommitted changes are not in it) and never touches your folder.
2. A **coordinator** works in **rounds**: it splits the goal into activities, asks the agents of the envelope (in parallel when the parts are independent), has one review another's
   work, runs commands in the sandbox with the network off, and hands over. After each round the copy is committed as a checkpoint.
   A file named like the temporary file of a write (`.<name>.ranzip-<16 hex digits>.tmp`), which a write interrupted by the app
   closing leaves behind, is never committed; one committed earlier leaves the branch with the next checkpoint. It stays on disk.
3. A **question** ends the round and waits for you. A **failure** is tried again after a pause with the reason; three failed rounds, or two that change nothing, ask you.
4. **Software is handed over with proof**: a command that ran and exited 0, read by Ranzip from what ran, plus the diff worked out from the copy.
5. You see a **branch** and a diff in the **Review**. **Deliver** adds the branch to your repository as a new branch (nothing is merged; after a later change to the work, it moves that branch forward, only while it is still what was delivered and is not checked out), and sends only the items of the outbox that you ticked; then merge the branch yourself. **Undo delivery** removes the branch again while it is still what was delivered.

## Who does the work

A piece of work has an **organisation**: the agents of its envelope, each with a rank, the class of model it works with, who it reports to and
what it is responsible for. The coordinator reads it in its instructions, and may rearrange it among the envelope's agents: change ranks and who
reports to whom, and lower a class. It cannot raise a class, add an agent from outside the envelope, or widen the envelope.

Each round's model is chosen by the policy as a planning task. Unless the work's settings name a model, a round normally uses the Advanced class,
within the policy and any cap. Models for the agents' own tasks are chosen the same way. The rules, and why each choice is recorded, are in
[allocation](allocation.md#work-and-structures).

## Follow it

- **Work screen** (sidebar, under Assistant): the list, and for one piece of work the goal, money, time and rounds used, activities, rounds, journal, what it made and the envelope.
  The **Organisation** card shows each agent's rank, class (or that it follows its rank), responsibility and activities, and the last four changes to the arrangement.
  Questions and a spent envelope appear in the **Inbox** and on the bell; the **assistant** shows a work card under the conversation that started it.
- **Command line:** `ranzip work list|show|continue [--wait]|pause|stop|extend|answer|diff|deliver|discard` ([the reference](cli.md#ranzip-work)).
  `ranzip work show` prints the organisation as well.
  `answer`, `extend`, `deliver` and `discard` need you at a terminal and have no `--yes`.
- **MCP:** `ranzip.works` reads, `ranzip.work_control` continues or stops, `ranzip.answer_work` passes on your answer after asking you. Starting work and widening an envelope are never offered ([MCP](mcp.md)).
- **Settings › Web search** connects Brave Search or Tavily, with the key in the keychain, so that work can look things up.

## Pause, stop, continue, widen, discard

*Pause* ends the round that is going and keeps the work; *Stop* ends it (the copy is kept); *Continue* starts the next round from the record, so the work goes on from where it stopped,
also after you closed the app. *Widen the envelope* shows each limit before and after and counts from the next round; a limit cannot go below what was used. *Delete the copy* removes the
copy and what builds made there and keeps the record.

**No model for the next round.** A round is not opened, and so not spent, when there is no model for it: none named with `--model`, no default
set, and no earlier round whose model still resolves. What you said (an answer, a wider envelope) is kept, the work says why, and **Continue**
starts the round once a model is there. With no `--model` and no default, a round uses the model of the round before.

**A program that ends in the middle of a round.** The round is not lost. The app takes it up when it opens, and on the command line
`ranzip work continue <ID> --wait` or `ranzip serve` does. The commands that start a round (`answer`, `start`, `revise`, `extend`) do not wait
for it, and say so. In a `contained` work, a command or edit that was running when the program stopped is not asked about: the agent is told
it is not known whether it finished, and decides. What reaches outside the computer is always asked.

## Lessons

A round may propose a **lesson** (a command that works, a decision). It waits in **Memory** for your say and is used nowhere until you approve it; approved lessons are offered to later work on the
same repository, with their age.

## What a round remembers

A round starts from the record: the goal, the last three rounds told in full (up to 4,000 characters each), the older ones in short, the activities, the answers, the problems and the lessons.
The shared notebook (`scratch.write`) lasts one round. What later rounds must know (the architecture, the decisions and why, the plan, how to run and test) is kept in the repository, in `docs/`,
where the coordinator is told to write it, so it is reviewed with the code.

## Problems

The coordinator keeps the problems the work finds with `work.problem`: each has a number, a severity (critical, high, medium, low), an owner, a status (open, investigating,
fixed, verified, wont_fix), a cause, a fix and a retest. A problem is **verified** only by a command of the round that ran after the fix and exited 0; Ranzip reads that from its own record, so saying
so is not enough ([ADR-0101](adr/0101-problems-with-a-life.md)). `ranzip work show` lists them, and so do the assistant and MCP.

## The calls

`ranzip work calls <ID>` lists what the work asked of models and what came back, from the events of every run of every round: each answer (the model and provider that answered, tokens, cost, how it ended),
each retry with the reason the provider gave, and each run that ended in a failure. The ledger counts what was spent; this is the history, so a call that failed and cost nothing is there too.

`ranzip work problem <ID> "<text>" --severity high` reports a problem found from outside the work, for example by running what it made in a real browser. It starts **open** and the next round is told about it with the others,
so a work that ended is not finished while it is open. It is taken to `fixed` and `verified` the usual way, with a retest that the platform reads from the record. Reporting does not widen anything the work may do, so it needs no terminal;
going on with the work is `work continue`.

The team works on a problem reported from outside, but cannot mark it `wont_fix` or call a critical or high one less serious: it fixes it and proves the fix, or asks you. To leave it as it is, say so yourself: `ranzip work problem <ID> "<reason>" --set-aside <N>`, at a terminal. In the app, **Review › Problems found** has **Leave as it is** on each open problem; it asks for the reason.

A problem you set aside shows who did and why, and the team can neither reopen it nor rewrite either. Only the window and a terminal can set one aside: no tool and no MCP server does.

## The report

`ranzip work report <ID>` writes the story of a piece of work as Markdown (`--out FILE` keeps it): the goal and how it was to be tested, who did what and with which model, the rounds, the problems
and how each one ended, the commands that proved it, what it cost by agent, model and provider, what had to be tried again, and the journal. It is made only from records (the work, the ledger, the
runs); a number in it is one Ranzip counted, not one a model said. Costs a provider does not price (a free model) show as zero.

## Limits

- On Windows the sandbox cannot limit files or the network, so a command there always asks you.
- A copy starts from the last commit.
- The proof says a command exited 0, not that it covers every criterion: read the diff.
- The network is on only for `exec.fetch` and `exec.install`, all or nothing, and what the project's files and caches say decides some of what it runs.
- A round may use a lot of disk before it is stopped; the envelope's disk limit is checked while a round runs and between rounds.
- Retention does not know which work a run belongs to; a work whose run was deleted is marked failed, not stuck.
- Translations of the new screens have not been read by native speakers.
- A work in design writes only under `docs/` and runs nothing; `work.deliver` is offered only once it is building.
- The figures that say how well a model does are a proxy: see [allocation](allocation.md#quality-is-a-proxy).

## Troubleshooting

See [troubleshooting](troubleshooting.md#work-does-not-start-or-stops).
