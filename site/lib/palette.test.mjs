import assert from "node:assert/strict";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { contrast, logoFlame, logoStops, luminance, mix, palette } from "./palette.mjs";

const repo = join(dirname(fileURLToPath(import.meta.url)), "../..");

test("contrast is 21 for black on white, 1 for a colour on itself, and the same either way round", () => {
  assert.equal(contrast("#000000", "#ffffff").toFixed(2), "21.00");
  assert.equal(contrast("#cd274f", "#cd274f"), 1);
  assert.equal(contrast("#123456", "#fedcba"), contrast("#fedcba", "#123456"));
  assert.ok(luminance("#ffffff") > luminance("#777777"));
});

test("mixing goes from one colour to the other", () => {
  assert.equal(mix("#000000", "#ffffff", 0), "#000000");
  assert.equal(mix("#000000", "#ffffff", 1), "#ffffff");
  assert.equal(mix("#000000", "#ffffff", 0.5), "#808080");
});

test("the stops and the flame are read from the logo", () => {
  const svg = '<svg><linearGradient><stop offset="0.000" stop-color="#4B0249"/><stop offset="0.500" stop-color="#790355"/><stop offset="1.000" stop-color="#cd274f"/></linearGradient><path fill="#fff" d="M1 2L3 4Z"/></svg>';
  assert.deepEqual(logoStops(svg), [{ offset: 0, color: "#4b0249" }, { offset: 0.5, color: "#790355" }, { offset: 1, color: "#cd274f" }]);
  assert.equal(logoFlame(svg), "M1 2L3 4Z");
  assert.throws(() => logoStops("<svg/>"), /no gradient stops/);
  assert.throws(() => logoFlame("<svg/>"), /no white flame/);
});

test("the palette of the real logo has seven brand colours, and every pair the pages use is readable", () => {
  const p = palette(repo);
  assert.equal(Object.keys(p.colors).filter((k) => /^b\d$/.test(k)).length, 7);
  assert.equal(p.colors.b0, "#4b0249");
  assert.match(p.css, /^:root\{--b0:#4b0249;/);
  assert.deepEqual(p.problems, []);
  assert.ok(p.flame.startsWith("M521.6"));
});
