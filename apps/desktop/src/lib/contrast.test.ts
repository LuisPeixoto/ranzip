import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { contrast, readThemes, readTokens } from "./contrast.ts";

const css = readFileSync(new URL("../app.css", import.meta.url), "utf8");
const themes = readThemes(css);

test("both themes define every solid token", () => {
  const required = ["bg", "panel", "panel-2", "elevated", "hover", "line", "line-strong", "fg", "muted", "faint", "accent", "accent-2", "accent-fg", "accent-ink", "ok", "warn", "err", "info"];
  for (const [name, tokens] of Object.entries(themes)) {
    for (const key of required) assert.ok(tokens[key], `${name} theme lacks --${key}`);
  }
});

test("text is readable on every surface, in both themes (WCAG AA)", () => {
  const surfaces = ["bg", "panel", "panel-2", "elevated"];
  for (const [name, t] of Object.entries(themes)) {
    for (const surface of surfaces) {
      const need = (text: string, min: number) =>
        assert.ok(contrast(t[text], t[surface]) >= min, `${name}: --${text} on --${surface} is ${contrast(t[text], t[surface]).toFixed(2)}, needs ${min}`);
      need("fg", 7);
      need("muted", 4.5);
      need("faint", 3); // hints and icons, never body text
      // The accent as text, links, focus and selection marks. The accent itself is a fill, and in the dark theme too dark to read.
      for (const tone of ["ok", "warn", "err", "info", "accent-ink"]) need(tone, 4.5);
    }
  }
});

test("a primary button's text is readable on the accent, and hover rows keep text readable", () => {
  for (const [name, t] of Object.entries(themes)) {
    assert.ok(contrast(t["accent-fg"], t.accent) >= 4.5, `${name}: accent-fg on accent is ${contrast(t["accent-fg"], t.accent).toFixed(2)}`);
    assert.ok(contrast(t.fg, t.hover) >= 7, `${name}: fg on hover`);
    assert.ok(contrast(t.muted, t.hover) >= 4.5, `${name}: muted on hover`);
  }
});

test("the current item of a menu is readable where it is filled with a solid colour", () => {
  for (const [name, t] of Object.entries(themes)) {
    assert.ok(t["active-fg"], `${name} theme lacks --active-fg`);
    // The light theme fills it with a tint of the accent, under accent-ink text on the surfaces checked above.
    if (t.active) assert.ok(contrast(t["active-fg"], t.active) >= 4.5, `${name}: active-fg on active is ${contrast(t["active-fg"], t.active).toFixed(2)}`);
  }
});

test("chart series and workflow nodes stand out from the surfaces they are drawn on (3:1)", () => {
  const marks = ["series-1", "series-2", "series-3", "series-4", "series-5", "node-trigger", "node-agent"];
  for (const [name, t] of Object.entries(themes)) {
    for (const mark of marks) {
      for (const surface of ["bg", "panel", "elevated"]) {
        assert.ok(contrast(t[mark], t[surface]) >= 3, `${name}: --${mark} on --${surface} is ${contrast(t[mark], t[surface]).toFixed(2)}`);
      }
    }
  }
});

test("a token that points at another one takes its colour", () => {
  assert.deepEqual(readTokens("--a: #112233;\n  --b: var(--a);\n  --c: var(--b);\n  --d: var(--tint);\n  --tint: #11223344;"), {
    a: "#112233",
    b: "#112233",
    c: "#112233",
  });
});

test("contrast helper agrees with known values", () => {
  assert.equal(Math.round(contrast("#000000", "#ffffff")), 21);
  assert.equal(contrast("#777777", "#777777"), 1);
});

test("the token blocks are found in a file with Windows line endings", () => {
  assert.deepEqual(readThemes(css.replaceAll("\r\n", "\n").replaceAll("\n", "\r\n")), themes);
});
