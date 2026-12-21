import assert from "node:assert/strict";
import { test } from "node:test";

import type { ModelRow } from "./api.ts";
import { modelPicks, stepped } from "./choices.ts";

const model = (reference: string, over: Partial<ModelRow> = {}): ModelRow => ({
  reference,
  name: reference,
  context_window: 1000,
  tools: true,
  vision: false,
  local: false,
  price_known: true,
  input_price: 1,
  output_price: 2,
  tier: 3,
  usable: true,
  ...over,
});

test("a step stays inside the bounds and adds up without binary noise", () => {
  assert.equal(stepped(0.2, 0.1, 0.1, 10), 0.3);
  assert.equal(stepped(100, 1, 1, 100), 100);
  assert.equal(stepped(1, -5, 1, 100), 1);
});

test("the picks are the free, the cheapest and the most capable, only among usable models", () => {
  const picks = modelPicks([
    model("a/unconnected", { usable: false, input_price: 0, output_price: 0 }),
    model("a/free", { input_price: 0, output_price: 0, tier: 1 }),
    model("a/cheap", { input_price: 0.1, output_price: 0.5, tier: 2 }),
    model("a/best", { input_price: 4, output_price: 20, tier: 5 }),
  ]);
  assert.deepEqual(picks.map((p) => [p.kind, p.model.reference]), [["free", "a/free"], ["cheap", "a/cheap"], ["capable", "a/best"]]);
});

test("nothing is called cheap, free or capable without the data for it", () => {
  assert.deepEqual(modelPicks([model("a/one", { price_known: false, input_price: null, output_price: null })]), []);
  const same = modelPicks([model("a/x"), model("a/y")]);
  assert.deepEqual(same.map((p) => p.kind), ["cheap"]);
});

test("a model on this computer is offered as such, never as free or cheap", () => {
  const picks = modelPicks([model("o/local", { local: true, price_known: false, input_price: null, output_price: null, tier: 0 })]);
  assert.deepEqual(picks.map((p) => p.kind), ["local"]);
});
