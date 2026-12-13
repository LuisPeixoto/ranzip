# Product surfaces

Every screen of Ranzip at version 1.0, the components it is built from, and the one primary action it offers. Phases 1–6 are shipped today; phases 7–11 are specified here in the same system.

| Phase | Screen | Built from | Primary action |
|---|---|---|---|
| 1 · Runtime | Runs | PageHeader, List, Badge, TreeView, Stat, ToolCallCard, ApprovalCard | Start run |
| 1 · Runtime | New run | Field, Switch, Chip, Segmented, Callout | Start run |
| 3 · Memory | Documents: watching, reading scans | Card, Badge, Callout, ToggleRow, Button | Add a folder |
| 1 · Runtime | New run with attachments | Textarea, Chip, CommandPalette list, Callout, KeyValue | Start run |
| 1 · Runtime | Settings · General: long conversations, keeping runs, telemetry | Card, ToggleRow, Field, Segmented, Callout, KeyValue | Save |
| 2 · Providers | Providers and keys | List, BrandLogo, StatusPill, Field, Modal | Save key |
| 2 · Providers | Connect a provider, connect a cloud, accounts, local servers, approve a command, update the catalogue | List, Card, Segmented, Field, Switch, Chip, Badge, ApprovalCard, Modal, Callout | Connect |
| 3 · Memory | Memory, Documents | List, Markdown, Sparkbar, Callout, DiffView | Approve memory |
| 4 · Tools | Integrations, MCP servers | HealthGrid, BrandLogo, StatusPill, Stepper, KeyValue, Drawer | Connect |
| 4 · Tools | Server sandbox (in the server drawer) | Segmented, ToggleRow, KeyValue, Badge, Callout | Save |
| 4 · Tools | Server requests: sampling and elicitation | ApprovalCard, KeyValue, Field, Badge | Allow once, Send answer |
| 4 · Tools | Sign in to a service | Modal, Segmented, Field, Callout | Sign in |
| 4 · Tools | Git push and pull request approvals | ApprovalCard, KeyValue, DiffView | Approve |
| 4 · Tools | Settings · General: use Ranzip from other tools | Card, ToggleRow, CodeBlock, Button | Copy command |
| 7 · Workflows | Ticket trigger and pull request step | Segmented, Field, ToggleRow, Callout | Publish workflow |
| 5 · Agents | Agents: gallery, chat, definition, versions, evals | Card, Avatar, ChatBubble, Composer, VersionTimeline, DiffView, ScoreMatrix | Open chat |
| 5 · Agents | What an agent may do: level, MCP servers and tools, Ranzip tools, connections | AutonomyDial, Callout, Card, Switch, Checkbox, Select, Chip, Field, Input | Save |
| 5 · Agents | New agent: from scratch, described or from a template; duplicate | Modal, List, Avatar, Field, Input, Textarea, Select, Callout, Button | Create agent |
| 6 · Orchestration | Teams, work tree, shared notes, team versions, replay and compare | DelegationCard, TreeView, Avatar, Sparkbar, ReasoningBlock, Card, VersionTimeline, DiffView, Modal | Ask the team |
| 7 · Workflows | Workflow list, editor, run view | WorkflowCanvas, WorkflowNode, TriggerChip, Drawer, VersionTimeline, ApprovalCard | Publish workflow |
| 8 · Projects | Projects, board, list, timeline, task | TaskBoard, TaskCard, Avatar, Drawer, Stepper | New task |
| 9 · Workforce | Organisation, worker profile, autonomy | OrgChart, WorkerCard, AutonomyDial, MetricTile, LogStream | Hire a worker |
| 5 · Agents | Agent skills: packages and approval | Tabs, List, Card, Badge, Callout | Approve and download |
| 7 · Workflows | Budgets, Run a workflow and Create a task steps, Task changed trigger | Card, Field, Segmented, KeyValue, Callout | Publish workflow |
| 8 · Projects | Lanes, repeating tasks, importing a project | Modal, Select, Segmented, KeyValue, Callout | Save |
| 9 · Workforce | Departments with drag, teams as workers, importing an org chart | WorkerCard, Segmented, Modal, Badge, Callout | Apply changes |
| 16 · Control | Deleting runs, conversations, agents, providers and more | PageHeader, Checkbox, List, Modal, Callout | Delete N |
| 16 · Control | Agents that learn: what waits, what was learned, undo and forget since; the same waiting cards in the Inbox | Card, MetricTile, Callout, List, Badge, Segmented | Keep all |
| 16 · Control | The memory graph and its timeline, on the Memory screen and on an agent | PageHeader, Tabs, Input, Chip, Segmented, MemoryGraph, Card, List | — |
| 18 · Assistant | The start screen and the panel from any screen: conversations, reads, plans, progress | List, ChatBubble, Markdown, ToolCallCard, PlanCard, Composer, Drawer, KeyValue, EmptyState | Approve plan |
| 19 · Work | Work done in rounds: the list, one piece of work with its use, activities, rounds, result and envelope; its question and the widening of its envelope | List, Card, WorkCard, EnvelopeCard, ActivityList, MetricTile, KeyValue, Callout, Modal, Badge | Take the branch |
| 24 · Requirements and screens | A new system before its build: the stages, the requirements, the screens in an isolated preview, the plan, the cost and the change a person asks for | Card, Stepper, Tabs, Markdown, KeyValue, EnvelopeCard, Callout, Field | Start the build |
| 23 · Permissions | The review at the end of a piece of work: what changed, the problems, what agents above decided, the outbox and the one Deliver; undoing the delivery | Card, Badge, Callout, Checkbox, CodeBlock, Modal, Button | Deliver |
| 23 · Permissions | The ceiling a person sets once, in Settings › Permissions, and the one a plan proposes under its envelope | Card, Field, Checkbox, ToggleRow, Callout, AllowanceCard, EnvelopeCard | Save |
| 21 · Allocation | How models are chosen: the policy, spend by model, agent or project, how each model did and where a cheaper class did as well | Segmented, Stat, Card, Table, Badge, Callout, Field, Switch, AutonomyDial | Save |
| 21 · Allocation | How a piece of work is arranged: who leads, class and model of each member, cost by member, steps up and changes | Card, List, Avatar, Badge, Sparkbar, Callout | — |
| 10 · Command Center | Overview, costs, logs, health, reports, settings and permissions | MetricTile, ChartPanel, LogStream, HealthGrid, ToggleRow, KeyValue | Export report |
| 11 · Marketplace | Browse, listing, publish | ListingCard, Tabs, Stepper, Callout, Modal | Install |

## Rules that hold across surfaces

- **An envelope looks the same everywhere.** The plan that starts work, the work's page and the dialog that widens it show the same EnvelopeCard, with the same sentence about what no envelope covers.
- **Plans look the same everywhere.** The assistant's thread, its panel and the Inbox show the same PlanCard.
- **Approvals look the same everywhere.** A tool call in a run, a step in a workflow, a task moving to Done under a manager, or an install that asks for new grants: each uses ApprovalCard with the exact arguments and a fingerprint.
- **Versions look the same everywhere.** Agents, teams and workflows save versions shown by VersionTimeline and compared with DiffView.
- **Trees shrink.** A run tree, a workflow and an org chart all show that budgets and permissions only narrow downwards; show the remaining budget beside each child.
- **People are round, agents are square.** Avatars tell them apart on boards, org charts and chats.
- **Live means moving.** Only things happening now animate: a live dot, a running edge, a streaming caret, a live log.

## Assembled screens

The **Screens** group shows 29 of these surfaces fully assembled at 1440 px, inside the app shell. The shell has a glass top bar with ⌘K search, the approvals bell and theme. The sidebar holds the Work, Organisation, Connect and Operate groups, with today's spend at its foot. The screens are: Command Center, Run, New run, Providers, Memory, Integrations, Agents, Agent chat, Agent versions, Workflow editor, Workflow run, Workflows, Projects, Project board, Project list, Project timeline, Project deliverables, Project history, Task, New project, Workforce, Workforce list, Workforce activity, Worker, Hire a worker, Org settings, Logs and traces, Marketplace, and Settings › Permissions. Three more were added in this repository for the runtime phase (see `local-additions.md`): Settings › General, Documents and New run with attachments. Seven more were added for the workflows, projects and workforce phase: Skill packages, Workflow budgets and steps, Project lanes, Repeating task, Import a project, Workforce by department and Import an org chart. Six more were added for the tools phase: Server sandbox, Server requests, Sign in to a service, Git approvals, Ticket trigger and pull request step, and the *other tools* card of Settings. Each one uses only the components and tokens of this system. Two more were added for the assistant phase: Assistant and Assistant panel. Two more were added for the allocation phase: Workforce › Allocation and Work › Organisation. The shell classes (`rz-app`, `rz-top`, `rz-side`, `rz-nav`, `rz-main`, `rz-panel`, `rz-table`, `rz-gantt`, `rz-wf`) live in `bundle.css`.
