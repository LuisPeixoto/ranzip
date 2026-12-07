// The product is called Ranzip (ADR-0096). Fails when a tracked file, or its path, carries the earlier name again.
// Run with `node tools/check-name.mjs`.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
// Built from pieces so that this file passes its own check.
const earlier = new RegExp(["z", "orix"].join(""), "i");
// The class prefix of the design system's components went with the name.
const prefix = new RegExp(`(?<![A-Za-z0-9])${["z", "x-"].join("")}`);

const files = execFileSync("git", ["ls-files", "-z"], { cwd: root, maxBuffer: 64 * 1024 * 1024 })
  .toString()
  .split("\0")
  .filter(Boolean);

const problems = [];
for (const file of files) {
  if (earlier.test(file)) problems.push(`${file}: the path has the earlier name`);
  const path = join(root, file);
  if (!existsSync(path)) continue;
  const bytes = readFileSync(path);
  if (bytes.includes(0)) continue; // images, fonts and other binary files
  const inDesign = file.startsWith("design/");
  bytes
    .toString("utf8")
    .split("\n")
    .forEach((line, i) => {
      if (earlier.test(line)) problems.push(`${file}:${i + 1}: the earlier name`);
      else if (inDesign && prefix.test(line)) problems.push(`${file}:${i + 1}: the earlier class prefix`);
    });
}

if (problems.length) {
  console.error(problems.slice(0, 100).join("\n"));
  console.error(`\n${problems.length} problem(s): the product is called Ranzip (docs/adr/0096-the-product-is-called-ranzip.md).`);
  process.exit(1);
}
console.log(`name ok (${files.length} files)`);
