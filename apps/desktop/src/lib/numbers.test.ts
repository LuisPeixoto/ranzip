import assert from "node:assert/strict";
import { test } from "node:test";
import { formatsFor } from "./i18n/format.ts";
import { numberField, parseNumber } from "./numbers.ts";

test("an amount is read as the language writes it, and a lone separator is never taken for thousands", () => {
  assert.equal(parseNumber("12.50", "en"), 12.5);
  assert.equal(parseNumber("12,50", "pt-BR"), 12.5);
  assert.equal(parseNumber("12.50", "pt-BR"), 12.5, "two digits after a dot are cents, not a group");
  assert.equal(parseNumber("1.500", "pt-BR"), 1500);
  assert.equal(parseNumber("1.500,25", "pt-BR"), 1500.25);
  assert.equal(parseNumber("1,500", "en"), 1500);
  assert.equal(parseNumber("1.500", "en"), 1.5);
  assert.equal(parseNumber("1,5", "en"), 1.5);
  assert.equal(parseNumber("1.234,5", "es"), 1234.5);
  assert.equal(parseNumber("0,075", "pt-BR"), 0.075, "a leading zero is never a group");
  assert.equal(parseNumber("0.125", "en"), 0.125);
  assert.equal(parseNumber(",5", "pt-BR"), 0.5);
  assert.equal(parseNumber(" 40 ", "zh-CN"), 40);
  assert.equal(parseNumber("-3", "en"), -3);
});

test("nothing is nothing, and what is not a number says so", () => {
  assert.equal(parseNumber("", "en"), null);
  assert.equal(parseNumber("   ", "pt-BR"), null);
  for (const bad of ["ten", "1.2.3", "1,2,3", "12,50,", "--1", "1.50,5", "$"]) assert.ok(Number.isNaN(parseNumber(bad, "pt-BR")), bad);
});

test("a number put back in a field reads back the same", () => {
  for (const language of ["en", "pt-BR", "es", "zh-CN"]) {
    for (const value of [0.5, 12.5, 1500, 1500.25, 0.000125]) assert.equal(parseNumber(numberField(value, language), language), value, `${language} ${value}`);
  }
});

test("prices, dates and series follow the language", () => {
  assert.equal(formatsFor("en").price(3), "$3.00");
  assert.equal(formatsFor("en").series(["a", "b", "c"]), "a, b, c");
  assert.equal(formatsFor("zh-CN").series(["a", "b"]), "a、b");
  const endOfDay = Date.UTC(2026, 11, 31, 23, 59, 59, 999);
  assert.equal(formatsFor("en").date(endOfDay, true), "Dec 31, 2026", "an expiry date is the day that was chosen, in every time zone");
});
