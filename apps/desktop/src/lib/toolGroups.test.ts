import assert from "node:assert/strict";
import { test } from "node:test";

import { groupOf, toolGroups } from "./toolGroups.ts";

test("a tool is put with its family, and what has none is general", () => {
  assert.equal(groupOf("workspace.read"), "files");
  assert.equal(groupOf("git.push"), "git");
  assert.equal(groupOf("clock.now"), "general");
});

test("only the groups with a tool are shown, and every tool is in exactly one", () => {
  const tools = [{ id: "git.log" }, { id: "clock.now" }, { id: "git.push" }];
  const groups = toolGroups(tools);
  assert.deepEqual(groups.map((g) => [g.group.id, g.tools.map((t) => t.id)]), [["git", ["git.log", "git.push"]], ["general", ["clock.now"]]]);
  assert.equal(groups.flatMap((g) => g.tools).length, tools.length);
});
