import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { isCode } from "../../../../../tools/lib/code-text.mjs";
import { pseudoCatalogue } from "./core.ts";
import { en } from "./messages.en.ts";

const src = join(dirname(fileURLToPath(import.meta.url)), "../..");
const walk = (dir: string): string[] =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "node_modules" ? [] : walk(path);
    return /\.(svelte|ts)$/.test(name) && !/\.test\.ts$/.test(name) && !path.endsWith("messages.en.ts") && !path.endsWith("backend.en.ts") ? [path] : [];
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

test("the catalogue holds text only: a class, a selector, a media query, a key name or path data breaks when translated", () => {
  const code = Object.entries(en).flatMap(([key, message]) =>
    (typeof message === "string" ? [message] : Object.values(message)).filter(isCode).map(() => key),
  );
  assert.deepEqual(code, []);
});

test("code is told from text, so the check above refuses the one and lets the other be", () => {
  const code = [
    "bg-accent-soft text-accent hover:bg-select",
    "h-4 w-full",
    "pointer-events-none fixed z-[70] rounded-md bg-fg px-2 py-1 text-xs font-medium",
    "grid w-full grid-cols-[5.75rem_2.5rem_minmax(0,1fr)] gap-2.5 px-3 whitespace-nowrap outline-none",
    'a[href], button:not([disabled]), [tabindex]:not([tabindex="-1"])',
    '[data-id="x"] button',
    "input, textarea, select",
    "(prefers-color-scheme: dark)",
    "ArrowLeft",
    "Arrow",
    "M12 .297c-6.63 0-12 5.373-12 12 0 5.303 3.438 9.8 8.205 11.385.6.113",
  ];
  for (const text of code) assert.ok(isCode(text), `not seen as code: ${text}`);
  const text = [
    "Delete",
    "Enter",
    "Read-only sign-in",
    "sub-run",
    "text-only mode",
    "owner/repository, with github: or gitlab: before it for only one of them",
    "{value} s",
    "Add a model…",
    "e-mail sign-in",
    "(optional)",
    "Move {task} to {lane} (drag it, or use the arrow keys)",
  ];
  for (const sentence of text) assert.ok(!isCode(sentence), `taken for code: ${sentence}`);
});

test("every part a rich message names is drawn by the screen that shows it", () => {
  const screens = files.filter((file) => !file.path.endsWith("Rich.svelte"));
  const missing = screens.flatMap(({ path, text }) =>
    [...text.matchAll(/<Rich\s+id="([^"]+)"([^>]*?)(?:\/>|>([\s\S]*?)<\/Rich>)/g)].flatMap((call) => {
      const [, key, attributes, body = ""] = call;
      const message = (en as Record<string, string | Record<string, string>>)[key];
      if (message === undefined) return [`${path.slice(src.length + 1)} ${key}: no such message`];
      const sentences = typeof message === "string" ? [message] : Object.values(message);
      const names = new Set(sentences.flatMap((sentence) => [...sentence.matchAll(/\{([A-Za-z_]\w*)\}/g)].map((m) => m[1])));
      return [...names]
        .filter((name) => !body.includes(`{#snippet ${name}(`) && !new RegExp(`\\b${name}\\b`).test(attributes))
        .map((name) => `${path.slice(src.length + 1)} ${key}: {${name}} is neither given nor drawn`);
    }),
  );
  assert.deepEqual(missing, []);
});
