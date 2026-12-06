import assert from "node:assert/strict";
import { test } from "node:test";

import type { Plan, ThreadRun, ToolCall } from "./api.ts";
import { PROPOSE, buildAssistantThread } from "./assistantThread.ts";

function run(id: string, state: string, extra: Record<string, unknown> = {}, calls: ToolCall[] = []): ThreadRun {
  return {
    execution: {
      id,
      request: { prompt: `ask ${id}`, instructions: null, model: "demo" },
      state,
      created_at: 1,
      updated_at: 2,
      finished_at: 3,
      result: null,
      failure: null,
      cancel_reason: null,
      agent: null,
      ...extra,
    },
    tool_calls: calls,
    approvals: [],
  } as unknown as ThreadRun;
}

const call = (id: string, tool: string, status = "succeeded"): ToolCall => ({ call_id: id, tool, arguments: {}, status, attempts: 1, error: null }) as unknown as ToolCall;
const plan = (id: string, by: string, at: number): Plan => ({ id, proposed_by: by, created_at: at }) as unknown as Plan;
const done = { result: { text: "Here.", structured: null } };

test("reads that follow each other are one line that opens to the exact calls", () => {
  const items = buildAssistantThread([run("r1", "completed", done, [call("c1", "agents.list"), call("c2", "workflows.list"), call("c3", "runs.active")])], []);
  assert.deepEqual(items.map((i) => i.kind), ["user", "reads", "answer"]);
  const reads = items[1];
  assert.equal(reads.kind === "reads" && reads.calls.length, 3);
  assert.deepEqual(reads.kind === "reads" && reads.calls.map((c) => c.tool), ["agents.list", "workflows.list", "runs.active"]);
});

test("a proposal that worked is not shown as a call: the plan it made is the card after the answer", () => {
  const calls = [call("c1", "agents.list"), call("c2", PROPOSE)];
  const items = buildAssistantThread([run("r1", "completed", done, calls)], [plan("p1", "r1", 5)]);
  assert.deepEqual(items.map((i) => i.kind), ["user", "reads", "answer", "plans"]);
  const plans = items[3];
  assert.deepEqual(plans.kind === "plans" && plans.plans, ["p1"]);
  assert.ok(!items.some((i) => i.kind === "reads" && i.calls.some((c) => c.tool === PROPOSE)));
});

test("a proposal that was refused is shown with the reads, so an answer that says a plan was made has its answer", () => {
  const calls = [call("c1", PROPOSE, "failed"), call("c2", PROPOSE)];
  const items = buildAssistantThread([run("r1", "completed", done, calls)], [plan("p1", "r1", 5)]);
  assert.deepEqual(items.map((i) => i.kind), ["user", "reads", "answer", "plans"]);
  const reads = items[1];
  assert.deepEqual(reads.kind === "reads" && reads.calls.map((c) => [c.tool, c.status]), [[PROPOSE, "failed"]]);
});

test("reads of two runs are two lines, and a run that only proposed has no empty line of reads", () => {
  const runs = [run("r1", "completed", done, [call("c1", "agents.list")]), run("r2", "completed", done, [call("c2", "teams.list"), call("c3", PROPOSE)])];
  const items = buildAssistantThread(runs, [plan("p1", "r2", 5)]);
  assert.deepEqual(items.map((i) => i.kind), ["user", "reads", "answer", "user", "reads", "answer", "plans"]);
  const only = buildAssistantThread([run("r3", "completed", done, [call("c4", PROPOSE)])], [plan("p2", "r3", 5)]);
  assert.deepEqual(only.map((i) => i.kind), ["user", "answer", "plans"]);
});

test("a plan is shown after the run that proposed it, oldest first, and never after another run", () => {
  const runs = [run("r1", "completed", done), run("r2", "completed", done)];
  const items = buildAssistantThread(runs, [plan("p3", "r2", 9), plan("p2", "r1", 8), plan("p1", "r1", 5), plan("other", "x", 1)]);
  assert.deepEqual(items.map((i) => (i.kind === "plans" ? i.plans.join("+") : i.kind)), ["user", "answer", "p1+p2", "user", "answer", "p3"]);
});

test("a run that is writing still has its plan card, after what is being written", () => {
  const runs = [run("r1", "running", {}, [call("c1", "agents.list")])];
  const items = buildAssistantThread(runs, [plan("p1", "r1", 5)], { runId: "r1", text: "Looking" });
  assert.deepEqual(items.map((i) => i.kind), ["user", "reads", "answer", "plans"]);
  const answer = items[2];
  assert.equal(answer.kind === "answer" && answer.streaming, true);
  assert.equal(answer.kind === "answer" && answer.text, "Looking");
});

test("a failed run says so, and the plans it proposed before failing are still shown", () => {
  const items = buildAssistantThread([run("r1", "failed", { failure: { message: "No model" } })], [plan("p1", "r1", 2)]);
  assert.deepEqual(items.map((i) => i.kind), ["user", "problem", "plans"]);
});
