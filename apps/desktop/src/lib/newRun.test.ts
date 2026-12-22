import assert from "node:assert/strict";
import { test } from "node:test";

import { noAi, canLimit, destination, grantSummary, homeTools, onByDefault, providerName } from "./newRun.ts";

const models = [
  { reference: "anthropic/claude-opus-5-5", local: false },
  { reference: "ollama/qwen3:32b", local: true },
];

test("no model at all means the built-in demo", () => {
  assert.deepEqual(destination("", null, models), { kind: "demo" });
  assert.deepEqual(destination("demo", "anthropic/claude-opus-5-5", models), { kind: "demo" });
});

test("a cloud model names the provider that receives the conversation", () => {
  assert.deepEqual(destination("", "anthropic/claude-opus-5-5", models), { kind: "cloud", provider: "anthropic" });
  assert.equal(providerName("anthropic"), "Anthropic");
  assert.equal(providerName("vllm-lab"), "vllm-lab");
});

test("a local model stays on this computer, chosen or by default", () => {
  assert.deepEqual(destination("ollama/qwen3:32b", "anthropic/claude-opus-5-5", models), { kind: "local", provider: "ollama" });
  assert.deepEqual(destination("", "ollama/other", models), { kind: "local", provider: "ollama" });
});

test("a route or an alias is routed, not guessed", () => {
  assert.deepEqual(destination("route:fast", null, models), { kind: "routed", name: "fast" });
  assert.deepEqual(destination("", "default", models), { kind: "routed", name: "default" });
});

test("the grants say how many ask first", () => {
  assert.deepEqual(grantSummary([{ requires_approval: true }, { requires_approval: false }, { requires_approval: false }]), { granted: 3, asks: 1 });
  assert.deepEqual(grantSummary([]), { granted: 0, asks: 0 });
});

test("a default budget is not put on a model with no known price", () => {
  const rows = [
    { reference: "a/priced", price_known: true, local: false },
    { reference: "a/unpriced", price_known: false, local: false },
    { reference: "ollama/free", price_known: false, local: true },
  ];
  assert.equal(canLimit("a/priced", null, rows), true);
  assert.equal(canLimit("a/unpriced", null, rows), false);
  assert.equal(canLimit("", "a/unpriced", rows), false);
  assert.equal(canLimit("ollama/free", null, rows), true);
  assert.equal(canLimit("", null, rows), true);
});

test("no AI is said only while the demonstration is all that answers", () => {
  assert.equal(noAi(null, []), true);
  assert.equal(noAi(null, [{ reference: "a/b", local: false, usable: false }]), true);
  assert.equal(noAi(null, [{ reference: "a/b", local: false, usable: true }]), false);
  assert.equal(noAi("a/b", [{ reference: "a/b", local: false, usable: false }]), false);
});

test("file and git tools start off, and everything else built in starts on", () => {
  for (const id of ["workspace.write", "workspace.read", "git.push", "git.commit"]) assert.equal(onByDefault(id), false, id);
  for (const id of ["time.now", "notes.put", "memory.remember"]) assert.equal(onByDefault(id), true, id);
});

test("a task started from Home gets no file or git tool and nothing from a connected server", () => {
  const tool = (id: string, kind?: string) => ({ id, source: kind ? { kind } : null });
  const granted = homeTools([tool("time.now"), tool("memory.remember", "memory"), tool("workspace.write"), tool("git.push", "builtin"), tool("tickets.create", "mcp"), tool("shop.query", "db")]);
  assert.deepEqual(granted, ["time.now", "memory.remember"]);
});
