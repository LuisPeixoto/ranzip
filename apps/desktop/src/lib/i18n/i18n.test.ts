import assert from "node:assert/strict";
import { test } from "node:test";
import { detectLocale, fill, pseudo, pseudoCatalogue, render, segments } from "./core.ts";
import { formatsFor } from "./format.ts";
import { fmt, t, useLocale } from "./index.ts";

test("a message is filled in and a missing value shows instead of vanishing", () => {
  assert.equal(fill("Hello {name}, you have {n} new", { name: "Ana", n: 3 }), "Hello Ana, you have 3 new");
  assert.equal(fill("Hello {name}", {}), "Hello {name}");
  assert.equal(fill("Hello {name}", { name: null }), "Hello {name}");
  assert.equal(fill("No placeholders", { a: 1 }), "No placeholders");
});

test("plural forms follow the locale's own rules", () => {
  const tasks = { one: "{count} task", other: "{count} tasks" };
  assert.equal(render(tasks, "en", { count: 1 }), "1 task");
  assert.equal(render(tasks, "en", { count: 0 }), "0 tasks");
  assert.equal(render(tasks, "en", { count: 2 }), "2 tasks");
  // Polish has four forms; a message that only gives `one` and `other` still works there.
  assert.equal(render({ one: "{count} plik", few: "{count} pliki", many: "{count} plików", other: "{count} pliku" }, "pl", { count: 3 }), "3 pliki");
  assert.equal(render({ one: "{count} plik", other: "{count} plików" }, "pl", { count: 3 }), "3 plików");
  // No count, no plural.
  assert.equal(render(tasks, "en", {}), "{count} tasks");
});

test("the pseudo-locale is longer, accented and keeps its placeholders whole", () => {
  const out = pseudo("Open {name} now");
  assert.match(out, /^\[Øpéñ \{name\} ñöw·+\]$/);
  assert.ok(out.length > "Open {name} now".length * 1.3);
  const cat = pseudoCatalogue({ a: "Save", b: { one: "{count} run", other: "{count} runs" } });
  assert.match(cat.a as string, /^\[/);
  assert.match((cat.b as { other: string }).other, /\{count\}/);
});

test("a key that does not exist shows as itself, and the pseudo-locale can be switched on and off", () => {
  // @ts-expect-error: this key is not in the catalogue on purpose
  assert.equal(t("no.such.key"), "no.such.key");
  assert.equal(t("common.cancel"), "Cancel");
  useLocale("en-XA");
  assert.match(t("common.cancel"), /^\[Cáñçél·+\]$/);
  useLocale("en");
  assert.equal(t("common.cancel"), "Cancel");
});

test("money, numbers, lists, dates and times are formatted for the locale", () => {
  const f = formatsFor("en");
  assert.equal(f.usd(0), "$0.00");
  assert.equal(f.usd(1_234_000), "$1.23");
  assert.equal(f.usd(4_200), "$0.0042", "under a cent it shows four decimals");
  assert.equal(f.dollars(25), "$25");
  assert.equal(f.dollars(25.5), "$25.50");
  assert.equal(f.number(1234567), "1,234,567");
  assert.equal(f.percent(0.94), "94%");
  assert.equal(f.list(["a", "b", "c"]), "a, b and c");
  assert.equal(f.list(["a", "b"]), "a and b");
  assert.equal(f.list(["a"]), "a");
  assert.equal(f.list(["a", "b"], "disjunction"), "a or b");
  assert.equal(f.bytes(900), "900 B");
  assert.equal(f.bytes(2048), "2.0 KB");
  assert.equal(f.bytes(1536), "1.5 KB");
  assert.equal(f.usd2(9_800_000), "$9.80");
  assert.equal(f.usd4(4_200), "$0.0042");
  const noon = new Date(2026, 11, 12, 14, 5, 9);
  assert.equal(f.day(noon), "Dec 12");
  assert.equal(f.clock(noon), "14:05");
  assert.equal(f.clock(noon, true), "14:05:09");
  assert.equal(f.weekday(noon), "Sat");
  // Another language writes the same value its own way.
  assert.equal(formatsFor("de").number(1234567.5), "1.234.567,5");
  assert.equal(formatsFor("pt-BR").usd(1_500_000).replace(/\s/g, " "), "US$ 1,50");
});

test("the shared formatters follow the active locale", () => {
  assert.equal(fmt.usd(2_000_000), "$2.00");
});

test("a sentence is cut at the parts the screen draws, and a value never makes a part", () => {
  assert.deepEqual(segments("Run {command} first, {name}.", { name: "Ana" }), [{ text: "Run " }, { slot: "command" }, { text: " first, Ana." }]);
  assert.deepEqual(segments("{who} asked", {}), [{ slot: "who" }, { text: " asked" }]);
  assert.deepEqual(segments("Just words", undefined), [{ text: "Just words" }]);
  assert.deepEqual(segments("About {subject}", { subject: "{command}" }), [{ text: "About {command}" }]);
  assert.deepEqual(segments("{a}{b}", { a: "x" }), [{ text: "x" }, { slot: "b" }]);
});

test("the system's language is answered with one the program has, and Traditional Chinese is not taken for Simplified", () => {
  const all = ["en", "pt-BR", "es", "zh-CN"];
  assert.equal(detectLocale(["pt-PT", "en"], all), "pt-BR");
  assert.equal(detectLocale(["es-MX"], all), "es");
  assert.equal(detectLocale(["zh-Hans-CN"], all), "zh-CN");
  assert.equal(detectLocale(["zh-CN"], all), "zh-CN");
  assert.equal(detectLocale(["zh-SG"], all), "zh-CN");
  assert.equal(detectLocale(["zh-TW", "es"], all), "es");
  assert.equal(detectLocale(["zh-Hant-HK"], all), "en");
  assert.equal(detectLocale(["fr-FR", "de"], all), "en");
  assert.equal(detectLocale(["fr", "pt-BR"], all), "pt-BR");
  assert.equal(detectLocale(["pt-BR"], ["en"]), "en", "a language with no translation yet is not offered");
  assert.equal(detectLocale([], all), "en");
});

test("Portuguese counts nothing in the plural", () => {
  const tasks = { one: "{count} tarefa", other: "{count} tarefas" };
  assert.equal(render(tasks, "pt-BR", { count: 0 }), "0 tarefas");
  assert.equal(render(tasks, "pt-BR", { count: 1 }), "1 tarefa");
  assert.equal(render(tasks, "pt-BR", { count: 2 }), "2 tarefas");
});

test("every language of the program has a translation, and the interface speaks it", async () => {
  const { available, t, said, useLocale } = await import("./index.ts");
  assert.deepEqual(available(), ["en", "pt-BR", "es", "zh-CN"]);
  useLocale("pt-BR");
  assert.equal(t("common.cancel"), "Cancelar");
  assert.equal(t("runsPage.selected", { count: 1 }), "1 selecionada");
  assert.equal(said("The skill has more than 200 files."), "A habilidade tem mais de 200 arquivos.");
  useLocale("zh-CN");
  assert.match(t("common.cancel"), /\p{Script=Han}/u);
  useLocale("en");
  assert.equal(t("common.cancel"), "Cancel");
});
