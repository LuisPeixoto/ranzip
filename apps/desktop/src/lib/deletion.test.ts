import assert from "node:assert/strict";
import { test } from "node:test";

import { agentSummary, eraseSummary, providerSummary, workflowSummary } from "./deletion.ts";

test("a deletion says what went and, once for each reason, why the rest stayed", () => {
  assert.deepEqual(eraseSummary({ deleted: ["a"], records: 1, kept: [] }), { done: "Deleted 1 run", left: null });
  const mixed = eraseSummary({
    deleted: ["a", "b"],
    records: 5,
    kept: [
      { id: "c", why: "task" },
      { id: "d", why: "task" },
      { id: "e", why: "active" },
    ],
  });
  assert.equal(mixed.done, "Deleted 2 runs");
  assert.equal(mixed.left, "3 runs were left: a task still counts it as its run in progress; it is still going");
});

test("what was forgotten with the runs is said too", () => {
  assert.equal(eraseSummary({ deleted: ["a"], records: 1, kept: [], forgotten: 2 }).done, "Deleted 1 run and forgot 2 memories");
});

test("nothing deleted claims nothing", () => {
  assert.deepEqual(eraseSummary({ deleted: [], records: 0, kept: [{ id: "x", why: "missing" }] }), {
    done: null,
    left: "1 run was left: there is no such run",
  });
});

const nothingElse = { built_in: false, accounts: [], key: false, routes_changed: [], routes_removed: [], aliases_removed: [], agents: [], embeddings: false };

test("removing a provider names what goes with it and who uses it", () => {
  const plain = providerSummary(nothingElse);
  assert.deepEqual(plain.gone, ["The provider and its settings in providers.toml"]);
  assert.equal(plain.warning, null);
  const busy = providerSummary({ ...nothingElse, built_in: true, accounts: ["work", "ci"], key: true, aliases_removed: ["cheap"], agents: ["Writer"], embeddings: true });
  assert.equal(busy.gone[0], "The provider, until you bring it back from Add provider");
  assert.ok(busy.gone.includes("2 accounts and their secrets: work, ci"), busy.gone.join("; "));
  assert.ok(busy.gone.includes("Aliases: cheap"));
  assert.match(busy.warning ?? "", /^1 agent uses it: Writer\./);
  assert.match(busy.warning ?? "", /search by meaning/);
});


const unused = { teams: [], workflows: [], delegators: [], worker: false, reports: [], leads: null, conversations: 0, running: 0, memories: 0 };

test("an agent's conversations and memory are kept until the person ticks them", () => {
  const uses = { ...unused, conversations: 2, memories: 1 };
  const kept = agentSummary(uses, { conversations: false, memory: false });
  assert.deepEqual(kept.gone, ["The agent, all its versions and evaluation cases"]);
  assert.ok(kept.kept.includes("Its 2 conversations") && kept.kept.includes("The 1 memory of its own"));
  assert.equal(kept.warning, null);
  const both = agentSummary(uses, { conversations: true, memory: true });
  assert.ok(both.gone.includes("Its 2 conversations") && both.gone.includes("The 1 memory of its own"));
  assert.deepEqual(both.kept, ["What its runs cost, so spend and budgets stay as they were"]);
});

test("where an agent is used is said before it goes", () => {
  const said = agentSummary(
    { ...unused, teams: ["Desk"], workflows: ["digest"], delegators: ["editor"], worker: true, conversations: 1, running: 1 },
    { conversations: true, memory: false },
  );
  assert.equal(said.blocked, false);
  assert.ok(said.gone.includes("Its place in the organisation"));
  for (const part of ["Teams that include it: Desk.", "digest", "Agents that may ask it: editor.", "still going"]) assert.ok(said.warning?.includes(part), part);
});

test("an agent somebody answers to cannot go yet", () => {
  const reports = agentSummary({ ...unused, worker: true, reports: ["junior"] }, { conversations: false, memory: false });
  assert.deepEqual([reports.blocked, reports.gone, reports.kept], [true, [], []]);
  assert.ok(reports.warning?.includes("junior"));
  assert.ok(agentSummary({ ...unused, worker: true, leads: "operations" }, { conversations: false, memory: false }).warning?.includes("operations"));
});

test("a workflow says its runs, who names it and what stays", () => {
  const said = workflowSummary({ runs: 3, active: 1, used_by: ["nightly"] });
  assert.ok(said.gone.includes("Its 3 runs and what they did"));
  assert.ok(said.warning?.includes("nightly") && said.warning.includes("stopped first"));
  assert.deepEqual(said.kept, ["What its runs cost, so spend stays as it was"]);
  assert.equal(workflowSummary({ runs: 0, active: 0, used_by: [] }).warning, null);
});
