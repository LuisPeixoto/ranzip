import assert from "node:assert/strict";
import { test } from "node:test";

import type { Plan, PlanStep, Approval, ServerRow, TreeApproval } from "./api.ts";
import type { TaskNeed, WfWait } from "./api.ts";
import type { WorkRow } from "./api.ts";
import { approvalItems, askItems, oldestFirst, outboxItems, planItems, sendsToRead, serverItems, targetOf, taskItems, workItems, workflowItems } from "./inbox.ts";

const approval = (id: string, at: number, status: Approval["status"] = "pending", args: unknown = { path: "notes/a.md" }): Approval => ({
  id,
  execution_id: "x",
  call_id: "c",
  tool: "notes.put",
  arguments: args,
  call_hash: "h",
  reason: "It writes a note",
  status,
  requested_at: at,
  decided_at: null,
  decided_by: null,
});
const tree = (a: Approval, execution = "child", agent: string | null = "writer", depth = 1): TreeApproval => ({ execution, agent, depth, approval: a });
const run = (id: string) => ({ id, request: { prompt: `Prompt ${id}`, instructions: null, model: "demo" } });
const server = (name: string, over: Partial<ServerRow>): ServerRow =>
  ({ name, enabled: true, state: "ready", tools_to_review: 0, ...over }) as ServerRow;

test("a sub-run's approval is listed under the run the person started", () => {
  const items = approvalItems([run("r1")], { r1: [tree(approval("a1", 10))] });
  assert.equal(items.length, 1);
  assert.equal(items[0].kind === "approval" && items[0].root, "r1");
  assert.equal(items[0].kind === "approval" && items[0].execution, "child");
  assert.equal(items[0].kind === "approval" && items[0].target, "notes/a.md");
});

test("only pending approvals are listed", () => {
  const items = approvalItems([run("r1")], { r1: [tree(approval("a1", 10, "approved")), tree(approval("a2", 11))] });
  assert.deepEqual(items.map((i) => i.id), ["a2"]);
});

test("servers with tools to review or a sign-in are listed; disabled ones and quiet ones are not", () => {
  const items = serverItems([
    server("linear", { tools_to_review: 2 }),
    server("notion", { state: "needs_login" }),
    server("github", {}),
    server("old", { enabled: false, tools_to_review: 4 }),
  ]);
  assert.deepEqual(items.map((i) => i.kind === "server" && [i.server, i.why]), [["linear", "tools"], ["notion", "login"]]);
});

test("the oldest ask comes first, and servers come after the approvals", () => {
  const items = oldestFirst([
    ...serverItems([server("linear", { tools_to_review: 1 })]),
    ...approvalItems([run("r1"), run("r2")], { r1: [tree(approval("late", 50))], r2: [tree(approval("early", 5))] }),
  ]);
  assert.deepEqual(items.map((i) => i.id), ["early", "late", "server:linear"]);
});

test("the target is the first well-known argument, or the arguments in brief", () => {
  assert.equal(targetOf({ channel: "#incidents", text: "hi" }), "#incidents");
  assert.equal(targetOf({ sql: "UPDATE accounts SET plan = 1" }), "UPDATE accounts SET plan = 1");
  assert.equal(targetOf({ content: "Annual plans are excluded", kind: "fact" }), "Annual plans are excluded");
  assert.equal(targetOf({ n: 3 }), '{"n":3}');
  assert.equal(targetOf({}), "");
  assert.equal(targetOf(null), "");
});

const wait = (id: string, at: number, extra: Partial<WfWait> = {}): WfWait =>
  ({ id, run: `run-${id}`, workflow: "w1", step: "ok", kind: "approval", title: "On-call approves", message: "Go ahead?", shown: {}, fingerprint: "f", status: "pending", then: "refuse", created_at: at, ...extra }) as WfWait;

test("a workflow that stopped for a person is an item, a timer is not, and an answered wait is gone", () => {
  const items = workflowItems([wait("a", 10), wait("b", 20, { kind: "timer" }), wait("c", 30, { status: "approved" }), wait("d", 40, { kind: "question" })], { w1: "incident-triage" });
  assert.deepEqual(items.map((i) => i.id), ["a", "d"]);
  const first = items[0];
  assert.ok(first.kind === "workflow");
  assert.equal(first.workflow, "incident-triage");
  assert.equal(first.what, "approval");
  assert.equal(first.run, "run-a");
});

test("approvals and workflow waits are ordered together by how long they have waited, servers last", () => {
  const items = oldestFirst([
    ...serverItems([server("linear", { tools_to_review: 1 })]),
    ...workflowItems([wait("wf-late", 60), wait("wf-early", 1)]),
    ...approvalItems([run("r1")], { r1: [tree(approval("mid", 30))] }),
  ]);
  assert.deepEqual(items.map((i) => i.id), ["wf-early", "mid", "wf-late", "server:linear"]);
});

test("a task that needs you is an item with its project and why, and sits among the others by age", () => {
  const need = (key: string, at: number, needs: TaskNeed["needs"]): TaskNeed => ({ key, title: `Task ${key}`, project: "OPS", project_name: "Q4 Operations", needs, assignee: null, at });
  const items = taskItems([need("OPS-36", 50, "review"), need("OPS-38", 5, "run_failed")]);
  assert.deepEqual(items.map((i) => i.id), ["task:OPS-36", "task:OPS-38"]);
  const first = items[0];
  assert.ok(first && first.kind === "task");
  assert.equal(first.project, "Q4 Operations");
  assert.equal(first.why, "review");
  const ordered = oldestFirst([...items, ...workflowItems([wait("w", 20)]), ...serverItems([server("linear", { tools_to_review: 1 })])]);
  assert.deepEqual(ordered.map((i) => i.id), ["task:OPS-38", "w", "task:OPS-36", "server:linear"]);
});

test("a server's waiting request is listed with what it asks and the run that waits", () => {
  const ask = (id: string, request: unknown) => ({ id, execution_id: "run-1", call_id: "c", server: "files", tool: "mcp.files.t", model: "demo", ask: request, hash: "h", asked_at: 5 });
  const items = askItems([
    ask("a", { kind: "model", messages: [], max_tokens: 1 }),
    ask("b", { kind: "person", mode: "link", message: "Go", url: "https://example.com" }),
  ] as Parameters<typeof askItems>[0]);
  assert.deepEqual(items.map((i) => i.kind === "ask" && [i.id, i.what, i.execution, i.server]), [
    ["a", "model", "run-1", "files"],
    ["b", "link", "run-1", "files"],
  ]);
});

const planStep = (op: string, status: PlanStep["status"], extra: Record<string, unknown> = {}): PlanStep =>
  ({ operation: { op, ...extra }, why: "", sensitivity: ["removes"], hash: `h-${op}`, status }) as unknown as PlanStep;
const aPlan = (id: string, status: Plan["status"], steps: PlanStep[], extra: Partial<Plan> = {}): Plan =>
  ({ id, conversation: `assistant-${id}`, title: `Plan ${id}`, status, steps, created_at: 10, updated_at: 20, ...extra }) as unknown as Plan;

test("a plan that waits for its first answer is one item, and one that is being applied has an item for the step that asks again", () => {
  const items = planItems([
    aPlan("a", "proposed", [planStep("create_project", "pending")]),
    aPlan("b", "waiting", [planStep("create_project", "done"), planStep("archive_agent", "waiting", { agent: "old" }), planStep("delete_task", "pending", { task: "SHOP-1" })]),
    aPlan("c", "applying", [planStep("delete_agent", "waiting", { agent: "x" })]),
  ]);
  assert.deepEqual(
    items.map((i) => i.kind === "plan" && [i.plan, i.what, i.step]),
    [["a", "plan", null], ["b", "step", 1], ["c", "step", 0]],
  );
  const step = items.find((i) => i.kind === "plan" && i.plan === "b");
  assert.equal(step?.kind === "plan" && step.conversation, "assistant-b");
  assert.equal(new Set(items.map((i) => i.id)).size, 3, "every item has an id of its own");
});

test("a plan that is being applied with nothing that asks waits for no one", () => {
  const steps = [planStep("create_project", "done"), planStep("create_task", "applying"), planStep("create_task", "pending")];
  assert.deepEqual(planItems([aPlan("a", "applying", steps), aPlan("b", "waiting", [planStep("create_project", "done")])]), []);
});

test("a plan that is over waits for no one, whatever its steps still say", () => {
  const items = planItems(["done", "failed", "stopped", "rejected", "replaced", "approved"].map((status) => aPlan(status, status as Plan["status"], [planStep("delete_agent", "waiting")])));
  assert.deepEqual(items, []);
});

test("a step is named for the person, and a title that hides or breaks lines is shown as one line of text", () => {
  const items = planItems([aPlan("a", "proposed", [], { title: "Tidy\u202e up\nSteps:\nFake" }), aPlan("b", "waiting", [planStep("archive_agent", "waiting", { agent: "old" })])]);
  const plan = items[0];
  assert.equal(plan.kind === "plan" && plan.title, "Tidy\\u{202e} up Steps: Fake");
  const step = items[1];
  assert.equal(step.kind === "plan" && step.stepTitle, "Archive agent old");
});

test("plans are asked about in the order they were asked, among everything else that waits", () => {
  const plans = planItems([aPlan("late", "proposed", [], { created_at: 50 }), aPlan("early", "proposed", [], { created_at: 5 })]);
  const wait = workflowItems([{ id: "w1", run: "r", workflow: "wf", step: "s", title: "Ask", message: "m", kind: "approval", status: "pending", created_at: 20 } as unknown as WfWait]);
  assert.deepEqual(oldestFirst([...plans, ...wait]).map((i) => i.kind === "plan" ? i.plan : i.kind), ["early", "workflow", "late"]);
  // A proposed plan is as old as it was proposed; a step that asks is as old as the plan's last change.
  const step = planItems([aPlan("s", "waiting", [planStep("archive_agent", "waiting", { agent: "o" })], { created_at: 1, updated_at: 99 })]);
  assert.equal(step[0].at, 99);
});

test("a long title is cut, and a step that is not there has no title to show", () => {
  const long = planItems([aPlan("a", "proposed", [], { title: "x".repeat(200) })])[0];
  assert.ok(long.kind === "plan" && long.title.length <= 80 && long.title.endsWith("…"));
  const none = planItems([aPlan("b", "waiting", [planStep("archive_agent", "waiting", { agent: "o" })])])[0];
  assert.equal(none.kind === "plan" && none.stepTitle, "Archive agent o");
});

const workRow = (id: string, status: WorkRow["status"], updated_at = 10, title = `Work ${id}`): WorkRow => ({
  id,
  title,
  kind: "software",
  status,
  stage: "building",
  note: null,
  conversation: "c",
  rounds: 1,
  max_rounds: 6,
  cost_micros: 0,
  max_cost_micros: 1,
  active_ms: 0,
  max_active_minutes: 60,
  open_questions: 0,
  agents: [],
  updated_at,
  handed_over: true,
  files_changed: 1,
});

test("a finished work with something waiting in its outbox is an item that opens its Review", () => {
  const rows = [workRow("a", "done", 5), workRow("b", "done", 6), workRow("c", "running", 7), workRow("d", "failed", 8)];
  const items = outboxItems(rows, { a: { open: 2, doubt: 0 }, b: { open: 0, doubt: 0 }, c: { open: 3, doubt: 0 }, d: { open: 1, doubt: 0 } });
  assert.deepEqual(items.map((i) => [i.id, i.kind === "work" && i.what, i.kind === "work" && i.sends]), [
    ["work:a:outbox", "outbox", 2],
    ["work:d:outbox", "outbox", 1],
  ]);
  assert.equal(items[0].kind === "work" && items[0].work, "a");
});

test("an item that may already have gone out is its own item, apart from what waits, and comes first", () => {
  const items = outboxItems([workRow("a", "done")], { a: { open: 1, doubt: 2 } });
  assert.deepEqual(items.map((i) => [i.id, i.kind === "work" && i.what, i.kind === "work" && i.sends]), [
    ["work:a:doubt", "doubt", 2],
    ["work:a:outbox", "outbox", 1],
  ]);
});

test("a work that was never read has no outbox item, and neither has one that is planned", () => {
  assert.deepEqual(outboxItems([workRow("a", "done"), workRow("p", "planned")], { p: { open: 1, doubt: 0 } }), []);
});

test("an outbox item's title is one short line of plain text", () => {
  const [item] = outboxItems([workRow("a", "done", 1, `x\n${"y".repeat(200)}`)], { a: { open: 1, doubt: 0 } });
  assert.equal(item.kind === "work" && item.title.includes("\n"), false);
  assert.equal(item.kind === "work" && item.title.length <= 80, true);
});

test("the works to read are the ones never read, the ones that changed, and the ones that held something, newest first and no more than the limit", () => {
  const rows = [workRow("new", "done", 9), workRow("same", "done", 8), workRow("changed", "done", 7), workRow("held", "done", 6), workRow("run", "running", 5), workRow("old", "done", 1)];
  const known = { same: { open: 0, doubt: 0, at: 8 }, changed: { open: 0, doubt: 0, at: 3 }, held: { open: 1, doubt: 0, at: 6 }, old: { open: 0, doubt: 0, at: 1 } };
  assert.deepEqual(sendsToRead(rows, known), ["new", "changed", "held"]);
  // The limit counts the newest finished works, whether or not they need reading.
  assert.deepEqual(sendsToRead(rows, known, 2), ["new"]);
  assert.deepEqual(sendsToRead([], {}), []);
});

test("a design that waits for Start asks for a review, not for more room", () => {
  const [design, spent] = workItems([{ ...workRow("design", "waiting_you", 2), stage: "awaiting_approval" }, { ...workRow("spent", "waiting_you", 1), stage: "building" }]);
  assert.equal(design.kind === "work" && design.what, "review");
  assert.equal(spent.kind === "work" && spent.what, "limit");
});
