import assert from "node:assert/strict";
import { test } from "node:test";
import type { AgentSpec, MemoryRow, WaitingMemory } from "./api.ts";
import { learnedSince, modeOf, startOf, whyItWaits, withMode, withModel } from "./learning.ts";

const spec = { slug: "a" } as AgentSpec;
const row = (over: Partial<WaitingMemory>) => ({ scope: "agent:1", learned: true, created_at: 10, quote: null, replaced: [], ...over }) as WaitingMemory;

test("choosing off removes learning and another mode keeps the chosen model", () => {
  assert.equal(modeOf(spec), "off");
  const suggests = withModel(withMode(spec, "suggest"), "acme/small");
  assert.deepEqual(withMode(suggests, "automatic").learning, { mode: "automatic", model: "acme/small" });
  assert.deepEqual(withModel(suggests, "").learning, { mode: "suggest" });
  assert.equal("learning" in withMode(suggests, "off"), false);
  assert.equal(withModel(spec, "acme/small"), spec, "an agent that does not learn takes no model for it");
});

test("why something waits comes from what it replaces and from whether it quotes you", () => {
  assert.equal(whyItWaits(row({ replaced: ["old"], quote: "x" })), "replaces");
  assert.equal(whyItWaits(row({})), "words");
  assert.equal(whyItWaits(row({ quote: "as you said" })), "outside");
});

test("forgetting since a day takes only what that agent learned from that day on", () => {
  const rows: MemoryRow[] = [row({ created_at: 5 }), row({ created_at: 20 }), row({ created_at: 20, learned: false }), row({ created_at: 20, scope: "agent:2" })];
  assert.deepEqual(learnedSince(rows, "agent:1", 10), [rows[1]]);
});

test("only a real day has a start", () => {
  assert.equal(startOf("2026-12-04"), new Date(2026, 11, 4).getTime());
  for (const wrong of ["", "2026-13-01", "2026-02-30", "yesterday"]) assert.equal(startOf(wrong), null);
});
