import assert from "node:assert/strict";
import { test } from "node:test";

import type { ModelChoices } from "./api.ts";
import { draftModels, droppedLine } from "./draft.ts";

const choices = (over: Partial<ModelChoices>): ModelChoices => ({ aliases: [], routes: [], models: [], default: { Err: "none" }, local_only: false, ...over });

test("default comes first, then aliases, routes and models", () => {
  const found = draftModels(choices({ aliases: ["cheap", "default"], routes: ["main"], models: [{ reference: "a/b" } as ModelChoices["models"][number]] }));
  assert.deepEqual(found.map((m) => m.value), ["default", "cheap", "route:main", "a/b"]);
});

test("default is offered when it means something even without an alias, and not otherwise", () => {
  assert.deepEqual(draftModels(choices({ default: { Ok: "anthropic/x" } })).map((m) => m.value), ["default"]);
  assert.deepEqual(draftModels(choices({})), []);
  assert.deepEqual(draftModels(null), []);
});

test("what was left out is said in a sentence", () => {
  assert.match(droppedLine({ kind: "server", value: "payments" }), /payments/);
  assert.match(droppedLine({ kind: "site", value: "evil.example" }), /evil\.example/);
  assert.match(droppedLine({ kind: "level", value: "trusted" }), /never trusted/);
});
