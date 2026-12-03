import assert from "node:assert/strict";
import { test } from "node:test";

import { eraseSummary, providerSummary } from "./deletion.ts";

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

