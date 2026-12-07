import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { FLAME } from "./logo.ts";

const read = (path: string) => readFileSync(new URL(path, import.meta.url), "utf8");
const master = read("../../../../../design/assets/Logos/ranzip-logo.svg");

test("the mark in the app is the mark of the master file", () => {
  assert.equal(master.match(/ d="([^"]+)"/)?.[1], FLAME);
});

test("the favicon is the master file", () => {
  assert.equal(read("../../../public/favicon.svg").trim(), master.trim());
});

test("the brand gradient of the app has the colours of the mark, in order", () => {
  const stops = [...master.matchAll(/stop-color="(#[0-9a-f]{6})"/g)].map((m) => m[1]);
  const gradient = read("../../app.css").match(/--brand-grad:\s*linear-gradient\(([^;]+)\);/)?.[1] ?? "";
  assert.deepEqual(gradient.match(/#[0-9a-f]{6}/g), stops);
});
