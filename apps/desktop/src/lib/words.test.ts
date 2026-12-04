import assert from "node:assert/strict";
import { test } from "node:test";
import { elapsed } from "./format.ts";
import { useLocale } from "./i18n/index.ts";
import { endedWord, fileStatus, memoryKind, scopeWords } from "./words.ts";
import { missingWords } from "./workflow.ts";

test("the backend's identifiers are written as words, and one the screen does not know stays itself", () => {
  assert.equal(memoryKind("preference"), "preference");
  assert.equal(memoryKind("brand_new"), "brand_new");
  assert.equal(scopeWords("global"), "global");
  assert.equal(scopeWords("project:/work/app"), "project /work/app");
  assert.equal(scopeWords("conversation:01J"), "conversation 01J");
  assert.equal(scopeWords("agent:01K"), "agent 01K");
  assert.equal(scopeWords("elsewhere"), "elsewhere");
  assert.equal(fileStatus("skipped"), "skipped");
  assert.equal(endedWord("cancelled"), "cancelled");
  assert.equal(endedWord("paused"), "paused");
});

test("what a workflow lacks is named by its kind", () => {
  assert.equal(missingWords({ kind: "connection", name: "slack" }), "a slack connection");
  assert.equal(missingWords({ kind: "agent", name: "triage" }), "the agent triage");
  assert.equal(missingWords({ kind: "workflow", name: "weekly" }), "the workflow weekly");
});

test("how long something has been going is said without 'ago', so a sentence can hold it", () => {
  const now = 10_000_000_000;
  assert.equal(elapsed(now - 2_000, now), "2 s");
  assert.equal(elapsed(now - 90_000, now), "1 min");
  assert.equal(elapsed(now - 3 * 3_600_000, now), "3 h");
  assert.equal(elapsed(now - 50 * 3_600_000, now), "2 d");
  assert.equal(elapsed(now + 5_000, now), "0 s", "a clock a moment ahead is not a negative time");
});

test("the same words follow the active language", () => {
  useLocale("en-XA");
  assert.match(memoryKind("fact"), /^\[.*\]$/);
  useLocale("en");
});
