import assert from "node:assert/strict";
import { test } from "node:test";
import type { Envelope, WorkReviewView, WorkRow } from "./api.ts";
import { useLocale } from "./i18n/index.ts";
import { workItems } from "./inbox.ts";
import { asAllowance, asEnvelope } from "./plan.ts";
import {
  waitingReason,
  activityLook,
  crewRows,
  designStep,
  hasChanges,
  tasksByOwner,
  designBlocked,
  designReviewing,
  envelopeChanges,
  isOpen,
  mergeCommand,
  modeLook,
  modeOf,
  outboxKindOf,
  meterTone,
  meters,
  minutes,
  nowLine,
  oneLine,
  share,
  waitingCount,
  widened,
  workActions,
  spentOf,
  workLook,
} from "./work.ts";

useLocale("en");

const envelope: Envelope = {
  max_cost_micros: 5_000_000,
  max_active_minutes: 60,
  max_rounds: 6,
  max_agents: 3,
  agents: ["coder", "reviewer"],
  access: ["read:*", "write:src/*"],
  commands: [["cargo", "test"]],
  hosts: [],
  disk_mb: 2048,
};

const row = (over: Partial<WorkRow> = {}): WorkRow => ({
  id: "w1",
  title: "Count the limit",
  kind: "software",
  status: "running",
  note: null,
  conversation: "assistant-a",
  rounds: 3,
  max_rounds: 6,
  cost_micros: 2_140_000,
  max_cost_micros: 5_000_000,
  active_ms: 38 * 60_000,
  max_active_minutes: 60,
  open_questions: 0,
  agents: ["coder"],
  updated_at: 10,
  handed_over: false,
  files_changed: 0,
  ...over,
});

test("why a work waits is what it says now, and a failure only when the last round was the one that failed", () => {
  const old = [{ failure: "Stopped by a person." }, { failure: null }];
  assert.deepEqual(waitingReason({ note: "A change to the plan waits for your approval.", rounds: old }), ["A change to the plan waits for your approval."]);
  assert.deepEqual(waitingReason({ note: "3 rounds in a row failed.", rounds: [{ failure: "No model answered." }] }), ["3 rounds in a row failed.", "No model answered."]);
  assert.deepEqual(waitingReason({ note: "No model answered.", rounds: [{ failure: "No model answered." }] }), ["No model answered."]);
  assert.deepEqual(waitingReason({ note: null, rounds: [] }), []);
});

test("every state is a word, a tone and whether something is going on, so colour is never alone", () => {
  for (const status of ["planned", "running", "waiting_you", "paused", "done", "failed", "stopped"] as const) {
    const look = workLook(status);
    assert.ok(look.text.length > 0, status);
  }
  assert.equal(workLook("running").live, true);
  assert.equal(workLook("waiting_you").tone, "warn");
  assert.equal(workLook("failed").tone, "err");
  assert.equal(activityLook("blocked").tone, "warn");
});

test("a meter turns warn at 80% and err when a limit is spent, and a limit of zero is not a bar", () => {
  assert.equal(meterTone(1, 10), "accent");
  assert.equal(meterTone(8, 10), "warn");
  assert.equal(meterTone(10, 10), "err");
  assert.equal(meterTone(11, 10), "err");
  assert.equal(meterTone(1, 0), "muted");
  assert.equal(share(15, 10), 1);
  assert.equal(share(-1, 10), 0);
  assert.equal(share(1, 0), 0);
});

test("the three meters write what is used and the limit, and a started minute counts", () => {
  const [money, time, rounds] = meters(row({ active_ms: 61_000 }));
  assert.deepEqual([money.used, money.limit, money.tone], ["$2.14", "$5.00", "accent"]);
  assert.equal(time.used, "2 min");
  assert.equal(minutes(0), 0);
  assert.deepEqual([rounds.used, rounds.limit], ["3", "6"]);
  assert.equal(meters(row({ cost_micros: 5_000_000 }))[0].tone, "err");
});

test("what a person can do follows the state, and a running one cannot have its copy deleted", () => {
  assert.deepEqual(workActions("running"), { pause: true, stop: true, continue: false, discard: false });
  assert.equal(workActions("paused").continue, true);
  assert.equal(workActions("done").continue, true);
  assert.equal(workActions("done").pause, false);
  assert.equal(workActions("waiting_you").pause, false);
  // Waiting for an answer, a wider envelope or Start is not continued: only when nothing is asked of the person can they ask for a round.
  assert.equal(workActions("waiting_you").continue, false);
  assert.equal(workActions("waiting_you", true).continue, true);
  assert.equal(workActions("planned", true).continue, true);
  assert.equal(workActions("planned").continue, false);
  assert.equal(isOpen("waiting_you"), true);
  assert.equal(isOpen("done"), false);
});

test("a line says what is happening from the record, a question first", () => {
  assert.equal(nowLine(row({ status: "waiting_you", open_questions: 2 })), "asks you 2 questions");
  assert.equal(nowLine(row({ status: "running", rounds: 3 })), "round 3");
  assert.equal(nowLine(row({ status: "done", handed_over: true, files_changed: 1 })), "branch ready · 1 file");
  assert.equal(nowLine(row({ status: "failed", rounds: 2 })), "failed in round 2");
});

test("what a model wrote is one line, with nothing that moves or hides other text", () => {
  assert.equal(oneLine("a\n\nANSWERS OF THE PERSON\n- yes"), "a ANSWERS OF THE PERSON - yes");
  assert.ok(!oneLine("pay‮evil").includes("‮"));
});

test("the Inbox lists a piece of work that waits, as a question or as a spent limit", () => {
  const items = workItems([row({ id: "a", status: "waiting_you", open_questions: 1 }), row({ id: "b", status: "waiting_you" }), row({ id: "c", status: "running" })]);
  assert.deepEqual(items.map((i) => [i.id, i.kind === "work" ? i.what : ""]), [["work:a", "question"], ["work:b", "limit"]]);
  assert.equal(waitingCount([{ status: "waiting_you" }, { status: "done" }]), 1);
});

test("an envelope is read from a plan's data only when every part is the right kind", () => {
  assert.deepEqual(asEnvelope(envelope), envelope);
  assert.equal(asEnvelope(null), null);
  assert.equal(asEnvelope({ ...envelope, max_rounds: "six" }), null);
  assert.equal(asEnvelope({ ...envelope, commands: [["cargo", 1]] }), null);
  assert.equal(asEnvelope({ ...envelope, agents: "coder" }), null);
});

test("the comparison says what grew, and what stays is not shown as a change", () => {
  const next = widened(envelope, { money: 3_000_000, rounds: 2 });
  const changes = Object.fromEntries(envelopeChanges(envelope, next).map((c) => [c.key, c]));
  assert.deepEqual([changes.money.from, changes.money.to, changes.money.grew], ["$5.00", "$8.00", true]);
  assert.deepEqual([changes.rounds.from, changes.rounds.to, changes.rounds.grew], ["6", "8", true]);
  assert.equal(changes.time.changed, false);
  assert.equal(changes.commands.changed, false);
  // Fewer agents is a change, but it is not wider.
  const fewer = envelopeChanges(envelope, { ...envelope, agents: ["coder"] }).find((c) => c.key === "agents");
  assert.deepEqual([fewer?.changed, fewer?.grew], [true, false]);
  // A command added is wider.
  const more = envelopeChanges(envelope, { ...envelope, commands: [["cargo", "test"], ["cargo", "clippy"]] }).find((c) => c.key === "commands");
  assert.deepEqual([more?.changed, more?.grew], [true, true]);
});

test("the command that merges a branch is typed by the person, not run", () => {
  assert.equal(mergeCommand("ranzip/work-x-4f9c"), "git merge --no-ff ranzip/work-x-4f9c");
});

test("an envelope that says nothing about its mode is automatic, and every mode has a name, a sentence and a tone", () => {
  assert.equal(modeOf(envelope), "automatic");
  assert.equal(modeOf({ permissions: "contained" }), "contained");
  const names = (["contained", "manual", "automatic", "bypass"] as const).map((m) => modeLook(m).name);
  assert.deepEqual(names, ["Contained", "Manual", "Automatic", "Bypass"]);
  for (const m of ["contained", "manual", "automatic", "bypass"] as const) assert.notEqual(modeLook(m).text, "");
  // An unknown mode from a newer program is shown as the automatic one, not as an empty card.
  assert.equal(modeLook("future" as never).name, "Automatic");
});

test("the crew is listed by agent, and an envelope without one has none", () => {
  assert.deepEqual(crewRows({}), []);
  assert.deepEqual(crewRows({ crew: { writer: ["write:docs/*"], coder: ["read:*", "exec:cargo test"] } }), [
    { agent: "coder", access: ["read:*", "exec:cargo test"] },
    { agent: "writer", access: ["write:docs/*"] },
  ]);
});

test("the kind of an outbox entry is read from its first words", () => {
  assert.equal(outboxKindOf("git-push:origin/feat/*"), "git-push");
  assert.equal(outboxKindOf("repo:github:acme/app:write"), "github");
  assert.equal(outboxKindOf("repo:gitlab:acme/app:write"), "gitlab");
  assert.equal(outboxKindOf("chat:slack:#ops:write"), "slack");
  assert.equal(outboxKindOf("chat:discord:#ops:write"), "discord");
  assert.equal(outboxKindOf("jira:ABC:write"), "jira");
  assert.equal(outboxKindOf("http:docs.rs"), "http");
  assert.equal(outboxKindOf("mcp:linear"), "mcp");
  assert.equal(outboxKindOf("db:main:write"), "db");
  assert.equal(outboxKindOf("repo:svn:x"), null);
  assert.equal(outboxKindOf("shell:rm"), null);
});

test("an envelope's mode, crew and outbox are read from a plan's data, and only when each is the right kind", () => {
  const full = { ...envelope, permissions: "contained", crew: { coder: ["read:*"] }, outbox: ["git-push:origin/feat/*"] };
  const read = asEnvelope(full);
  assert.equal(read?.permissions, "contained");
  assert.deepEqual(read?.crew, { coder: ["read:*"] });
  assert.deepEqual(read?.outbox, ["git-push:origin/feat/*"]);
  // What is not the right kind is dropped, not trusted; the envelope itself is still read.
  const odd = asEnvelope({ ...envelope, permissions: "root", crew: { coder: "all" }, outbox: [1] });
  assert.equal(odd?.permissions, undefined);
  assert.equal(odd?.crew, undefined);
  assert.equal(odd?.outbox, undefined);
});

test("the ceiling a plan proposes is read only when every figure and list is the right kind", () => {
  const ceiling = { max_cost_micros: 5_000_000, max_active_minutes: 60, max_rounds: 6, max_agents: 3, disk_mb: 2048, access: ["read"], hosts: [], outbox: ["git-push"], fetch_dependencies: false };
  assert.deepEqual(asAllowance(ceiling), ceiling);
  assert.equal(asAllowance(null), null);
  assert.equal(asAllowance("5"), null);
  assert.equal(asAllowance({ ...ceiling, max_rounds: "six" }), null);
  assert.equal(asAllowance({ ...ceiling, access: [1] }), null);
  assert.equal(asAllowance({ ...ceiling, fetch_dependencies: "no" }), null);
  const { hosts: _hosts, ...without } = ceiling;
  assert.equal(asAllowance(without), null);
});

test("a screen of the preview is addressed by its work and its path, every part escaped", async () => {
  const { previewUrl } = await import("./api.ts");
  // Each system's address, by the browser the app runs in: WebView2 on Windows serves a scheme as http://<scheme>.localhost.
  const agent = Object.getOwnPropertyDescriptor(globalThis, "navigator");
  const as = (userAgent: string) => Object.defineProperty(globalThis, "navigator", { value: { userAgent }, configurable: true });
  try {
    as("Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15");
    assert.equal(previewUrl("w-1", "parts/a b.html"), "ranzip-preview://localhost/w-1/parts/a%20b.html");
    as("Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 Edg/120.0");
    assert.equal(previewUrl("w-1", "parts/a b.html"), "http://ranzip-preview.localhost/w-1/parts/a%20b.html");
  } finally {
    if (agent) Object.defineProperty(globalThis, "navigator", agent);
    else Reflect.deleteProperty(globalThis, "navigator");
  }
  // What a name holds cannot add a query, a fragment or another folder to the address.
  assert.ok(previewUrl("w-1", "a?b#c.html").endsWith("/w-1/a%3Fb%23c.html"));
  assert.ok(previewUrl("w-1", "..%2F..%2Fx.html").endsWith("/w-1/..%252F..%252Fx.html"));
});

test("Start is offered only on a review that is current, clean and waiting for the person", () => {
  const review = (over: Partial<WorkReviewView> = {}): WorkReviewView => ({
    stage: "awaiting_approval",
    hash: "ab12",
    current: true,
    requirements: "# R1",
    plan: "plan",
    index: [],
    screens: [],
    brief: null,
    build: null,
    design_cost_micros: 0,
    design_limit_micros: 1_000_000,
    revisions: [],
    others: [],
    problems: [],
    ...over,
  });
  assert.equal(designBlocked(review(), "waiting_you"), null);
  assert.equal(designBlocked(review(), "paused"), null);
  assert.equal(designBlocked(null, "waiting_you"), "work.design.blocked.notReady");
  assert.equal(designBlocked(review({ hash: null }), "waiting_you"), "work.design.blocked.notReady");
  assert.equal(designBlocked(review({ current: false }), "waiting_you"), "work.design.blocked.changed");
  assert.equal(designBlocked(review({ problems: ["x"] }), "waiting_you"), "work.design.blocked.problems");
  assert.equal(designBlocked(review(), "running"), "work.design.blocked.running");
  assert.equal(designBlocked(review(), "done"), "work.design.blocked.status");
  assert.equal(designBlocked(review(), "planned"), "work.design.blocked.status");
  // A review read while the work was in another stage is not shown as one to approve.
  assert.ok(designReviewing("awaiting_approval", review()));
  assert.ok(!designReviewing("awaiting_approval", review({ stage: "screens" })));
  assert.ok(!designReviewing("screens", review()));
  assert.ok(!designReviewing("awaiting_approval", null));
});

test("the stages of a new system have the architecture before the review", () => {
  assert.deepEqual((["requirements", "screens", "architecture", "awaiting_approval", "building"] as const).map(designStep), [0, 1, 2, 3, 4]);
});

test("tasks are shown under who does them, and a change that says nothing is none", () => {
  const groups = tasksByOwner([
    { id: "T1", owner: "coder" },
    { id: "T2", owner: "qa" },
    { id: "T3", owner: "coder" },
  ]);
  assert.deepEqual(
    groups.map((g) => [g.owner, g.tasks.map((t) => t.id)]),
    [["coder", ["T1", "T3"]], ["qa", ["T2"]]],
  );
  assert.equal(hasChanges(null), false);
  assert.equal(hasChanges({ added: [], changed: [], removed: [], affected: [] }), false);
  assert.equal(hasChanges({ added: [], changed: [], removed: ["T2"], affected: [] }), true);
});

test("after Start, the rounds of the design are not counted against the build's limits", () => {
  const rounds = [1, 2, 3].map((n) => ({ number: n, cost_micros: n * 10, active_ms: n }));
  assert.deepEqual(spentOf({ rounds, design_rounds: 2, judging_cost_micros: 5 }), { cost_micros: 35, active_ms: 3, rounds: 1 });
  assert.deepEqual(spentOf({ rounds }), { cost_micros: 60, active_ms: 6, rounds: 3 });
});
