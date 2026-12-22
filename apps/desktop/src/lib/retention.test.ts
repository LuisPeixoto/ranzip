import assert from "node:assert/strict";
import { test } from "node:test";

import { destroys } from "./retention.ts";

test("only a choice that would delete more than before is asked about", () => {
  const keep = { days: 90, mode: "delete" } as const;
  assert.ok(destroys(keep, { days: 30, mode: "delete" }));
  assert.ok(destroys({ days: 30, mode: "compact" }, { days: 30, mode: "delete" }));
  assert.ok(destroys({ days: null, mode: "delete" }, { days: 365, mode: "delete" }));
  assert.ok(!destroys(keep, { days: 365, mode: "delete" }));
  assert.ok(!destroys(keep, { days: null, mode: "delete" }));
  assert.ok(!destroys(null, { days: 30, mode: "compact" }));
});
