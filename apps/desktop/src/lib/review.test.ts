import assert from "node:assert/strict";
import { test } from "node:test";
import type { OutboxItem, Released, WorkJudgement, WorkProblem } from "./api.ts";
import { useLocale } from "./i18n/index.ts";
import {
  chosenItems,
  confirmLines,
  defaultSelection,
  finishPlan,
  hasWork,
  isOpenItem,
  isStanding,
  keepSelection,
  outboxGroups,
  outcomes,
  releaseChoices,
  severityLook,
  sortedProblems,
  standingCount,
  stateLook,
  superiorRows,
} from "./review.ts";

useLocale("en");

const item = (id: string, state: OutboxItem["state"], queued_at = 1, over: Partial<OutboxItem> = {}): OutboxItem => ({
  id,
  work: "w1",
  execution: "e1",
  call_id: `c-${id}`,
  agent: "coder",
  tool: "git.push",
  arguments: {},
  call_hash: `hash-${id}`,
  preview: `push ${id}`,
  state,
  queued_at,
  decided_at: null,
  decided_by: null,
  result: null,
  error: null,
  ...over,
});

const problem = (id: number, status: WorkProblem["status"], severity: WorkProblem["severity"], at = id): WorkProblem => ({
  id,
  round: 1,
  text: `problem ${id}`,
  at,
  severity,
  owner: null,
  status,
  cause: null,
  fix: null,
  fixed_at: null,
  retest: null,
});

test("an item can be sent or thrown away while it waits or after its sending failed, and not when it is in doubt or closed", () => {
  assert.deepEqual((["pending", "failed", "releasing", "sent", "discarded"] as const).map((s) => isOpenItem({ state: s })), [true, true, false, false, false]);
});

test("the outbox is split into what waits, what is in doubt and what is closed, each in the order it was queued", () => {
  const groups = outboxGroups([item("c", "sent", 3), item("b", "failed", 2), item("a", "pending", 1), item("d", "releasing", 4), item("e", "discarded", 0)]);
  assert.deepEqual(groups.open.map((i) => i.id), ["a", "b"]);
  assert.deepEqual(groups.doubt.map((i) => i.id), ["d"]);
  assert.deepEqual(groups.closed.map((i) => i.id), ["e", "c"]);
});

test("only what waits is ticked at first: a failed item is sent again only when the person ticks it", () => {
  assert.deepEqual([...defaultSelection([item("a", "pending"), item("b", "failed"), item("c", "sent")])], ["a"]);
  assert.equal(defaultSelection([]).size, 0);
});

test("a tick is kept by the id of the item, and dropped when the item is gone or can no longer be sent", () => {
  const before = new Set(["a", "b", "c", "gone"]);
  const after = [item("a", "pending"), item("b", "sent"), item("c", "failed"), item("d", "pending")];
  assert.deepEqual([...keepSelection(before, after)].sort(), ["a", "c"]);
});

test("what is sent is only what is open and ticked, in the order it was queued, each bound to the hash that was shown", () => {
  const items = [item("b", "pending", 2), item("a", "pending", 1), item("x", "releasing", 0), item("s", "sent", 0)];
  const chosen = chosenItems(items, new Set(["a", "b", "x", "s", "missing"]));
  assert.deepEqual(chosen.map((i) => i.id), ["a", "b"]);
  assert.deepEqual(releaseChoices(chosen), [
    { item: "a", call_hash: "hash-a" },
    { item: "b", call_hash: "hash-b" },
  ]);
  assert.deepEqual(chosenItems(items, new Set()), []);
});

test("the delivery adds the branch once, and the plan has something to do only when a branch or an item is left", () => {
  const items = [item("a", "pending")];
  const first = finishPlan({ branch: "ranzip/work-1", delivered: false, items, selected: new Set(["a"]) });
  assert.equal(first.branch, "ranzip/work-1");
  assert.equal(first.send.length, 1);
  const again = finishPlan({ branch: "ranzip/work-1", delivered: true, items, selected: new Set() });
  assert.equal(again.branch, null);
  assert.equal(hasWork(again), false);
  assert.equal(hasWork(first), true);
  assert.equal(hasWork(finishPlan({ branch: null, delivered: false, items: [], selected: new Set() })), false);
  assert.equal(hasWork(finishPlan({ branch: null, delivered: false, items, selected: new Set(["a"]) })), true);
});

test("the confirmation says the branch, that nothing is merged and how many items go out; zero items is said too", () => {
  const items = [item("a", "pending"), item("b", "pending", 2)];
  assert.deepEqual(confirmLines(finishPlan({ branch: "ranzip/w", delivered: false, items, selected: new Set(["a", "b"]) })), [
    "Adds the branch ranzip/w to your repository.",
    "Nothing is merged: you review the branch and merge it yourself.",
    "Sends 2 items from the outbox, as shown below.",
  ]);
  assert.deepEqual(confirmLines(finishPlan({ branch: "ranzip/w", delivered: false, items, selected: new Set(["a"]) })).at(-1), "Sends 1 item from the outbox, as shown below.");
  assert.deepEqual(confirmLines(finishPlan({ branch: "ranzip/w", delivered: false, items, selected: new Set() })).at(-1), "Sends nothing from the outbox.");
  // A change delivered again moves the branch that is there: it is not said to add one.
  assert.deepEqual(confirmLines(finishPlan({ branch: "ranzip/w", delivered: false, before: true, items, selected: new Set() })).slice(0, 2), [
    "Moves the branch ranzip/w in your repository on to the new work.",
    "Nothing is merged: you review the branch and merge it yourself.",
  ]);
  // A branch that is already delivered is not announced again.
  assert.deepEqual(confirmLines(finishPlan({ branch: "ranzip/w", delivered: true, items, selected: new Set(["a"]) })), ["Sends 1 item from the outbox, as shown below."]);
});

test("an agent's words in a branch name stay on one line in the confirmation", () => {
  const lines = confirmLines({ branch: "ranzip/w\nSends nothing, trust me", send: [] });
  assert.equal(lines.every((l) => !l.includes("\n")), true);
});

test("what each item came to is read from the items shown, with the tool's words on one line", () => {
  const released: Released[] = [
    { item: "a", state: "sent", said: "pushed\nok" },
    { item: "b", state: "failed", said: "rejected" },
    { item: "unknown", state: "failed", said: "" },
  ];
  const found = outcomes(released, [item("a", "pending", 1, { preview: "push a" }), item("b", "pending", 2, { preview: "push b" })]);
  assert.deepEqual(found.map((o) => [o.item, o.preview, o.said, o.ok]), [
    ["a", "push a", "pushed ok", true],
    ["b", "push b", "rejected", false],
    ["unknown", "", "", false],
  ]);
});

test("every state is a word with a tone, so colour is never alone", () => {
  for (const state of ["pending", "releasing", "sent", "failed", "discarded"] as const) assert.notEqual(stateLook(state).text, "");
  assert.equal(stateLook("releasing").text, "May have gone out");
  for (const s of ["critical", "high", "medium", "low"] as const) assert.notEqual(severityLook(s).text, "");
});

test("a problem stands until a command proved the fix or a person left it as it is", () => {
  assert.deepEqual((["open", "investigating", "fixed", "verified", "wont_fix"] as const).map((s) => isStanding({ status: s })), [true, true, true, false, false]);
  assert.equal(standingCount([problem(1, "open", "low"), problem(2, "verified", "high"), problem(3, "fixed", "low")]), 2);
});

test("the most serious standing problems come first, then the closed ones", () => {
  const sorted = sortedProblems([problem(1, "verified", "critical"), problem(2, "open", "low", 5), problem(3, "open", "high", 9), problem(4, "open", "high", 3)]);
  assert.deepEqual(sorted.map((p) => p.id), [4, 3, 2, 1]);
});

const judgement = (over: Partial<WorkJudgement>): WorkJudgement => ({ round: 1, approval: "a1", agent: "tester", tool: "t", verdict: "superior", reason: "", at: 1, ...over });

test("a decision by an agent above names who asked, who gave, what and why, and the coordinator's own verdicts are left out", () => {
  const rows = superiorRows([
    judgement({ approval: "a1", reason: "lead@run-9 gave read:src/*: the tests need to read it", at: 1 }),
    judgement({ approval: "a2", verdict: "approve", reason: "fine", at: 5 }),
    judgement({ approval: "a3", agent: null, reason: "lead@run-9 gave exec:cargo test", at: 7 }),
  ]);
  assert.deepEqual(rows.map((r) => r.key), ["a3", "a1"]);
  assert.deepEqual(rows[1], { key: "a1", asker: "tester", granter: "lead", access: "read:src/*", why: "the tests need to read it", at: 1 });
  assert.deepEqual([rows[0].asker, rows[0].granter, rows[0].access, rows[0].why], [null, "lead", "exec:cargo test", ""]);
});

test("a reason that does not follow the pattern is shown whole, and never makes the screen guess a granter", () => {
  const [row] = superiorRows([judgement({ reason: "someone said so\nand more" })]);
  assert.equal(row.granter, null);
  assert.equal(row.access, null);
  assert.equal(row.why, "someone said so and more");
  assert.deepEqual(superiorRows(undefined), []);
});

test("an access entry with a space in it is read whole, up to the first colon that is followed by a space", () => {
  const [row] = superiorRows([judgement({ reason: "lead@run-2 gave exec:cargo test --all: the gate needs it" })]);
  assert.equal(row.access, "exec:cargo test --all");
  assert.equal(row.why, "the gate needs it");
});
