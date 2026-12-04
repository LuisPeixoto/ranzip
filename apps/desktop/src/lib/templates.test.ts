import assert from "node:assert/strict";
import { test } from "node:test";

import { groupTemplates } from "./templates.ts";

const item = (name: string, category: "engineering" | "writing", description = "", skills: string[] = []) => ({ name, category, description, skills });
const all = [item("Code reviewer", "engineering", "Reviews a change", ["review-checklist"]), item("Bug triage", "engineering", "Sorts reports"), item("Writer", "writing", "Drafts text")];

test("templates keep their groups and their order", () => {
  const groups = groupTemplates(all, "", "all");
  assert.deepEqual(groups.map((g) => g.category), ["engineering", "writing"]);
  assert.deepEqual(groups[0].items.map((t) => t.name), ["Code reviewer", "Bug triage"]);
});

test("every word typed must be somewhere in the name, the description or a skill", () => {
  assert.deepEqual(groupTemplates(all, "REVIEW checklist", "all").flatMap((g) => g.items.map((t) => t.name)), ["Code reviewer"]);
  assert.deepEqual(groupTemplates(all, "sorts bug", "all").flatMap((g) => g.items.map((t) => t.name)), ["Bug triage"]);
  assert.deepEqual(groupTemplates(all, "nothing like this", "all"), []);
});

test("a kind of work narrows the list, together with the words", () => {
  assert.deepEqual(groupTemplates(all, "", "writing").map((g) => g.category), ["writing"]);
  assert.deepEqual(groupTemplates(all, "review", "writing"), []);
});
