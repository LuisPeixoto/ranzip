import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { callText, demoFingerprint } from "./demo.mjs";

const here = dirname(fileURLToPath(import.meta.url));

test("the fingerprint has twelve hex digits and follows the call", () => {
  const a = demoFingerprint();
  assert.match(a, /^[0-9a-f]{12}$/);
  assert.equal(a, demoFingerprint("Release 0.26.0 is ready."));
  assert.notEqual(a, demoFingerprint("Release 0.26.0 is ready!"));
  assert.equal(callText("x"), 'notes.put\n{"key":"release-note","value":"x"}');
});

test("the page script hashes the same text as the build, and the page offers the same value", () => {
  const js = readFileSync(join(here, "../assets/main.js"), "utf8");
  assert.ok(js.includes('"notes.put\\n" + JSON.stringify({ key: "release-note", value: value })'), "main.js must build the call text like lib/demo.mjs");
  const html = readFileSync(join(here, "../template.html"), "utf8");
  assert.ok(html.includes('value="Release 0.26.0 is ready."'));
});
