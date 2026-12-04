import assert from "node:assert/strict";
import { test } from "node:test";

import { MAX_ZOOM, moved, payload, square, wholeCut } from "./crop.ts";

test("the whole cut is the largest square in the middle", () => {
  assert.deepEqual(square(400, 200, wholeCut(400, 200)), { x: 100, y: 0, side: 200 });
  assert.deepEqual(square(100, 300, wholeCut(100, 300)), { x: 0, y: 100, side: 100 });
});

test("zoom makes the square smaller, within limits", () => {
  assert.equal(square(400, 400, { zoom: 2, x: 200, y: 200 }).side, 200);
  assert.equal(square(400, 400, { zoom: 99, x: 200, y: 200 }).side, 400 / MAX_ZOOM);
  assert.equal(square(400, 400, { zoom: 0, x: 200, y: 200 }).side, 400);
});

test("a drag moves the picture with the pointer and stops at its edges", () => {
  const start = { zoom: 2, x: 200, y: 200 };
  // The preview is 200 wide and shows 200 picture pixels: dragging right shows what is to the left.
  assert.deepEqual(moved(400, 400, start, 50, -20, 200), { zoom: 2, x: 150, y: 220 });
  assert.deepEqual(moved(400, 400, start, 9_000, 9_000, 200), { zoom: 2, x: 100, y: 100 });
  // A drag back from an edge answers at once: the centre never ran past it.
  assert.equal(moved(400, 400, moved(400, 400, start, 9_000, 0, 200), -10, 0, 200).x, 110);
});

test("a data address is counted in the bytes it stands for", () => {
  for (const text of ["", "a", "ab", "abc", "abcd", "x".repeat(1000)]) {
    const address = `data:image/png;base64,${Buffer.from(text).toString("base64")}`;
    assert.equal(payload(address).bytes, text.length, text.slice(0, 8));
  }
});
