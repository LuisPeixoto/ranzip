# ADR-0091: The capability catalogue

Status: accepted (Phase 18). Part of [ADR-0090](0090-the-assistant-and-its-plans.md).

## Context

An assistant that plans changes to Ranzip has to know what Ranzip can do. If that knowledge is a paragraph in its instructions, it is wrong
the first time a feature is added, and the assistant then says "that is not possible" about something that is, or proposes what no longer
exists. Two earlier pieces already showed the way to keep a description honest: `docs/mcp-tools.md` is written from the server's
`tools/list` by a test that fails when it is stale ([ADR-0052](0052-runs-and-approvals-over-mcp.md)).

## Decision

- The catalogue is data in code, `crates/ranzip-assistant/src/catalogue.rs`: for each **area** (platform, agents, teams, workflows, projects,
  tasks, workforce, integrations, memory, runs, plans) what it is, the **read tools** with what each returns, the **operations** a plan may
  hold with what each does and **when it asks the person again**, one example step each, and the rules the model should know before planning.
  A separate list holds what Ranzip **cannot do yet** (people and sharing, daily budgets, a marketplace, settings, connections that need a
  secret, reviewing an MCP server's tools, deleting projects, editing skills and evaluations).
- `platform.describe` returns it to the model with how many of each thing exist now (agents, teams, workflows, projects, workers, servers,
  connections, runs going, open plans), so the assistant plans from what is there. Its answer is bounded in size like every read tool.
- `docs/assistant-capabilities.md` is written from the same data. A test compares the file with the catalogue and fails when it differs;
  `UPDATE_CAPABILITIES=1 cargo test -p ranzip-assistant --test catalogue` rewrites it. Nobody edits that page by hand.
- Tests keep the catalogue complete and true, so a capability cannot be added without being described:
  - every `Operation` variant is described once, and nothing described is not an operation;
  - every example is the operation it teaches, and is accepted by the validator;
  - each read tool is listed once, and the tools the assistant has are exactly those the catalogue names (`tests/read_tools.rs`);
  - the whole catalogue fits in one tool result.
- The "asks again" text of an operation is written by hand next to it. The sensitivity table in `ranzip-core` (`plan::sensitivity`) is what
  the executor obeys, so the text is documentation of it, not its source. The two are kept together by review and by the plan card, which
  shows the table's answer for each real step; a test (`what_the_catalogue_says_about_asking_again_is_what_the_sensitivity_table_does`) compares them for every example: an operation the catalogue says
  always asks must be sensitive in the table, and one it says never asks must not be ([#164](https://github.com/LuisPeixoto/ranzip/issues/164), closed in Phase 19). An operation that asks only in some state says so in words.

## Consequences

- A new operation or read tool fails the build until it is described, which is also when its sensitivity and its tests are thought about.
- People get a reference of the assistant that is as current as the code ([what the assistant can do](../assistant-capabilities.md)).
- The catalogue says what the assistant *may plan*; what a person is allowed to do in Ranzip is not limited by it, and it does not describe
  screens. A change to the screens alone needs nothing here.
- What the catalogue lists as not possible is a promise to say so, not a promise to build it: those items move to roadmap phases when someone
  decides to build them.
