import assert from "node:assert/strict";
import { test } from "node:test";
import { backend } from "./backend.en.ts";
import { said, useLocale } from "./index.ts";
import { recognize } from "./said.ts";

const fill = (template: string) => template.replace(/\{([A-Za-z_]\w*)\}/g, (_, name: string) => `‹${name}›`);

test("every sentence of the backend is recognised as itself once filled in, so none is shadowed by a looser one", () => {
  const confused = Object.entries(backend).flatMap(([key, template]) => {
    const found = recognize(fill(template));
    if (found?.key === key) return [];
    return [`${template}  ->  ${found ? backend[found.key] : "(not recognised)"}`];
  });
  assert.deepEqual(confused, []);
});

test("the values of a sentence are taken from it whole", () => {
  const found = recognize("The skill has more than 200 files.");
  assert.ok(found);
  assert.deepEqual(Object.values(found.args), ["200"]);
});

test("what is not a sentence of the backend is left as it is, in any language", () => {
  assert.equal(recognize("my-agent"), null);
  assert.equal(recognize("connection refused (os error 61)"), null);
  useLocale("en-XA");
  assert.equal(said("connection refused (os error 61)"), "connection refused (os error 61)");
  useLocale("en");
});

test("English is shown exactly as the backend wrote it, and another language writes it its own way", () => {
  const sentence = "The skill has more than 200 files.";
  assert.equal(said(sentence), sentence);
  useLocale("en-XA");
  assert.match(said(sentence), /^\[.*200.*\]$/);
  useLocale("en");
});

test("a sentence inside another is said too", () => {
  useLocale("en-XA");
  const wrapped = said("Invalid request: The skill has more than 200 files.");
  assert.equal(wrapped.match(/\[/g)?.length, 2, wrapped);
  useLocale("en");
});
