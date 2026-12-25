import assert from "node:assert/strict";
import { test } from "node:test";
import { keyLines, outputOf } from "./evidence-round.mjs";

test("a line that holds a key is named, and ordinary text is not", () => {
  const made = (prefix, length) => prefix + "a1".repeat(length);
  const text = ["# Report", `token ${made("sk-", 20)}`, "the task-based sketch of a desk", `Authorization: Bearer ${made("", 15)}`, made("ghp_", 20)].join("\n");
  assert.deepEqual(keyLines(text), [2, 4, 5]);
});

test("a command that says something is missing still gives its output, and any other failure is one", () => {
  const says = (code) => ["-e", `process.stdout.write("R1.1 unproved\\n"); process.exit(${code})`];
  assert.equal(outputOf(process.execPath, says(3), 3), "R1.1 unproved\n");
  assert.throws(() => outputOf(process.execPath, says(3)));
  assert.throws(() => outputOf(process.execPath, says(1), 3));
});
