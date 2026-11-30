import assert from "node:assert/strict";
import { test } from "node:test";

import type { ExecutionState } from "./api.ts";
import { inFilter, runningCount, startOfDay, usd } from "./shell.ts";

test("money reads like the design system: two decimals, four under a cent", () => {
  assert.equal(usd(9_800_000), "$9.80");
  assert.equal(usd(0), "$0.00");
  assert.equal(usd(4_200), "$0.0042");
  assert.equal(usd(10_000), "$0.01");
});

test("today starts at local midnight", () => {
  const now = new Date(2026, 10, 21, 15, 30).getTime();
  assert.equal(startOfDay(now), new Date(2026, 10, 21).getTime());
});

test("running means working: waiting for a person or paused is not running", () => {
  const states: ExecutionState[] = ["running", "waiting_for_children", "queued", "waiting_for_approval", "paused", "completed", "failed"];
  assert.equal(runningCount(states.map((state) => ({ state }))), 3);
});

test("filters split the runs into running, waiting for a person, and finished", () => {
  const of = (state: ExecutionState) => ({ state });
  assert.ok(inFilter(of("running"), "running"));
  assert.ok(!inFilter(of("waiting_for_approval"), "running"));
  assert.ok(inFilter(of("waiting_for_approval"), "waiting"));
  assert.ok(inFilter(of("paused"), "waiting"));
  assert.ok(inFilter(of("cancelled"), "finished"));
  assert.ok(inFilter(of("completed"), "all"));
});
