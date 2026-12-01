# ADR-0066: A workflow step that runs a workflow

Status: accepted (Phase 14). Amends [ADR-0033](0033-workflows-are-versioned-graphs-that-create-executions.md).

## Context

A procedure used by several workflows had to be copied into each, or chained with *After workflow*, which cannot give a result back.

## Decision

- **A `workflow` step** starts the other's published version as an ordinary run, linked by `from_run` and counted in the chain, and
  waits for it. Its output is the other run's step outputs; its cost is the other run's cost.
- **Only narrowing.** The step's cost limit and this run's remaining budget cap the child, on top of the child's own limits. The
  child runs under its own published confirmations: the parent's author cannot make it send something its publisher did not agree to.
- **No loops.** Publishing refuses a definition that leads back to itself through the published versions of others; the chain limit
  of four stops what changes later. A workflow never runs itself.
- **Started once.** The child records the run and step that asked for it; a parent that stopped before noting the child takes it up
  again.
- **Cancel goes down; a test stays a test.** Cancelling the parent cancels the child. A test run tests the child's draft, so every
  action still asks.

## Security review

- A cycle, direct or through others, is refused (`a_workflow_that_would_run_itself_through_another_is_not_published`,
  `workflows_that_call_each_other_stop_at_the_chain_limit_and_none_calls_itself`).
- The input is a template over earlier steps and the trigger, so it stays data: a payload cannot choose which workflow runs.
