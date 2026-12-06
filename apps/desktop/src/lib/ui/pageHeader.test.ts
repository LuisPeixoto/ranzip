import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

// Issue #156: a screen that put tabs right under its header passed `class="mb-1"` to make the space smaller, and it did nothing: `cn`
// only joins class names, and the header's own `mb-6` is the one the stylesheet applies. The space was twice the design's. The header
// has a `tight` option now, and a margin passed in as a class is a mistake this test names.

const src = join(dirname(fileURLToPath(import.meta.url)), "..", "..");
const walk = (dir: string): string[] =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    if (statSync(path).isDirectory()) return name === "node_modules" ? [] : walk(path);
    return name.endsWith(".svelte") ? [path] : [];
  });

test("the page header has a tight option that takes away its bottom margin, and the default keeps it", () => {
  const header = readFileSync(join(src, "lib/ui/PageHeader.svelte"), "utf8");
  assert.match(header, /tight\s*=\s*false/, "a `tight` prop, off by default");
  assert.match(header, /tight\s*\?\s*"mb-0"\s*:\s*"mb-6"/, "mb-0 when tight, mb-6 otherwise");
});

test("no screen tries to change the header's margin with a class, which cannot work", () => {
  const offenders = walk(src).flatMap((file) => {
    const text = readFileSync(file, "utf8");
    return [...text.matchAll(/<PageHeader\b[^>]*\bclass="[^"]*\bm[btxy]?-\d/g)].map(() => file.slice(src.length + 1));
  });
  assert.deepEqual(offenders, [], "use `tight` on <PageHeader> instead of a margin class");
});

test("the screens that put tabs, a toolbar or their content right under their header ask for it to be tight", () => {
  for (const file of [
    "lib/components/Settings.svelte",
    "lib/components/Memory.svelte",
    "lib/components/Documents.svelte",
    "lib/components/workforce/WorkforcePage.svelte",
  ]) {
    const text = readFileSync(join(src, file), "utf8");
    assert.match(text, /<PageHeader\b[^>]*\btight\b/s, `${file} should use <PageHeader tight>`);
  }
});
