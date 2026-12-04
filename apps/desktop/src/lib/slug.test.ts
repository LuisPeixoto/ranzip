import assert from "node:assert/strict";
import { test } from "node:test";

import { SLUG_MAX, slugOf, suggestSlug, validSlug } from "./slug.ts";

test("a short name is made from the display name", () => {
  assert.equal(slugOf("Revisão de Código  (v2)!"), "revisao-de-codigo-v2");
  assert.equal(slugOf("  --QA--  "), "qa");
  assert.equal(slugOf("日本"), "");
});

test("a long name is cut to the limit without ending in a hyphen", () => {
  const cut = slugOf(`${"a".repeat(SLUG_MAX - 1)} tail`);
  assert.equal(cut.length, SLUG_MAX - 1);
  assert.ok(validSlug(cut));
});

test("a taken name is numbered, within the limit", () => {
  assert.equal(suggestSlug("Writer", []), "writer");
  assert.equal(suggestSlug("Writer", ["writer", "writer-2"]), "writer-3");
  const long = "b".repeat(SLUG_MAX);
  const next = suggestSlug(long, [long]);
  assert.ok(next.length === SLUG_MAX && next.endsWith("-2") && validSlug(next));
});

test("only lowercase letters, digits and single hyphens are accepted", () => {
  for (const good of ["a", "qa-2"]) assert.ok(validSlug(good), good);
  for (const bad of ["", "A", "a b", "-a", "a-", "a--b", "é", "a".repeat(SLUG_MAX + 1)]) assert.ok(!validSlug(bad), bad);
});
