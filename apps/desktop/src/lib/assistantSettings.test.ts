import assert from "node:assert/strict";
import { test } from "node:test";

import { assistantCostLimit, costToMicros, microsToCost, stepsFrom } from "./assistantSettings.ts";

test("a cost limit typed in dollars becomes millionths of a dollar, and empty means no limit", () => {
  assert.equal(costToMicros(""), null);
  assert.equal(costToMicros("   "), null);
  assert.equal(costToMicros("0.5"), 500_000);
  assert.equal(costToMicros("2"), 2_000_000);
  assert.equal(costToMicros("1,25"), 1_250_000);
  assert.equal(costToMicros("$0.05"), 50_000);
  assert.equal(costToMicros("0.000001"), 1);
});

test("what is not a price above zero is refused, not turned into something", () => {
  for (const bad of ["0", "-1", "abc", "1.2.3", "1e3", "NaN", "Infinity", "0.0000001", "99999999999999999999"]) {
    assert.equal(costToMicros(bad), undefined, bad);
  }
});

test("a stored limit is shown as the person would type it", () => {
  assert.equal(microsToCost(null), "");
  assert.equal(microsToCost(500_000), "0.5");
  assert.equal(microsToCost(2_000_000), "2");
  assert.equal(microsToCost(1), "0.000001");
  assert.equal(costToMicros(microsToCost(1_234_567)), 1_234_567);
});

test("a price is read the way a person writes it, and no other way", () => {
  assert.equal(costToMicros("10"), 10_000_000);
  assert.equal(costToMicros("007"), 7_000_000);
  assert.equal(costToMicros("1."), undefined);
  assert.equal(costToMicros(".5"), undefined);
  assert.equal(costToMicros("+1"), undefined);
  assert.equal(costToMicros("1 5"), undefined);
  assert.equal(costToMicros("1,000.5"), undefined);
  for (const micros of [10_000_000, 100_000_000, 123_456, 5]) assert.equal(costToMicros(microsToCost(micros)), micros, String(micros));
  assert.equal(microsToCost(10_000_000), "10");
  assert.equal(microsToCost(100_000_000), "100");
});

test("the number of steps is a whole number from 1 to 100, as the backend allows", () => {
  assert.equal(stepsFrom("30"), 30);
  assert.equal(stepsFrom(" 7 "), 7);
  for (const bad of ["", "0", "101", "2.5", "-3", "ten", "1e1"]) assert.equal(stepsFrom(bad), undefined, bad);
});

test("the default limit holds until the person chooses no limit", () => {
  assert.equal(assistantCostLimit({ max_cost_micros: null, no_cost_limit: false }), 500_000);
  assert.equal(assistantCostLimit({ max_cost_micros: null, no_cost_limit: true }), null);
  assert.equal(assistantCostLimit({ max_cost_micros: 100_000, no_cost_limit: false }), 100_000);
});
