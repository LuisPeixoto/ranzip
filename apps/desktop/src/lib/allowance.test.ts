import assert from "node:assert/strict";
import { test } from "node:test";
import type { Allowance } from "./api.ts";
import { ACCESS_FAMILIES, LIMITS, OUTBOX_KINDS, accessChoices, addHost, outboxChoices, readForm, sameAllowance, toForm, toggled, validHost } from "./allowance.ts";
import { useLocale } from "./i18n/index.ts";

useLocale("en");

const base: Allowance = {
  max_cost_micros: 5_000_000,
  max_active_minutes: 60,
  max_rounds: 6,
  max_agents: 3,
  disk_mb: 2048,
  access: ["read", "write"],
  hosts: ["docs.rs"],
  outbox: ["git-push"],
  fetch_dependencies: true,
};

test("the form shows the ceiling and reads back to the same ceiling", () => {
  const form = toForm(base, "en");
  assert.deepEqual([form.money, form.minutes, form.rounds, form.agents, form.disk], ["5", "60", "6", "3", "2048"]);
  const read = readForm(form, "en");
  assert.deepEqual(read.allowance, base);
  assert.equal(read.errors, null);
});

test("the form does not share its lists with the ceiling it came from", () => {
  const form = toForm(base, "en");
  form.access.push("exec");
  assert.deepEqual(base.access, ["read", "write"]);
});

test("money is read the way the language writes it", () => {
  const form = { ...toForm(base, "pt-BR"), money: "2,5" };
  assert.equal(readForm(form, "pt-BR").allowance?.max_cost_micros, 2_500_000);
  assert.equal(readForm({ ...form, money: "1.500" }, "pt-BR").errors?.money !== undefined, true, "1.500 is fifteen hundred, which is past the limit");
});

test("each figure is refused next to its field when it is empty, fractional, zero or past its limit", () => {
  const form = toForm(base, "en");
  const bad = readForm({ ...form, money: "", minutes: "1.5", rounds: "0", agents: String(LIMITS.maxAgents + 1), disk: String(LIMITS.minDiskMb - 1) }, "en");
  assert.equal(bad.allowance, null);
  assert.deepEqual(Object.keys(bad.errors!).sort(), ["agents", "disk", "minutes", "money", "rounds"]);
  assert.equal(readForm({ ...form, money: "1001" }, "en").errors?.money !== undefined, true);
  assert.equal(readForm({ ...form, money: "abc" }, "en").errors?.money !== undefined, true);
  assert.equal(readForm({ ...form, minutes: String(LIMITS.maxActiveMinutes + 1) }, "en").errors?.minutes !== undefined, true);
  assert.equal(readForm({ ...form, disk: String(LIMITS.maxDiskMb + 1) }, "en").errors?.disk !== undefined, true);
});

test("the limits themselves are accepted", () => {
  const form = toForm(base, "en");
  const edge = { ...form, money: "1000", minutes: String(LIMITS.maxActiveMinutes), rounds: String(LIMITS.maxRounds), agents: String(LIMITS.maxAgents), disk: String(LIMITS.minDiskMb) };
  assert.equal(readForm(edge, "en").errors, null);
  assert.equal(readForm({ ...edge, disk: String(LIMITS.maxDiskMb), money: "0.000001" }, "en").errors, null);
});

test("a kind of access or of outgoing action the program does not know is refused, and so is a bad host", () => {
  const form = toForm(base, "en");
  assert.equal(readForm({ ...form, access: ["read", "root"] }, "en").errors?.access !== undefined, true);
  assert.equal(readForm({ ...form, outbox: ["email"] }, "en").errors?.outbox !== undefined, true);
  assert.match(readForm({ ...form, hosts: ["docs.rs", "*.evil.com"] }, "en").errors?.hosts ?? "", /\*\.evil\.com/);
});

test("a host is named in full: no wildcard, path, port, space or bare word", () => {
  for (const good of ["docs.rs", "crates.io", "static.crates.io"]) assert.equal(validHost(good), true, good);
  for (const bad of ["", "*.rs", "docs.rs/path", "docs.rs:443", "docs rs", "localhost", "a".repeat(250) + ".com", "https://docs.rs"]) assert.equal(validHost(bad), false, bad);
});

test("a host is added trimmed and in lower case, once, and the list is never past its limit", () => {
  assert.deepEqual(addHost(["docs.rs"], "  Crates.IO "), { hosts: ["docs.rs", "crates.io"], error: null });
  assert.match(addHost(["docs.rs"], "DOCS.rs").error ?? "", /already in the list/);
  assert.match(addHost([], "   ").error ?? "", /Type a website first/);
  assert.match(addHost([], "https://docs.rs").error ?? "", /not a website/);
  const full = Array.from({ length: LIMITS.maxEntries }, (_, i) => `h${i}.example.com`);
  const refused = addHost(full, "one.more.com");
  assert.equal(refused.hosts.length, LIMITS.maxEntries);
  assert.match(refused.error ?? "", /at most 64/);
});

test("ceilings are the same whatever order their lists are in, and different when anything else is", () => {
  assert.equal(sameAllowance(base, { ...base, access: ["write", "read"] }), true);
  assert.equal(sameAllowance(base, { ...base, access: ["read"] }), false);
  assert.equal(sameAllowance(base, { ...base, fetch_dependencies: false }), false);
  assert.equal(sameAllowance(base, { ...base, max_cost_micros: 1 }), false);
  assert.equal(sameAllowance(null, null), true);
  assert.equal(sameAllowance(base, null), false);
});

test("a tick adds or removes a value and keeps the order of the vocabulary", () => {
  assert.deepEqual(toggled(["write"], "read", true, ACCESS_FAMILIES), ["read", "write"]);
  assert.deepEqual(toggled(["read", "write"], "read", false, ACCESS_FAMILIES), ["write"]);
  assert.deepEqual(toggled(["read"], "read", true, ACCESS_FAMILIES), ["read"]);
  assert.deepEqual(toggled(["odd", "read"], "git", true, ACCESS_FAMILIES), ["read", "git", "odd"]);
});

test("every family and every kind has a name a person can read, and a sentence for the families", () => {
  assert.equal(accessChoices().length, ACCESS_FAMILIES.length);
  assert.equal(outboxChoices().length, OUTBOX_KINDS.length);
  for (const c of accessChoices()) assert.equal(c.label !== "" && c.hint !== "" && !c.label.includes("allowance."), true, c.value);
  for (const c of outboxChoices()) assert.equal(c.label !== "" && !c.label.includes("allowance."), true, c.value);
});
