import { strict as assert } from "node:assert";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { changeEdge, openingEdge } from "./onOpen.ts";

test("fills once when it opens, however often it is asked again while open", () => {
  const edge = openingEdge();
  let filled = 0;
  const fill = () => filled++;
  edge(false, fill);
  assert.equal(filled, 0, "closed");
  edge(true, fill);
  edge(true, fill);
  edge(true, fill);
  assert.equal(filled, 1, "what is behind the dialog changed, and the fields stay as typed");
  edge(false, fill);
  edge(true, fill);
  assert.equal(filled, 2, "opened again");
});

// A guard against the mistake itself: an effect that starts with `if (!open) return;` and then assigns fields runs again whenever
// anything it read changes. Dialogs fill their fields through onOpen.
test("no dialog fills its fields in an effect that follows what it reads", () => {
  const root = fileURLToPath(new URL("../components", import.meta.url));
  const files = (dir: string): string[] =>
    readdirSync(dir).flatMap((name) => {
      const path = join(dir, name);
      return statSync(path).isDirectory() ? files(path) : path.endsWith(".svelte") ? [path] : [];
    });
  // These follow `open` on purpose and assign nothing a person types into, or are keyed on what they show.
  const reviewed = new Set(["TaskDrawer.svelte"]);
  const offenders = files(root).filter((path) => {
    if (reviewed.has(path.split(/[\\/]/).pop() ?? "")) return false;
    const source = readFileSync(path, "utf8");
    const effects = source.matchAll(/\$effect\(\(\) => \{\s*(?:\/\/[^\n]*\n\s*)*if \((?:!open\) return;|open\) \{)([\s\S]*?)\n  \}\);/g);
    return [...effects].some((m) => /^\s+[a-zA-Z_]\w* = (?!await)/m.test(m[1]));
  });
  assert.deepEqual(offenders, []);
});

test("the same question read again does not clear the answer, another one does", () => {
  const edge = changeEdge();
  let cleared = 0;
  const clear = () => cleared++;
  edge("work:aaa", clear);
  edge("work:aaa", clear);
  edge(null, clear);
  edge("work:aaa", clear);
  assert.equal(cleared, 1);
  edge("work:bbb", clear);
  assert.equal(cleared, 2);
});
