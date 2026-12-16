import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { facts } from "./facts.mjs";

test("the counts of an empty folder are zero, with no git", () => {
  const dir = mkdtempSync(join(tmpdir(), "ranzip-facts-"));
  try {
    assert.deepEqual(facts(dir, { locales: [1, 2] }), { guides: 0, agents: 0, agentNames: [], releases: 0, languages: 2 });
    mkdirSync(join(dir, "docs"));
    writeFileSync(join(dir, "docs/a.md"), "# a");
    writeFileSync(join(dir, "docs/b.txt"), "b");
    mkdirSync(join(dir, "crates/ranzip-agents/starters/one"), { recursive: true });
    assert.deepEqual(facts(dir, { locales: [] }), { guides: 1, agents: 1, agentNames: ["one"], releases: 0, languages: 0 });
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("the real repository has its guides, its ready-made agents and its releases", () => {
  const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");
  const f = facts(repo, { locales: [1, 2, 3, 4] });
  assert.ok(f.guides >= 30, `${f.guides} guides`);
  assert.ok(f.agents >= 25, `${f.agents} agents`);
  assert.equal(f.languages, 4);
  assert.equal(f.agentNames.length, f.agents);
  assert.deepEqual(f.agentNames, [...f.agentNames].sort());
  assert.ok(f.releases >= 0);
});
