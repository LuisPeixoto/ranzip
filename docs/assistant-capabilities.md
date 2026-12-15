# What the assistant can do

This page is written from the assistant's catalogue in `crates/ranzip-assistant/src/catalogue.rs`, and a test fails when it is out of date. Do not edit it by hand: run `UPDATE_CAPABILITIES=1 cargo test -p ranzip-assistant`.

- A plan has 1 to 60 steps, applied in order.
- List up to 40 things that exist and are used again in `reused`.
- List up to 20 things that were asked for and cannot be done in `not_possible`.
- The assistant changes nothing itself: it proposes, you approve, and Ranzip applies exactly that.

## The platform

What Ranzip can do and what is in it now.

| Read tool | Returns |
| --- | --- |
| `platform.describe` | This catalogue, and how many of each thing there are. |

- Read before planning: reuse what exists instead of making it again.

## Agents

Reusable AI workers with instructions, a model, tools, access, a permission level and versions.

| Read tool | Returns |
| --- | --- |
| `agents.list` | The agents: slug, name, description, level and whether it is archived. |
| `agents.get` | One agent: instructions, model, tools, access, level and skills. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `create_agent` | Makes a new agent. | When its access writes or reaches outside Ranzip, its tools can change or reach things, its level is above Careful, or a workflow that is on already names it |
| `agent_from_template` | Makes an agent from a ready-made one, with its skills. | When what the template brings widens access or raises the level, or a workflow that is on already names it |
| `update_agent` | Changes an agent. What is left out stays; lists replace the whole list. | When it adds access or tools, raises the level, rewrites the instructions of an agent that acts without asking (itself or through its team), or changes the instructions or model of one that a workflow that is on runs |
| `archive_agent` | Hides an agent and keeps its history. | Always |
| `delete_agent` | Deletes an archived agent for good. | Always |

- A slug is lowercase letters, digits and dashes, and cannot be reused while the agent exists.

## Teams

A lead agent and the members it may ask to do part of the work.

| Read tool | Returns |
| --- | --- |
| `teams.list` | The teams: slug, name, lead and members. |
| `teams.get` | One team with its members. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `create_team` | Makes a team from agents that exist or that earlier steps make. | When a workflow that is on already names it |
| `update_team` | Changes a team. The list of members replaces the whole list. | When it changes the lead or adds a member |
| `delete_team` | Deletes a team. Its agents stay. | Always |

- Members never get more than their own access, whatever the lead asks.

## Workflows

Triggers (by hand, a schedule, a webhook, an event) and steps with agents, teams, conditions and people.

| Read tool | Returns |
| --- | --- |
| `workflows.list` | The workflows: slug, name, whether it is on, its published version and triggers. |
| `workflows.get` | One workflow's draft and published definition. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `create_workflow` | Makes a workflow as a draft. | No |
| `workflow_from_template` | Makes a draft from a ready-made workflow. | No |
| `update_workflow` | Replaces a workflow's draft. What runs does not change until it is published. | No |
| `publish_workflow` | Publishes the draft as the next version. | When the workflow is on or another that is on runs it, or the version has steps that act without asking |
| `enable_workflow` | Turns a workflow's triggers on or off. | When it turns them on, because the workflow then runs with nobody watching |
| `delete_workflow` | Deletes a workflow. | Always |

- A new workflow does nothing on its own until it is published and turned on.

## Projects

Work grouped under a key, with a manager that plans and a board of tasks.

| Read tool | Returns |
| --- | --- |
| `projects.list` | The projects: key, name, manager, dates and progress. |
| `projects.board` | One project's board: lanes and the tasks in each. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `create_project` | Makes a project. Its key starts the keys of its tasks and is never reused. | When its manager plans on a schedule |
| `update_project` | Changes a project. What is left out stays. | When it changes the manager |

- A key is 2 to 5 capital letters or digits and starts with a letter.

## Tasks

Tasks of a project, for you, an agent or a team, with priority, dates and what they wait for.

| Read tool | Returns |
| --- | --- |
| `projects.task` | One task with its description, runs, deliverables and history. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `create_task` | Makes a task in the Backlog. | When it starts a workflow that watches the project |
| `update_task` | Changes a task: title, description, priority, who has it, dates and what it waits for. | When it gives a task in progress to an agent or a team, or lets a waiting run start |
| `move_task` | Moves a task to another state. | When it moves to In progress, which starts the run of an agent or a team, lets a waiting run start, or starts a workflow that watches the project |
| `comment_task` | Leaves a note on a task. | No |
| `delete_task` | Deletes a task. | Always |

- A task an earlier step creates is named {"step": N}, counted from 0.

## Workforce

Agents and teams hired as workers, with a role, a department, a manager, autonomy and a weekly budget; how much responsibility each carries and the class of model it works with; and how models are chosen for delegated work.

| Read tool | Returns |
| --- | --- |
| `workers.list` | The workers, departments, autonomy, budgets, ranks, classes and what each spent this week. |
| `org.structure` | Each worker's rank and class as they stand (and whether somebody set them), who reports to whom, and the policy that chooses models. |
| `usage.report` | What the ledger says: spend by agent, team, project, work, activity, model or provider; how each model did on each kind of work; where a cheaper class did as well; and what a kind of task costs. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `hire_worker` | Makes an agent or a team a worker of the organisation. | When its autonomy is above Ask or it is given a weekly budget, or a team gets more freedom or money than its lead had |
| `edit_worker` | Changes a worker. What is left out stays. | When autonomy above Ask grows, the budget grows, fewer calls always ask, or it is given a rank, a class or a model of its own |
| `set_allocation_policy` | Changes how models are chosen for delegated work: the models of each class, the most capable class, the weekly cap for the advanced models, and whether a task that fails is tried again on a stronger class. What is left out stays. | Always |

- Use a department that workers.list shows.

## Integrations and providers

MCP servers, connections to services and model providers.

| Read tool | Returns |
| --- | --- |
| `integrations.list` | MCP servers with their state and tools, and connections with their state. |
| `providers.list` | Model providers and which models can be used. No keys. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `add_server` | Adds an MCP server from the catalogue. Its tools wait for the person to review them. | Always |
| `needs_you` | Something only the person can do, such as signing in or giving a key. Nothing is applied. | No |

- Never put a password, key or token in a plan. Ask for it with needs_you.

## Memory and knowledge

Facts and preferences a person approved, and folders of documents that can be searched.

| Read tool | Returns |
| --- | --- |
| `memory.search` | Memories that match. |
| `knowledge.search` | Passages of documents that match, with where they come from. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `remember` | Remembers a fact or a preference once the person approves the plan. | No |

- Remember only what the person said or confirmed.

## Runs

Every execution of an agent, a team or a workflow, with its events, cost and result.

| Read tool | Returns |
| --- | --- |
| `runs.active` | What is running or waiting now, and who is working. |
| `runs.get` | One run: state, result or why it failed, cost and what it waits for. |
| `runs.tree` | A run and everything it started. |
| `inbox.list` | What waits for the person: approvals, questions and reviews. |
| `report` | What was done in a period: runs, tasks, failures and cost. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `run_agent` | Gives an agent a task to do now. | Always |
| `run_team` | Gives a team a task to do now. | Always |
| `run_workflow` | Runs a published workflow now. | Always |

- A run spends, so it always asks.

## Work

A goal done in rounds by a coordinator and the agents of an envelope, in a copy of a repository: it plans, delegates, reviews and hands over a branch with proof that was read from the runs.

| Read tool | Returns |
| --- | --- |
| `works.list` | The pieces of work of this conversation, or all of them, with state and what they spent. |
| `works.get` | One piece of work: goal, envelope, what is left of it, rounds, activities, questions and what it handed over. |

| Operation | What it does | Asks you again |
| --- | --- | --- |
| `start_work` | Starts a piece of work. Approving the plan is approving its envelope, and for a `contained` work that is the only approval: nothing asks again when it starts. The envelope is: the money, time, rounds, agents, access and commands it may use without asking, and `permissions`: what happens to a call outside it (`contained`, the default of a plan: any command runs inside the copy and the sandbox, what leaves the computer waits in the outbox and nobody is asked; `manual`: a person decides every one; `automatic`: the coordinator at the top decides and hands a person only what it must; `bypass`: nobody is asked, every agent may use all the envelope grants). `crew` sets what each agent may reach (`{"coder":["read:*","write:src/*"]}`), only inside the envelope's own access; `outbox` names what may wait for the person to release it (`git-push:origin/feature`, `chat:slack:#releases:write`, `http:hooks.example.com`). It may also arrange the agents (`structure`: rank, class and who reports to whom for agents of the envelope); left out, it is derived from the organisation. | When its `permissions` is not `contained` |
| `design_work` | Starts a new system the way Ranzip requires: the requirements-analyst writes docs/requirements.md (numbered requirements, each with numbered acceptance criteria), the ux-designer draws the screens as linked HTML pages in docs/screens/ with an index from each requirement to its screens, the coordinator writes docs/plan.md, and architects (only a chief-architect for a small system; product, data, backend, frontend and security architects too, as its size calls for) close the API and the data model and break the build into small tasks, each with an owner, what it waits for and how to know it is done. The person reviews who does what, what it costs, what each may reach and what was assumed. Until the person presses Start on the review screen nothing runs, nothing is written outside docs/, and the work is held to the design limit of the settings; then the build runs on `envelope`. Approving the plan is confirming the summary in `brief`: what the system is, its users, their roles, its data, its rules, what is out of scope, and whether people use it through screens (`interface`; without screens that stage is skipped). For a system with screens, add `exec:browser` to the build's `access` (with `permissions` `contained`): the team then runs the system inside the sandbox and uses it in a browser that reaches nothing else, and the criteria and screens are proved before anything is handed over. A software system always has a reviewer: name two agents (one builds, another reviews) and add `review:code` to the access, with a `crew` that gives the builder the write and exec access and the reviewer only `read:*` and `review:code`; the reviewer reads the diff the platform prepares and the hand-over waits for its approval of the tree. Every list must have something: until it does, the interview is not over. `new_repository` makes `repository` a new, empty repository (the folder must not exist yet, or be empty). `sources` names files the person attached in this conversation; they are put in docs/sources/. The agents of the design and the architects, and any ready-made agent the build's envelope names (software-engineer, code-reviewer, qa-engineer …), are installed when the person does not have them; name the build's in `envelope.agents` without an agent_from_template step. `project` names a project whose board shows the tasks once the build starts; without it, one is made for the work. | No |
| `revise_work` | Asks for a change to the requirements, screens or plan of a work that is in its requirements, screens or review, in the person's words. The team changes the documents under the design limit and the person reviews them again; nothing is built. With `plan` true the change is only to how it is built (tasks, API, data), and only the architects plan it again. `envelope`, when given, replaces the envelope proposed for the build; only the person's Start approves it. | No |
| `replan_work` | Asks for a change to a work whose build has started, in the person's words. The architects plan it without running anything, only the tasks it touches wait, the others go on, and the person approves what changes before it is built. | No |
| `continue_work` | Goes on with a piece of work that was paused, stopped or ended, from where it stopped, inside the envelope it has. | No |
| `extend_work` | Gives a piece of work a wider envelope. It applies from the next round. | Always |
| `stop_work` | Stops a piece of work. What it did stays in its copy, to be read or continued. | No |

- Work is done in a copy of the repository, never in the person's folder. It ends in a branch to review; pushing, opening a pull request, messages, deleting, connecting and fetching dependencies always ask a person.
- Only the person answers a question the work asks, widens its envelope, or takes the branch: no step does it.
- Name only agents that exist, and give the envelope the least it needs: a command that runs code the work wrote is not one to list unless the person wants it.
- A new system (a folder that does not exist or has nothing committed, or a person asking for an application, a site or a tool to be made) begins with design_work after an interview, never with start_work. start_work on such a folder is refused unless `skip_design` is set because the person said it is a small change.
- Only the person starts the build of a design_work, with Start on its review screen: no plan step does it.

## Plans

The plans proposed here and how far each got.

| Read tool | Returns |
| --- | --- |
| `plans.list` | Plans of this conversation or all open ones, with their state. |
| `plans.get` | One plan: each step, its state, what it made or why it failed. |

- Only the person approves a plan. Proposing a new plan in a conversation replaces the open one there.

## Not possible yet

- Inviting people, giving them roles or sharing work with them.
- Daily budgets, and previewing which model a task would be given before it runs.
- A marketplace to publish or install agents and workflows from others.
- Changing the program's settings from a plan: send the person to Settings with needs_you.
- Creating or editing a connection that needs a password or a key: send the person to Integrations with needs_you.
- Reviewing the tools of an MCP server: only the person does that.
- Deleting projects, and editing skills or evaluations, from a plan.
