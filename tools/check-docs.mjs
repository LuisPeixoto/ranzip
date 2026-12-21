// Checks the Markdown documentation: every relative link points to a file that exists, every #anchor points to a
// heading, and every image exists. Every screenshot is shown by some page. Run from anywhere: `node tools/check-docs.mjs`.
import { existsSync, readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const skip = new Set(["node_modules", "target", ".git", "dist", "gen"]);

function markdownFiles(dir) {
  const found = [];
  for (const name of readdirSync(dir)) {
    if (skip.has(name)) continue;
    const path = join(dir, name);
    if (statSync(path).isDirectory()) found.push(...markdownFiles(path));
    else if (name.endsWith(".md")) found.push(path);
  }
  return found;
}

// GitHub's rule for heading ids: lowercase, drop punctuation, spaces become dashes.
const slug = (heading) =>
  heading
    .trim()
    .toLowerCase()
    .replace(/[`*_~]/g, "")
    .replace(/[^\p{L}\p{N}\s-]/gu, "")
    .replace(/\s/g, "-");

const anchorsCache = new Map();
function anchors(file) {
  if (!anchorsCache.has(file)) {
    const ids = new Set();
    let inFence = false;
    for (const line of readFileSync(file, "utf8").split("\n")) {
      if (line.startsWith("```")) inFence = !inFence;
      const heading = !inFence && line.match(/^#{1,6}\s+(.*)$/);
      if (heading) ids.add(slug(heading[1]));
    }
    anchorsCache.set(file, ids);
  }
  return anchorsCache.get(file);
}

let problems = 0;
const linked = new Set();
const report = (file, line, message) => {
  console.error(`${relative(root, file)}:${line}: ${message}`);
  problems += 1;
};

for (const file of markdownFiles(root)) {
  let inFence = false;
  readFileSync(file, "utf8")
    .split("\n")
    .forEach((text, index) => {
      if (text.startsWith("```")) inFence = !inFence;
      if (inFence) return;
      const withoutCode = text.replace(/`[^`]*`/g, "");
      for (const match of withoutCode.matchAll(/!?\[[^\]]*\]\(([^)\s]+)\)|src="([^"]+)"/g)) {
        const target = match[1] ?? match[2];
        if (/^(https?:|mailto:)/.test(target)) continue;
        const [pathPart, anchor] = target.split("#");
        const destination = pathPart ? resolve(dirname(file), pathPart) : file;
        linked.add(destination);
        if (!existsSync(destination)) {
          report(file, index + 1, `broken link: ${target}`);
        } else if (anchor && destination.endsWith(".md") && !anchors(destination).has(anchor)) {
          report(file, index + 1, `no heading “${anchor}” in ${relative(root, destination)}`);
        }
      }
    });
}

// Screenshots live in one folder, under names that stay: an image no page shows is an old one that was left behind.
for (const folder of ["docs/screenshots", "docs/images", "docs/readme"]) {
  for (const name of readdirSync(join(root, folder))) {
    if (name.startsWith(".")) continue; // such as the .DS_Store that Finder leaves
    const image = join(root, folder, name);
    if (!linked.has(image)) report(image, 1, "no page shows this image: link it or delete it");
  }
}
for (const name of readdirSync(join(root, "docs"))) {
  if (name.startsWith("screenshots-")) report(join(root, "docs", name), 1, "screenshots go in docs/screenshots, not in a folder per version");
}

// A translated README says which version of the project it was written for; a release that changes the version fails here until the
// translations are read again (docs/translating.md).
const version = /^version\s*=\s*"([^"]+)"/m.exec(readFileSync(join(root, "Cargo.toml"), "utf8"))?.[1];
for (const name of readdirSync(root).filter((n) => /^README\.[A-Za-z-]+\.md$/.test(n))) {
  const file = join(root, name);
  const stamp = /^<!-- ranzip-readme-version: (\S+) -->/.exec(readFileSync(file, "utf8"))?.[1];
  if (!stamp) report(file, 1, "the first line must be <!-- ranzip-readme-version: X.Y.Z -->");
  else if (stamp !== version) report(file, 1, `translated for ${stamp}, the project is at ${version}: read README.md again and update the translation`);
}

if (problems > 0) {
  console.error(`\n${problems} documentation problem(s).`);
  process.exit(1);
}
console.log(`documentation links ok (${markdownFiles(root).length} files)`);
