#!/usr/bin/env node
// Builds the website into site/dist.
//   node site/build.mjs           build
//   node site/build.mjs --check   build, then verify translations, markup, links and SEO rules (exit 1 on a problem)
// No dependencies: Node 22 or newer.

import { dirname, join, relative } from "node:path";
import { fileURLToPath } from "node:url";
import { readFileSync } from "node:fs";
import { buildSite } from "./lib/build.mjs";
import { checkSite } from "./lib/check.mjs";
import { buildDocs, docsConfig } from "./lib/docs.mjs";
import { facts } from "./lib/facts.mjs";
import { palette } from "./lib/palette.mjs";

const root = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(root, "..");
const dist = join(root, "dist");

const site = JSON.parse(readFileSync(join(root, "site.json"), "utf8"));
const built = await buildSite({ root, repoRoot, dist, palette: palette(repoRoot), facts: facts(repoRoot, site), docs: docsConfig(root, repoRoot).slugs, extra: buildDocs });
console.log(`Built ${built.pages.length} pages into ${relative(process.cwd(), dist) || "."}`);

if (process.argv.includes("--check")) {
  const problems = [...built.problems, ...checkSite({ dist, ...built })];
  if (problems.length) {
    console.error(`\n${problems.length} problem(s):`);
    for (const p of problems) console.error(`  - ${p}`);
    process.exit(1);
  }
  console.log("All checks passed.");
}
