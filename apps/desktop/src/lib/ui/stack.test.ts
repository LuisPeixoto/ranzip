import assert from "node:assert/strict";
import { test } from "node:test";

import { place } from "./stack.ts";

test("only the dialog opened last is on top, and closing it gives the place back", () => {
  const [under, over] = [place(), place()];
  assert.ok(!under.isTop());
  under.enter();
  assert.ok(under.isTop());
  over.enter();
  assert.ok(over.isTop() && !under.isTop());
  over.leave();
  assert.ok(under.isTop() && !over.isTop());
  over.leave();
  under.leave();
  assert.ok(!under.isTop());
});
