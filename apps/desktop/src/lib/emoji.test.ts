import assert from "node:assert/strict";
import { test } from "node:test";

import { FACES, searchFaces, typedFace } from "./emoji.ts";
import { en } from "./i18n/messages.en.ts";

const words = (key: string) => (en as Record<string, string>)[key] ?? "";

test("every face has its own words, and none is offered twice", () => {
  assert.equal(new Set(FACES.map(([face]) => face)).size, FACES.length);
  for (const [face, key] of FACES) assert.ok(words(key).length > 0 && [...face].length <= 8, face);
});

test("a search matches the start of any word, and every word typed", () => {
  assert.deepEqual(searchFaces("", words).length, FACES.length);
  assert.ok(searchFaces("rob", words).includes("🤖"));
  assert.ok(searchFaces("SQL", words).includes("🗄️"));
  assert.deepEqual(searchFaces("bug triage", words), ["🐞"]);
  assert.deepEqual(searchFaces("🦊", words), ["🦊"]);
  assert.deepEqual(searchFaces("zzzz", words), []);
});

test("what is typed gives one whole face, however many parts it is made of", () => {
  assert.equal(typedFace(" 🦊 and more"), "🦊");
  assert.equal(typedFace("👨‍👩‍👧‍👦"), "👨‍👩‍👧‍👦");
  assert.equal(typedFace("🏳️‍🌈"), "🏳️‍🌈");
  assert.equal(typedFace("Q"), "Q");
  assert.equal(typedFace("   "), null);
  assert.equal(typedFace(`e${"\u0301".repeat(20)}`), null);
});
