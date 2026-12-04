import assert from "node:assert/strict";
import { test } from "node:test";
import { ANY_CATEGORY, categoriesOf, filterCatalogue } from "./catalogueFilter.ts";
import { said, useLocale } from "./i18n/index.ts";

const entries = [
  { name: "GitHub", summary: "Repositories and issues", category: "Code" },
  { name: "Notion", summary: "Pages", category: "Documents" },
];

test("every category shows every entry, in any language", () => {
  useLocale("en-XA");
  const local = entries.map((e) => ({ ...e, category: said(e.category), summary: said(e.summary) }));
  assert.equal(filterCatalogue(local, ANY_CATEGORY, "").length, 2, "the catalogue showed nothing outside English");
  assert.deepEqual(filterCatalogue(local, categoriesOf(local)[1], "").map((e) => e.name), ["Notion"]);
  useLocale("en");
});

test("words typed narrow a category", () => {
  assert.deepEqual(filterCatalogue(entries, "Code", "issues").map((e) => e.name), ["GitHub"]);
  assert.deepEqual(filterCatalogue(entries, ANY_CATEGORY, "  PAGES ").map((e) => e.name), ["Notion"]);
  assert.deepEqual(filterCatalogue(entries, "Documents", "issues"), []);
  assert.deepEqual(categoriesOf(entries), ["Code", "Documents"]);
});
