import assert from "node:assert/strict";
import { test } from "node:test";

import { EMPTY_HISTORY, HISTORY_LIMIT, type Place, canStep, step, visit } from "./history.ts";

const at = (view: string, id: string | null = null, more: Partial<Place> = {}): Place => ({ view, section: null, id, sub: null, tab: null, ...more });
const walk = (...places: Place[]) => places.reduce(visit, EMPTY_HISTORY);

test("going back and forward follows where the person was", () => {
  const history = walk(at("home"), at("runs"), at("runs", "a"));
  assert.equal(history.at, 2);
  const back = step(history, -1);
  assert.equal(back.entries[back.at].id, null);
  assert.equal(step(back, 1).at, 2);
  assert.ok(!canStep(history, 1));
  assert.equal(step(walk(at("home")), -1).at, 0);
});

test("arriving where one already is adds nothing and keeps the newest tab", () => {
  const history = walk(at("agents", "x", { tab: "chat" }), at("agents", "x", { tab: "skills" }));
  assert.equal(history.entries.length, 1);
  assert.equal(history.entries[0].tab, "skills");
});

test("going somewhere new from the middle drops what was ahead", () => {
  const back = step(walk(at("home"), at("runs"), at("settings")), -1);
  const next = visit(back, at("memory"));
  assert.deepEqual(next.entries.map((p) => p.view), ["home", "runs", "memory"]);
  assert.ok(!canStep(next, 1));
});

test("only the latest places are kept", () => {
  const history = walk(...Array.from({ length: HISTORY_LIMIT + 5 }, (_, i) => at("runs", String(i))));
  assert.equal(history.entries.length, HISTORY_LIMIT);
  assert.equal(history.at, HISTORY_LIMIT - 1);
  assert.equal(history.entries[0].id, "5");
});
