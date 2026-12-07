import assert from "node:assert/strict";
import { test } from "node:test";
import type { Envelope, WorkRow } from "./api.ts";
import { useLocale } from "./i18n/index.ts";
import { workItems } from "./inbox.ts";
import { asEnvelope } from "./plan.ts";
import {
  activityLook,
  envelopeChanges,
  isOpen,
  mergeCommand,
  meterTone,
  meters,
  minutes,
  nowLine,
  oneLine,
  share,
  waitingCount,
  widened,
  workActions,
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
