import assert from "node:assert/strict";
import { test } from "node:test";

import { eraseSummary } from "./deletion.ts";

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
