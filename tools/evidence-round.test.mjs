import assert from "node:assert/strict";
import { test } from "node:test";
import { keyLines } from "./evidence-round.mjs";

test("a line that holds a key is named, and ordinary text is not", () => {
  const made = (prefix, length) => prefix + "a1".repeat(length);
  const text = ["# Report", `token ${made("sk-", 20)}`, "the task-based sketch of a desk", `Authorization: Bearer ${made("", 15)}`, made("ghp_", 20)].join("\n");
  assert.deepEqual(keyLines(text), [2, 4, 5]);
});
