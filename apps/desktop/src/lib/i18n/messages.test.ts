import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { pseudoCatalogue } from "./core.ts";
import { en } from "./messages.en.ts";

const src = join(dirname(fileURLToPath(import.meta.url)), "../..");
const walk = (dir: string): string[] =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "node_modules" ? [] : walk(path);
    return /\.(svelte|ts)$/.test(name) && !/\.test\.ts$/.test(name) && !path.endsWith("messages.en.ts") ? [path] : [];
  });
const files = walk(src).map((path) => ({ path, text: readFileSync(path, "utf8") }));
const sources = files.map((file) => file.text).join("\n");

test("every message is used somewhere, so the catalogue does not collect dead sentences", () => {
  // `reason.*` messages are reached through a code the backend sends (errors.test.ts checks them against its list).
  const unused = Object.keys(en).filter((key) => !key.startsWith("reason.") && !sources.includes(`"${key}"`));
  assert.deepEqual(unused, []);
});

test("a message that has placeholders is never asked for without values, so no `{name}` reaches the screen", () => {
  // `{{…}}` is a workflow template written for the person to keep, not a placeholder of ours.
  const holds = (key: string) => {
    const message = (en as Record<string, string | Record<string, string>>)[key];
    if (message === undefined) return false;
    const texts = typeof message === "string" ? [message] : Object.values(message);
    return typeof message !== "string" || texts.some((text) => /\{[A-Za-z_]\w*\}/.test(text.replace(/\{\{.*?\}\}/g, "")));
  };
  const bare = files.flatMap(({ path, text }) =>
    [...text.matchAll(/\b(?:t|tr)\(\s*"([^"]+)"\s*\)/g)]
      .filter((call) => holds(call[1]))
      .map((call) => `${path.slice(src.length + 1)}:${text.slice(0, call.index).split("\n").length} ${call[1]}`),
  );
  assert.deepEqual(bare, []);
});

test("a message with plural forms has `other` and only plural categories", () => {
  for (const [key, message] of Object.entries(en)) {
    if (typeof message === "string") continue;
    assert.ok(typeof message.other === "string" && message.other.length > 0, `${key} has no \`other\``);
    // A form may leave the number out when the sentence only agrees with it ("{name} is" / "{names} are"), but it is chosen by `count`.
    assert.ok(Object.keys(message).every((form) => ["zero", "one", "two", "few", "many", "other"].includes(form)), `${key} has a form that is not a plural category`);
  }
});

test("placeholders are written the same way everywhere and a message is not an empty sentence", () => {
  for (const [key, message] of Object.entries(en)) {
    const texts = typeof message === "string" ? [message] : Object.values(message);
    for (const text of texts) {
      assert.ok(text.trim().length > 0 || key.endsWith("Empty"), `${key} is empty`);
      assert.ok(!/\{\s|\s\}/.test(text.replace(/\{\{.*?\}\}/g, "")), `${key} has a placeholder with spaces: ${text}`);
    }
  }
});

test("the pseudo-locale touches every message, so a string that skips the catalogue is the one that looks plain", () => {
  const pseudo = pseudoCatalogue(en);
  for (const key of Object.keys(en)) {
    const message = pseudo[key];
    const texts = typeof message === "string" ? [message] : Object.values(message);
    for (const text of texts) assert.match(text, /^\[.*\]$/s, key);
  }
});
