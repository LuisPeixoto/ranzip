import assert from "node:assert/strict";
import { test } from "node:test";

import {
  type Lists,
  exceptionOf,
  folders,
  levelOf,
  resources,
  serverState,
  settle,
  withException,
  withFolder,
  withLevel,
  withServer,
  withTool,
  without,
  withoutFolder,
} from "./access.ts";

const KNOWN = ["clock.now", "scratch.read", "scratch.write", "workspace.list", "workspace.read", "workspace.search", "workspace.write", "workspace.edit", "mcp.desk.get", "mcp.desk.comment", "mcp.wiki.read"];
const DESK = ["mcp.desk.get", "mcp.desk.comment"];
const spec = (over: Partial<Lists> = {}): Lists => ({ tools: ["clock.now"], access: [], ...over });
const same = (a: Lists, b: Lists) => assert.equal(JSON.stringify(a), JSON.stringify(b));

test("a server is given whole, in part or not at all", () => {
  assert.equal(serverState(spec(), "desk", DESK), "none");
  assert.equal(serverState(spec({ access: ["mcp:desk"] }), "desk", DESK), "all");
  assert.equal(serverState(spec({ tools: ["mcp.*"] }), "desk", DESK), "all");
  assert.equal(serverState(spec({ tools: ["mcp.desk.get"] }), "desk", DESK), "some");
  assert.equal(serverState(spec({ tools: ["mcp.desk.gone"] }), "desk", []), "some");
});

test("turning a server on and off again leaves the definition as it was", () => {
  const before = spec();
  const on = withServer(before, "desk", true, ["desk", "wiki"]);
  assert.deepEqual(on.access, ["mcp:desk"]);
  same(settle(withServer(on, "desk", false, ["desk", "wiki"]), before), before);
});

test("taking a server from a wider pattern keeps the others", () => {
  assert.deepEqual(withServer(spec({ tools: ["mcp.*"] }), "desk", false, ["desk", "wiki"]).tools, ["mcp.wiki.*"]);
});

test("taking one tool from a whole server lists the rest by name", () => {
  const next = withTool(spec({ access: ["mcp:desk"] }), "mcp.desk.comment", false, KNOWN);
  assert.deepEqual([next.tools, next.access], [["clock.now", "mcp.desk.get"], []]);
  assert.equal(serverState(next, "desk", DESK), "some");
});

test("taking one tool from a prefix keeps what else it gave, and giving a tool twice adds nothing", () => {
  assert.deepEqual(withTool(spec({ tools: ["scratch.*"] }), "scratch.write", false, KNOWN).tools, ["scratch.read"]);
  const given = spec({ tools: ["scratch.*"] });
  assert.equal(withTool(given, "scratch.read", true, KNOWN), given);
});

test("a chosen level and an exception are written, and going back leaves no trace", () => {
  const before = spec();
  assert.equal(levelOf(before), "careful");
  assert.equal(withException(before, "clock.now", "level"), before);
  let next = withException(before, "mcp.desk.get", "never");
  assert.deepEqual(next.permissions, { level: "careful", always_ask: [], always_allow: [], never: ["mcp.desk.get"] });
  assert.deepEqual(settle(next, before).permissions, { level: "careful", never: ["mcp.desk.get"] });
  same(settle(withException(next, "mcp.desk.get", "level"), before), before);
  next = withLevel(withLevel(before, "trusted"), "careful");
  same(settle(next, before), before);
});

test("permissions that were saved are kept, even when they say careful", () => {
  const before = spec({ permissions: { level: "careful" } });
  same(settle(withLevel(withLevel(before, "trusted"), "careful"), before), before);
});

test("the stronger exception wins, and a wider pattern is named", () => {
  const s = spec({ permissions: { level: "careful", always_allow: ["mcp.desk.get"], never: ["mcp.desk.*"] } });
  assert.deepEqual(exceptionOf(s, "mcp.desk.get"), { value: "never", by: "mcp.desk.*" });
  assert.deepEqual(exceptionOf(s, "clock.now"), { value: "level", by: null });
});

test("the order of entries that did not change is the saved one", () => {
  const before = spec({ tools: ["clock.now", "scratch.read"] });
  const next = withTool(withTool(before, "clock.now", false, KNOWN), "clock.now", true, KNOWN);
  assert.deepEqual(next.tools, ["scratch.read", "clock.now"]);
  same(settle(next, before), before);
});

test("a folder brings the tools that reach it and takes them when the last one goes", () => {
  const before = spec();
  const read = withFolder(before, "docs/*", false, KNOWN);
  assert.deepEqual([read.access, read.tools], [["read:docs/*"], ["clock.now", "workspace.list", "workspace.read", "workspace.search"]]);
  const both = withFolder(read, "reports/*", true, KNOWN);
  assert.deepEqual(folders(both), [{ pattern: "docs/*", write: false }, { pattern: "reports/*", write: true }]);
  assert.ok(both.tools.includes("workspace.write") && both.tools.includes("workspace.edit"));
  const one = withoutFolder(both, "reports/*", KNOWN);
  assert.ok(!one.tools.includes("workspace.write") && !one.tools.includes("workspace.edit") && one.tools.includes("workspace.read"));
  same(settle(withoutFolder(one, "docs/*", KNOWN), before), before);
});

test("resources are read from the entries of their family, and one entry can be taken out", () => {
  const s = spec({ access: ["git:main", "git-push:origin/main", "db:prod:write"] });
  assert.deepEqual(resources(s, "git"), [{ entry: "git:main", name: "main", write: false }]);
  assert.deepEqual(resources(s, "db"), [{ entry: "db:prod:write", name: "prod", write: true }]);
  assert.deepEqual(without(s, "access", "git:main").access, ["git-push:origin/main", "db:prod:write"]);
});
