import assert from "node:assert/strict";
import { test } from "node:test";
import { downloads } from "./downloads.mjs";

const site = { repo: "https://github.com/LuisPeixoto/ranzip" };

test("the names are those of the 0.26.0 release", () => {
  // The assets of v0.26.0 as the release lists them.
  const published = [
    "Ranzip-0.26.0-1.x86_64.rpm", "ranzip-0.26.0-aarch64-apple-darwin.tar.gz", "ranzip-0.26.0-aarch64-unknown-linux-gnu.tar.gz",
    "ranzip-0.26.0-x86_64-apple-darwin.tar.gz", "ranzip-0.26.0-x86_64-pc-windows-msvc.zip", "ranzip-0.26.0-x86_64-unknown-linux-musl.tar.gz",
    "Ranzip_0.26.0_aarch64.dmg", "Ranzip_0.26.0_amd64.AppImage", "Ranzip_0.26.0_amd64.deb", "Ranzip_0.26.0_x64-setup.exe", "Ranzip_0.26.0_x64.dmg",
    "Ranzip_0.26.0_x64_en-US.msi", "SHA256SUMS",
  ];
  const d = downloads(site, "0.26.0");
  const names = [...d.app.flatMap((g) => g.items), ...d.cli, d.checksums].map((i) => i.name);
  assert.deepEqual([...names].sort(), [...published].sort());
});

test("every link points into the release of that version", () => {
  const d = downloads(site, "1.2.3");
  for (const i of [...d.app.flatMap((g) => g.items), ...d.cli, d.checksums]) assert.ok(i.url.startsWith("https://github.com/LuisPeixoto/ranzip/releases/download/v1.2.3/"), i.url);
  assert.equal(d.tag, "https://github.com/LuisPeixoto/ranzip/releases/tag/v1.2.3");
});
