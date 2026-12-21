import assert from "node:assert/strict";
import { test } from "node:test";

import { radioIndex } from "./radioKeys.ts";

test("the arrows go round and Home and End go to the ends", () => {
  assert.equal(radioIndex("ArrowRight", 2, 3), 0);
  assert.equal(radioIndex("ArrowUp", 0, 3), 2);
  assert.equal(radioIndex("Home", 2, 3), 0);
  assert.equal(radioIndex("End", 0, 3), 2);
  assert.equal(radioIndex("Enter", 0, 3), null);
});
