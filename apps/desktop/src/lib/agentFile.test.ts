import assert from "node:assert/strict";
import { test } from "node:test";

import { shortPicture } from "./agentFile.ts";

const file = (data: string) => `---\nname: "A"\navatar:\n  emoji: "🤖"\n  image: "data:image/png;base64,${data}"\n---\nSay data:image/png;base64,AAAA\n`;

test("the picture's line is shortened and everything else is as it was", () => {
  const shown = shortPicture(file("A".repeat(4000)));
  assert.match(shown, /^ {2}image: "data:image\/png;base64,…[0-9a-f]{8} \(3 KB\)"$/m);
  assert.ok(shown.length < 200 && shown.endsWith("---\nSay data:image/png;base64,AAAA\n"));
});

test("two pictures of one size are still told apart", () => {
  assert.notEqual(shortPicture(file(`A${"B".repeat(99)}`)), shortPicture(file(`C${"B".repeat(99)}`)));
});

test("a file without a picture is untouched", () => {
  const plain = `---\navatar:\n  emoji: "🤖"\n---\nbody\n`;
  assert.equal(shortPicture(plain), plain);
});
