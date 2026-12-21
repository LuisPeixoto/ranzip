import assert from "node:assert/strict";
import { test } from "node:test";

import { dayStart, partOfDay, perDay } from "./home.ts";

const at = (day: number, hour: number) => new Date(2026, 4, day, hour).getTime();

test("runs are added into the day they were created, today last", () => {
  const runs = [{ created_at: at(10, 9) }, { created_at: at(10, 0) }, { created_at: at(9, 23) }, { created_at: at(1, 12) }];
  assert.deepEqual(perDay(runs, at(10, 15), 3, () => 1), [0, 1, 2]);
});

test("a day starts at local midnight", () => {
  assert.equal(dayStart(at(10, 15), 1), at(9, 0));
});

test("the greeting follows the hour", () => {
  assert.deepEqual([at(1, 8), at(1, 14), at(1, 23), at(1, 2)].map(partOfDay), ["morning", "afternoon", "evening", "evening"]);
});
