import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { webpSize } from "./imagesize.mjs";

const riff = (kind, body) => {
  const buf = Buffer.alloc(30 + body.length);
  buf.write("RIFF", 0, "ascii");
  buf.write("WEBP", 8, "ascii");
  buf.write(kind, 12, "ascii");
  body.copy(buf, 20);
  return buf;
};

test("the size of a lossy, a lossless and an extended WebP", () => {
  const lossy = riff("VP8 ", Buffer.alloc(10));
  lossy.set([0x9d, 0x01, 0x2a], 23);
  lossy.writeUInt16LE(1600, 26);
  lossy.writeUInt16LE(1000, 28);
  assert.deepEqual(webpSize(lossy), { width: 1600, height: 1000 });

  const lossless = riff("VP8L", Buffer.alloc(10));
  lossless[20] = 0x2f;
  lossless.writeUInt32LE((1000 - 1) * 16384 + (1600 - 1), 21);
  assert.deepEqual(webpSize(lossless), { width: 1600, height: 1000 });

  const extended = riff("VP8X", Buffer.alloc(10));
  extended.writeUIntLE(799, 24, 3);
  extended.writeUIntLE(499, 27, 3);
  assert.deepEqual(webpSize(extended), { width: 800, height: 500 });
});

test("a file that is not a WebP is refused", () => {
  assert.throws(() => webpSize(Buffer.from("GIF89a" + "x".repeat(40))), /not a WebP/);
  assert.throws(() => webpSize(Buffer.alloc(10)), /not a WebP/);
});

test("every image of the site has a size that its name promises", () => {
  const dir = join(dirname(fileURLToPath(import.meta.url)), "../assets/img");
  const files = readdirSync(dir).filter((f) => f.endsWith(".webp"));
  assert.ok(files.length > 0);
  for (const f of files) {
    const promised = Number(/-(\d+)\.webp$/.exec(f)?.[1]);
    assert.equal(webpSize(readFileSync(join(dir, f))).width, promised, f);
  }
});
