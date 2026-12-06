import assert from "node:assert/strict";
import { test } from "node:test";

import { panelMayToggle, screenLabel, whereIs } from "./assistantWhere.ts";

test("the screen and what is open on it go to the assistant as they are, and nothing else does", () => {
  assert.deepEqual(whereIs("runs", "01abc"), { name: "runs", subject: "01abc" });
  assert.deepEqual(whereIs("settings", null), { name: "settings" });
  assert.deepEqual(whereIs("settings", "   "), { name: "settings" });
});

test("what the backend would refuse is not sent: a name is lower case letters and hyphens up to 40, a subject is cut at 200", () => {
  assert.deepEqual(whereIs("Weird Screen!", null), { name: "weirdscreen" });
  assert.equal(whereIs("a".repeat(60), null)?.name.length, 40);
  assert.equal(whereIs("runs", "x".repeat(500))?.subject?.length, 200);
  // Nothing of the name is left: there is no screen to name.
  assert.equal(whereIs("!!!", null), null);
  assert.equal(whereIs("", "x"), null);
});

test("a screen is named in the person's language, and one this interface does not know by its own name", () => {
  assert.equal(screenLabel("runs"), "Runs");
  assert.equal(screenLabel("settings"), "Settings");
  assert.equal(screenLabel("workflows"), "Workflows");
  assert.equal(screenLabel("something-new"), "something-new");
});

test("the panel opens from any screen but the Assistant's own, never over a dialog, and always closes", () => {
  assert.equal(panelMayToggle("runs", false, false), true);
  assert.equal(panelMayToggle("settings", false, true), true);
  assert.equal(panelMayToggle("assistant", false, false), false, "that screen shows the conversation itself");
  assert.equal(panelMayToggle("runs", true, false), false, "a dialog is not covered");
  assert.equal(panelMayToggle("runs", true, true), true, "the panel is itself a dialog: it can be closed");
  assert.equal(panelMayToggle("runs", false, false, true), false, "the command palette has the person's attention");
  assert.equal(panelMayToggle("runs", true, true, true), false, "and the panel is not closed from under it");
});
