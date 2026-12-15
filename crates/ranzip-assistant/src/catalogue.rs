//! What the assistant knows about Ranzip: every operation a plan may hold, every tool it reads with, the limits and what is
//! not possible yet. `platform.describe` returns it to the model and `docs/assistant-capabilities.md` is written from it, so
//! a new capability is described here or a test fails (ADR-0091).

use ranzip_core::plan::{MAX_NOT_POSSIBLE, MAX_PLAN_STEPS, MAX_REUSED};
use serde_json::{Value, json};

/// One operation a plan may hold.
#[derive(Clone, Copy, Debug)]
pub struct OperationInfo {
    /// Its name in a plan.
    pub op: &'static str,
    /// What it does.
    pub what: &'static str,
    /// When it asks the person again while the plan is applied; empty when the plan's approval covers it.
    pub asks_when: &'static str,
    /// A step as the model writes it.
    pub example: &'static str,
}

/// An area of the platform.
#[derive(Clone, Copy, Debug)]
pub struct Capability {
    /// Its short name.
    pub id: &'static str,
    /// Its name for people.
    pub title: &'static str,
    /// What it is.
    pub what: &'static str,
    /// The tools that read it, with what each returns.
    pub read_tools: &'static [(&'static str, &'static str)],
    /// What a plan may do in it.
    pub operations: &'static [OperationInfo],
    /// Rules the model should know before planning.
    pub limits: &'static [&'static str],
}

const ALWAYS: &str = "always";

const fn op(op: &'static str, what: &'static str, asks_when: &'static str, example: &'static str) -> OperationInfo {
    OperationInfo { op, what, asks_when, example }
}

/// The platform, area by area.
pub const CAPABILITIES: &[Capability] = &[
    Capability {
        id: "platform",
        title: "The platform",
        what: "What Ranzip can do and what is in it now.",
        read_tools: &[("platform.describe", "This catalogue, and how many of each thing there are.")],
        operations: &[],
        limits: &["Read before planning: reuse what exists instead of making it again."],
    },
    Capability {
        id: "agents",
        title: "Agents",
        what: "Reusable AI workers with instructions, a model, tools, access, a permission level and versions.",
        read_tools: &[
            ("agents.list", "The agents: slug, name, description, level and whether it is archived."),
            ("agents.get", "One agent: instructions, model, tools, access, level and skills."),
        ],
        operations: &[
            op(
                "create_agent",
                "Makes a new agent.",
                "its access writes or reaches outside Ranzip, its tools can change or reach things, its level is above Careful, or a workflow that is on already names it",
                r#"{"op":"create_agent","slug":"security-reviewer","name":"Security reviewer","description":"Looks for security problems in changes.","instructions":"Review each change for security problems. Name the file and line of each.","tools":["knowledge.search"],"access":["repo:acme/web"],"level":"careful"}"#,
            ),
            op(
                "agent_from_template",
                "Makes an agent from a ready-made one, with its skills.",
                "what the template brings widens access or raises the level, or a workflow that is on already names it",
                r#"{"op":"agent_from_template","template":"code-reviewer","slug":"web-reviewer"}"#,
            ),
            op(
                "update_agent",
                "Changes an agent. What is left out stays; lists replace the whole list.",
                "it adds access or tools, raises the level, rewrites the instructions of an agent that acts without asking (itself or through its team), or changes the instructions or model of one that a workflow that is on runs",
                r#"{"op":"update_agent","agent":"code-reviewer","instructions":"Also look for secrets committed by mistake."}"#,
            ),
            op(
                "archive_agent",
                "Hides an agent and keeps its history.",
                ALWAYS,
                r#"{"op":"archive_agent","agent":"old-helper"}"#,
            ),
            op(
                "delete_agent",
                "Deletes an archived agent for good.",
                ALWAYS,
                r#"{"op":"delete_agent","agent":"old-helper"}"#,
            ),
        ],
        limits: &["A slug is lowercase letters, digits and dashes, and cannot be reused while the agent exists."],
    },
    Capability {
        id: "teams",
        title: "Teams",
        what: "A lead agent and the members it may ask to do part of the work.",
        read_tools: &[
            ("teams.list", "The teams: slug, name, lead and members."),
            ("teams.get", "One team with its members."),
        ],
        operations: &[
            op(
                "create_team",
                "Makes a team from agents that exist or that earlier steps make.",
                "a workflow that is on already names it",
                r#"{"op":"create_team","slug":"web-team","name":"Web team","lead":"product-manager","members":["software-engineer","code-reviewer"]}"#,
            ),
            op(
                "update_team",
                "Changes a team. The list of members replaces the whole list.",
                "it changes the lead or adds a member",
                r#"{"op":"update_team","team":"web-team","members":["software-engineer","code-reviewer","qa-engineer"]}"#,
            ),
            op("delete_team", "Deletes a team. Its agents stay.", ALWAYS, r#"{"op":"delete_team","team":"old-team"}"#),
        ],
        limits: &["Members never get more than their own access, whatever the lead asks."],
    },
    Capability {
        id: "workflows",
        title: "Workflows",
        what: "Triggers (by hand, a schedule, a webhook, an event) and steps with agents, teams, conditions and people.",
        read_tools: &[
            ("workflows.list", "The workflows: slug, name, whether it is on, its published version and triggers."),
            ("workflows.get", "One workflow's draft and published definition."),
        ],
        operations: &[
            op(
                "create_workflow",
                "Makes a workflow as a draft.",
                "",
                r#"{"op":"create_workflow","slug":"morning-check","spec":{"name":"Morning check","steps":[{"id":"morning","title":"Every morning","kind":{"type":"schedule","when":{"type":"daily","times":["08:00"]}}},{"id":"look","title":"Look at yesterday","kind":{"type":"agent","agent":"researcher","prompt":"Write five bullets about what changed yesterday."}}],"edges":[{"from":"morning","to":"look"}]}}"#,
            ),
            op(
                "workflow_from_template",
                "Makes a draft from a ready-made workflow.",
                "",
                r#"{"op":"workflow_from_template","template":"daily-digest"}"#,
            ),
            op(
                "update_workflow",
                "Replaces a workflow's draft. What runs does not change until it is published.",
                "",
                r#"{"op":"update_workflow","workflow":"morning-check","spec":{"name":"Morning check","steps":[{"id":"start","title":"By hand","kind":{"type":"manual"}},{"id":"look","title":"Look at yesterday","kind":{"type":"agent","agent":"researcher","prompt":"Write three bullets about what changed yesterday."}}],"edges":[{"from":"start","to":"look"}]}}"#,
            ),
            op(
                "publish_workflow",
                "Publishes the draft as the next version.",
                "the workflow is on or another that is on runs it, or the version has steps that act without asking",
                r#"{"op":"publish_workflow","workflow":"morning-check","note":"First version"}"#,
            ),
            op(
                "enable_workflow",
                "Turns a workflow's triggers on or off.",
                "it turns them on, because the workflow then runs with nobody watching",
                r#"{"op":"enable_workflow","workflow":"morning-check","enabled":true}"#,
            ),
            op("delete_workflow", "Deletes a workflow.", ALWAYS, r#"{"op":"delete_workflow","workflow":"old-flow"}"#),
        ],
        limits: &["A new workflow does nothing on its own until it is published and turned on."],
    },
    Capability {
        id: "projects",
        title: "Projects",
        what: "Work grouped under a key, with a manager that plans and a board of tasks.",
        read_tools: &[
            ("projects.list", "The projects: key, name, manager, dates and progress."),
            ("projects.board", "One project's board: lanes and the tasks in each."),
        ],
        operations: &[
            op(
                "create_project",
                "Makes a project. Its key starts the keys of its tasks and is never reused.",
                "its manager plans on a schedule",
                r#"{"op":"create_project","key":"SAAS","name":"SaaS launch","manager":"product-manager","due":"2027-03-01"}"#,
            ),
            op(
                "update_project",
                "Changes a project. What is left out stays.",
                "it changes the manager",
                r#"{"op":"update_project","project":"SAAS","description":"Ship the first paid plan."}"#,
            ),
        ],
        limits: &["A key is 2 to 5 capital letters or digits and starts with a letter."],
    },
    Capability {
        id: "tasks",
        title: "Tasks",
        what: "Tasks of a project, for you, an agent or a team, with priority, dates and what they wait for.",
        read_tools: &[("projects.task", "One task with its description, runs, deliverables and history.")],
        operations: &[
            op(
                "create_task",
                "Makes a task in the Backlog.",
                "it starts a workflow that watches the project",
                r#"{"op":"create_task","project":"SAAS","title":"Design the sign-up page","priority":"high","assignee":{"type":"agent","slug":"software-engineer"}}"#,
            ),
            op(
                "update_task",
                "Changes a task: title, description, priority, who has it, dates and what it waits for.",
                "it gives a task in progress to an agent or a team, or lets a waiting run start",
                r#"{"op":"update_task","task":"SAAS-2","priority":"urgent","depends_on":["SAAS-1"]}"#,
            ),
            op(
                "move_task",
                "Moves a task to another state.",
                "it moves to In progress, which starts the run of an agent or a team, lets a waiting run start, or starts a workflow that watches the project",
                r#"{"op":"move_task","task":"SAAS-1","state":"in_progress"}"#,
            ),
            op(
                "comment_task",
                "Leaves a note on a task.",
                "",
                r#"{"op":"comment_task","task":"SAAS-1","text":"Start with the empty state."}"#,
            ),
            op("delete_task", "Deletes a task.", ALWAYS, r#"{"op":"delete_task","task":"SAAS-9"}"#),
        ],
        limits: &["A task an earlier step creates is named {\"step\": N}, counted from 0."],
    },
    Capability {
        id: "workforce",
        title: "Workforce",
        what: "Agents and teams hired as workers, with a role, a department, a manager, autonomy and a weekly budget; how much responsibility each carries and the class of model it works with; and how models are chosen for delegated work.",
        read_tools: &[
            (
                "workers.list",
                "The workers, departments, autonomy, budgets, ranks, classes and what each spent this week.",
            ),
            (
                "org.structure",
                "Each worker's rank and class as they stand (and whether somebody set them), who reports to whom, and the policy that chooses models.",
            ),
            (
                "usage.report",
                "What the ledger says: spend by agent, team, project, work, activity, model or provider; how each model did on each kind of work; where a cheaper class did as well; and what a kind of task costs.",
            ),
        ],
        operations: &[
            op(
                "hire_worker",
                "Makes an agent or a team a worker of the organisation.",
                "its autonomy is above Ask or it is given a weekly budget, or a team gets more freedom or money than its lead had",
                r#"{"op":"hire_worker","agent":"code-reviewer","role":"Reviewer","department":"engineering","autonomy":"ask"}"#,
            ),
            op(
                "edit_worker",
                "Changes a worker. What is left out stays.",
                "autonomy above Ask grows, the budget grows, fewer calls always ask, or it is given a rank, a class or a model of its own",
                r#"{"op":"edit_worker","agent":"code-reviewer","role":"Senior reviewer","rank":"specialist","class":"standard"}"#,
            ),
            op(
                "set_allocation_policy",
                "Changes how models are chosen for delegated work: the models of each class, the most capable class, the weekly cap for the advanced models, and whether a task that fails is tried again on a stronger class. What is left out stays.",
                ALWAYS,
                r#"{"op":"set_allocation_policy","max_class":"standard","advanced_weekly_cap_micros":5000000,"max_escalations":1}"#,
            ),
        ],
        limits: &["Use a department that workers.list shows."],
    },
    Capability {
        id: "integrations",
        title: "Integrations and providers",
        what: "MCP servers, connections to services and model providers.",
        read_tools: &[
            ("integrations.list", "MCP servers with their state and tools, and connections with their state."),
            ("providers.list", "Model providers and which models can be used. No keys."),
        ],
        operations: &[
            op(
                "add_server",
                "Adds an MCP server from the catalogue. Its tools wait for the person to review them.",
                ALWAYS,
                r#"{"op":"add_server","catalogue":"github"}"#,
            ),
            op(
                "needs_you",
                "Something only the person can do, such as signing in or giving a key. Nothing is applied.",
                "",
                r#"{"op":"needs_you","what":"Sign in to GitHub","place":"integrations"}"#,
            ),
        ],
        limits: &["Never put a password, key or token in a plan. Ask for it with needs_you."],
    },
    Capability {
        id: "memory",
        title: "Memory and knowledge",
        what: "Facts and preferences a person approved, and folders of documents that can be searched.",
        read_tools: &[
            ("memory.search", "Memories that match."),
            ("knowledge.search", "Passages of documents that match, with where they come from."),
        ],
        operations: &[op(
            "remember",
            "Remembers a fact or a preference once the person approves the plan.",
            "",
            r#"{"op":"remember","content":"Pull requests are reviewed before they are merged.","kind":"preference"}"#,
        )],
        limits: &["Remember only what the person said or confirmed."],
    },
    Capability {
        id: "runs",
        title: "Runs",
        what: "Every execution of an agent, a team or a workflow, with its events, cost and result.",
        read_tools: &[
            ("runs.active", "What is running or waiting now, and who is working."),
            ("runs.get", "One run: state, result or why it failed, cost and what it waits for."),
            ("runs.tree", "A run and everything it started."),
            ("inbox.list", "What waits for the person: approvals, questions and reviews."),
            ("report", "What was done in a period: runs, tasks, failures and cost."),
        ],
        operations: &[
            op(
                "run_agent",
                "Gives an agent a task to do now.",
                ALWAYS,
                r#"{"op":"run_agent","agent":"researcher","prompt":"Summarise what changed this week."}"#,
            ),
            op(
                "run_team",
                "Gives a team a task to do now.",
                ALWAYS,
                r#"{"op":"run_team","team":"web-team","prompt":"Plan the sign-up page."}"#,
            ),
            op(
                "run_workflow",
                "Runs a published workflow now.",
                ALWAYS,
                r#"{"op":"run_workflow","workflow":"daily-digest"}"#,
            ),
        ],
        limits: &["A run spends, so it always asks."],
    },
    Capability {
        id: "work",
        title: "Work",
        what: "A goal done in rounds by a coordinator and the agents of an envelope, in a copy of a repository: it plans, \
               delegates, reviews and hands over a branch with proof that was read from the runs.",
        read_tools: &[
            ("works.list", "The pieces of work of this conversation, or all of them, with state and what they spent."),
            (
                "works.get",
                "One piece of work: goal, envelope, what is left of it, rounds, activities, questions and what it handed over.",
            ),
        ],
        operations: &[
            op(
                "start_work",
                "Starts a piece of work. Approving the plan is approving its envelope, and for a `contained` work that is the only approval: nothing asks again when it starts. The envelope is: the money, time, rounds, agents, access and commands it may use without asking, and `permissions`: what happens to a call outside it (`contained`, the default of a plan: any command runs inside the copy and the sandbox, what leaves the computer waits in the outbox and nobody is asked; `manual`: a person decides every one; `automatic`: the coordinator at the top decides and hands a person only what it must; `bypass`: nobody is asked, every agent may use all the envelope grants). `crew` sets what each agent may reach (`{\"coder\":[\"read:*\",\"write:src/*\"]}`), only inside the envelope's own access; `outbox` names what may wait for the person to release it (`git-push:origin/feature`, `chat:slack:#releases:write`, `http:hooks.example.com`). It may also arrange the agents (`structure`: rank, class and who reports to whom for agents of the envelope); left out, it is derived from the organisation.",
                "its `permissions` is not `contained`",
                r#"{"op":"start_work","title":"Limit per user","goal":"Make the rate limit count per user, with tests.","criteria":["cargo test passes"],"kind":"software","repository":"/Users/me/code/api","envelope":{"max_cost_micros":5000000,"max_active_minutes":60,"max_rounds":6,"max_agents":3,"agents":["coder","reviewer"],"access":["read:*","write:src/*","exec:workspace"],"crew":{"coder":["read:*","write:src/*","exec:workspace"],"reviewer":["read:*"]},"hosts":[],"disk_mb":2048,"permissions":"contained"}}"#,
            ),
            op(
                "design_work",
                "Starts a new system the way Ranzip requires: the requirements-analyst writes docs/requirements.md (numbered requirements, each with numbered acceptance criteria), the ux-designer draws the screens as linked HTML pages in docs/screens/ with an index from each requirement to its screens, the coordinator writes docs/plan.md, and architects (only a chief-architect for a small system; product, data, backend, frontend and security architects too, as its size calls for) close the API and the data model and break the build into small tasks, each with an owner, what it waits for and how to know it is done. The person reviews who does what, what it costs, what each may reach and what was assumed. Until the person presses Start on the review screen nothing runs, nothing is written outside docs/, and the work is held to the design limit of the settings; then the build runs on `envelope`. Approving the plan is confirming the summary in `brief`: what the system is, its users, their roles, its data, its rules, what is out of scope, and whether people use it through screens (`interface`; without screens that stage is skipped). For a system with screens, add `exec:browser` to the build's `access` (with `permissions` `contained`): the team then runs the system inside the sandbox and uses it in a browser that reaches nothing else, and the criteria and screens are proved before anything is handed over. A software system always has a reviewer: name two agents (one builds, another reviews) and add `review:code` to the access, with a `crew` that gives the builder the write and exec access and the reviewer only `read:*` and `review:code`; the reviewer reads the diff the platform prepares and the hand-over waits for its approval of the tree. Every list must have something: until it does, the interview is not over. `new_repository` makes `repository` a new, empty repository (the folder must not exist yet, or be empty). `sources` names files the person attached in this conversation; they are put in docs/sources/. The agents of the design and the architects, and any ready-made agent the build's envelope names (software-engineer, code-reviewer, qa-engineer …), are installed when the person does not have them; name the build's in `envelope.agents` without an agent_from_template step. `project` names a project whose board shows the tasks once the build starts; without it, one is made for the work.",
                "",
                r#"{"op":"design_work","brief":{"summary":"A system for staff to book meeting rooms.","users":["Office staff","The office manager"],"roles":["Staff book and cancel their own bookings","The manager adds rooms and sees every booking"],"data":["Rooms: name, floor, seats","Bookings: room, person, start, end"],"rules":["Two bookings of one room never overlap","Staff cancel only their own bookings"],"out_of_scope":["Payments","Booking for people outside the company"],"interface":true},"title":"Room bookings","goal":"Build the room booking system the requirements describe.","criteria":["the tests pass"],"kind":"software","repository":"/Users/me/code/rooms","new_repository":true,"sources":["floor-plan.txt"],"envelope":{"max_cost_micros":8000000,"max_active_minutes":180,"max_rounds":10,"max_agents":3,"agents":["coder","reviewer"],"access":["read:*","write:*","exec:workspace","review:code"],"hosts":[],"disk_mb":2048,"permissions":"contained","crew":{"coder":["read:*","write:*","exec:workspace"],"reviewer":["read:*","review:code"]}}}"#,
            ),
            op(
                "revise_work",
                "Asks for a change to the requirements, screens or plan of a work that is in its requirements, screens or review, in the person's words. The team changes the documents under the design limit and the person reviews them again; nothing is built. With `plan` true the change is only to how it is built (tasks, API, data), and only the architects plan it again. `envelope`, when given, replaces the envelope proposed for the build; only the person's Start approves it.",
                "",
                r#"{"op":"revise_work","work":"5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10","request":"Bookings need a title, and the manager screen comes first."}"#,
            ),
            op(
                "replan_work",
                "Asks for a change to a work whose build has started, in the person's words. The architects plan it without running anything, only the tasks it touches wait, the others go on, and the person approves what changes before it is built.",
                "",
                r#"{"op":"replan_work","work":"5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10","request":"Bookings can be filtered by room."}"#,
            ),
            op(
                "continue_work",
                "Goes on with a piece of work that was paused, stopped or ended, from where it stopped, inside the envelope it has.",
                "",
                r#"{"op":"continue_work","work":"5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10"}"#,
            ),
            op(
                "extend_work",
                "Gives a piece of work a wider envelope. It applies from the next round.",
                ALWAYS,
                r#"{"op":"extend_work","work":"5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10","envelope":{"max_cost_micros":10000000,"max_active_minutes":120,"max_rounds":10,"max_agents":3,"agents":["coder","reviewer"],"access":["read:*","write:src/*","exec:workspace"],"commands":[["cargo","test"]],"hosts":[],"disk_mb":2048}}"#,
            ),
            op(
                "stop_work",
                "Stops a piece of work. What it did stays in its copy, to be read or continued.",
                "",
                r#"{"op":"stop_work","work":"5b0c1f4e-7d52-4c0e-9a31-6f2d8e4a7b10"}"#,
            ),
        ],
        limits: &[
            "Work is done in a copy of the repository, never in the person's folder. It ends in a branch to review; pushing, opening a pull request, messages, deleting, connecting and fetching dependencies always ask a person.",
            "Only the person answers a question the work asks, widens its envelope, or takes the branch: no step does it.",
            "Name only agents that exist, and give the envelope the least it needs: a command that runs code the work wrote is not one to list unless the person wants it.",
            "A new system (a folder that does not exist or has nothing committed, or a person asking for an application, a site or a tool to be made) begins with design_work after an interview, never with start_work. start_work on such a folder is refused unless `skip_design` is set because the person said it is a small change.",
            "Only the person starts the build of a design_work, with Start on its review screen: no plan step does it.",
        ],
    },
    Capability {
        id: "plans",
        title: "Plans",
        what: "The plans proposed here and how far each got.",
        read_tools: &[
            ("plans.list", "Plans of this conversation or all open ones, with their state."),
            ("plans.get", "One plan: each step, its state, what it made or why it failed."),
        ],
        operations: &[],
        limits: &[
            "Only the person approves a plan. Proposing a new plan in a conversation replaces the open one there.",
        ],
    },
];

/// What a person may ask for that Ranzip cannot do yet. A plan lists such things in `not_possible`.
pub const NOT_YET: &[&str] = &[
    "Inviting people, giving them roles or sharing work with them.",
    "Daily budgets, and previewing which model a task would be given before it runs.",
    "A marketplace to publish or install agents and workflows from others.",
    "Changing the program's settings from a plan: send the person to Settings with needs_you.",
    "Creating or editing a connection that needs a password or a key: send the person to Integrations with needs_you.",
    "Reviewing the tools of an MCP server: only the person does that.",
    "Deleting projects, and editing skills or evaluations, from a plan.",
];

/// Every operation of every area.
pub fn operations() -> impl Iterator<Item = &'static OperationInfo> {
    CAPABILITIES.iter().flat_map(|c| c.operations.iter())
}

/// Every read tool of every area.
pub fn read_tools() -> impl Iterator<Item = (&'static str, &'static str)> {
    CAPABILITIES.iter().flat_map(|c| c.read_tools.iter().copied())
}

fn approval(operation: &OperationInfo) -> String {
    match operation.asks_when {
        "" => "covered by the plan's approval".to_string(),
        ALWAYS => "asks you again every time".to_string(),
        when => format!("asks you again when {when}"),
    }
}

fn plan_rules() -> [String; 4] {
    [
        format!("A plan has 1 to {MAX_PLAN_STEPS} steps, applied in order."),
        format!("List up to {MAX_REUSED} things that exist and are used again in `reused`."),
        format!("List up to {MAX_NOT_POSSIBLE} things that were asked for and cannot be done in `not_possible`."),
        "The assistant changes nothing itself: it proposes, you approve, and Ranzip applies exactly that.".to_string(),
    ]
}

/// The catalogue as the model reads it.
pub fn describe() -> Value {
    let areas: Vec<Value> = CAPABILITIES
        .iter()
        .map(|c| {
            let tools: Vec<Value> =
                c.read_tools.iter().map(|(id, what)| json!({"tool": id, "returns": what})).collect();
            let operations: Vec<Value> = c
                .operations
                .iter()
                .map(|o| {
                    json!({
                        "op": o.op,
                        "what": o.what,
                        "approval": approval(o),
                        "example": serde_json::from_str::<Value>(o.example).unwrap_or(Value::Null),
                    })
                })
                .collect();
            json!({"area": c.id, "what": c.what, "read_tools": tools, "operations": operations, "rules": c.limits})
        })
        .collect();
    json!({"plan_rules": plan_rules(), "areas": areas, "not_possible_yet": NOT_YET})
}

/// The reference published as `docs/assistant-capabilities.md`.
pub fn markdown() -> String {
    let mut out = String::from(
        "# What the assistant can do\n\n\
         This page is written from the assistant's catalogue in `crates/ranzip-assistant/src/catalogue.rs`, and a test fails \
         when it is out of date. Do not edit it by hand: run `UPDATE_CAPABILITIES=1 cargo test -p ranzip-assistant`.\n\n",
    );
    for rule in plan_rules() {
        out.push_str(&format!("- {rule}\n"));
    }
    for area in CAPABILITIES {
        out.push_str(&format!("\n## {}\n\n{}\n", area.title, area.what));
        if !area.read_tools.is_empty() {
            out.push_str("\n| Read tool | Returns |\n| --- | --- |\n");
            for (id, what) in area.read_tools {
                out.push_str(&format!("| `{id}` | {what} |\n"));
            }
        }
        if !area.operations.is_empty() {
            out.push_str("\n| Operation | What it does | Asks you again |\n| --- | --- | --- |\n");
            for o in area.operations {
                let again = match o.asks_when {
                    "" => "No".to_string(),
                    ALWAYS => "Always".to_string(),
                    when => format!("When {when}"),
                };
                out.push_str(&format!("| `{}` | {} | {again} |\n", o.op, o.what));
            }
        }
        if !area.limits.is_empty() {
            out.push('\n');
            for limit in area.limits {
                out.push_str(&format!("- {limit}\n"));
            }
        }
    }
    out.push_str("\n## Not possible yet\n\n");
    for line in NOT_YET {
        out.push_str(&format!("- {line}\n"));
    }
    out
}
