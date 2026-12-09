import assert from "node:assert/strict";
import { test } from "node:test";

import { DEFAULT_POLICY, type WorkStructure } from "./api.ts";
import { arrangementNotes, classLabel, classTone, draftOf, memberRows, percent, policyOf, rankLabel, rateTone } from "./allocation.ts";

test("a policy that nobody touched shows as the default and goes back the same", () => {
  const draft = draftOf(undefined);
  assert.deepEqual([draft.enabled, draft.maxClass, draft.cap, draft.escalation, draft.maxEscalations], [true, "advanced", "", true, "2"]);
  const back = policyOf(draft);
  assert.ok("policy" in back);
  assert.deepEqual(back.policy, { ...DEFAULT_POLICY, advanced_weekly_cap_micros: null, class_models: {} });
});

test("a cap in dollars becomes millionths, and what makes no sense says why", () => {
  const draft = draftOf({ ...DEFAULT_POLICY, advanced_weekly_cap_micros: 12_500_000 });
  assert.equal(draft.cap, "12.5");
  const next = policyOf({ ...draft, cap: "$40" });
  assert.ok("policy" in next && next.policy.advanced_weekly_cap_micros === 40_000_000);
  assert.ok("problem" in policyOf({ ...draft, cap: "forty" }));
  assert.ok("problem" in policyOf({ ...draft, cap: "-3" }));
  for (const tries of ["5", "-1", "1.5", "", "two"]) assert.ok("problem" in policyOf({ ...draft, maxEscalations: tries }), tries);
  const ok = policyOf({ ...draft, maxEscalations: "0", escalation: false });
  assert.ok("policy" in ok && ok.policy.max_escalations === 0 && !ok.policy.escalation);
});

test("models are listed by class, several to a line, and one model is in one class only", () => {
  const draft = draftOf(undefined);
  const set = policyOf({ ...draft, models: { economy: "a/small, a/tiny", standard: "", advanced: "a/big\n" } });
  assert.ok("policy" in set);
  assert.deepEqual(set.policy.class_models, { economy: ["a/small", "a/tiny"], advanced: ["a/big"] });
  const twice = policyOf({ ...draft, models: { economy: "a/small", standard: "a/small", advanced: "" } });
  assert.ok("problem" in twice && twice.problem === "allocation.problem.twoClasses");
  assert.equal(draftOf(set.policy).models.economy, "a/small, a/tiny");
});

test("ranks and classes have words, and the class tone never stands alone", () => {
  assert.equal(rankLabel("strategic"), "Strategic");
  assert.equal(classLabel("advanced"), "Advanced");
  assert.deepEqual([classTone("economy"), classTone("standard"), classTone("advanced")], ["muted", "info", "accent"]);
  assert.equal(percent(0.934), "93%");
  assert.equal(percent(7), "100%");
  assert.deepEqual([rateTone(0.95), rateTone(0.85), rateTone(0.4)], ["ok", "info", "warn"]);
});

test("the members of a piece of work stand under who they report to, with what each has to do", () => {
  const structure: WorkStructure = {
    derived: false,
    members: [
      { agent: "tester", rank: "operational", reports_to: "coder" },
      { agent: "coder", rank: "specialist", class: "standard", responsibility: "Writes it." },
      { agent: "lead", rank: "strategic" },
      { agent: "reviewer", rank: "specialist", reports_to: "ghost" },
    ],
  };
  const rows = memberRows(structure, [
    { owner: "coder", status: "doing" },
    { owner: "coder", status: "done" },
    { owner: "coder", status: "done" },
    { owner: "tester", status: "blocked" },
    { owner: null, status: "todo" },
  ]);
  assert.deepEqual(rows.map((r) => [r.agent, r.depth]), [["coder", 0], ["tester", 1], ["lead", 0], ["reviewer", 0]]);
  assert.deepEqual([rows[0].doing, rows[0].done, rows[0].blocked, rows[0].class], [1, 2, 0, "standard"]);
  assert.equal(rows[1].blocked, 1);
  assert.equal(rows[3].boss, "ghost");
});

test("a chain that loops is shown once, not twice or forever, and not lost", () => {
  const structure: WorkStructure = { derived: true, members: [{ agent: "a", rank: "specialist", reports_to: "b" }, { agent: "b", rank: "specialist", reports_to: "a" }] };
  assert.deepEqual(memberRows(structure, []).map((r) => [r.agent, r.depth]), [["a", 0], ["b", 0]]);
});

test("a cap the form would not take is kept while it is not touched, and a tries field that is off is not asked about", () => {
  const stored = { ...DEFAULT_POLICY, advanced_weekly_cap_micros: 250_000_000_000, max_escalations: 3 };
  const same = policyOf(draftOf(stored), stored);
  assert.ok("policy" in same && same.policy.advanced_weekly_cap_micros === 250_000_000_000);
  assert.ok("problem" in policyOf({ ...draftOf(stored), cap: "260000" }, stored));
  const off = policyOf({ ...draftOf(stored), escalation: false, maxEscalations: "" }, stored);
  assert.ok("policy" in off && off.policy.max_escalations === 3 && !off.policy.escalation);
  assert.ok("problem" in policyOf({ ...draftOf(stored), maxEscalations: "0x2" }, stored));
});

test("only the lines about the arrangement are read from the journal", () => {
  const notes = arrangementNotes([
    { seq: 1, at: 1, kind: "round_started", text: "Round 1 started." },
    { seq: 2, at: 2, kind: "organised", text: "3 members arranged (coder is now standard)." },
  ]);
  assert.deepEqual(notes, [{ seq: 2, at: 2, text: "3 members arranged (coder is now standard)." }]);
});
