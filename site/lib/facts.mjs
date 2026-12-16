// Numbers the pages state, counted from the repository when the site is built, so they cannot go stale.

import { execFileSync } from "node:child_process";
import { existsSync, readdirSync, statSync } from "node:fs";
import { join } from "node:path";

const count = (dir, keep) => (existsSync(dir) ? readdirSync(dir).filter((n) => keep(n, join(dir, n))).length : 0);

/** { guides, agents, agentNames, releases, languages } */
export function facts(repoRoot, site) {
  let releases = 0;
  try {
    releases = execFileSync("git", ["tag", "--list", "v*"], { cwd: repoRoot, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).split("\n").filter(Boolean).length;
  } catch {
    // Without git there is no count: the page then leaves the release number out.
  }
  const starters = join(repoRoot, "crates/ranzip-agents/starters");
  const agentNames = existsSync(starters) ? readdirSync(starters).filter((n) => statSync(join(starters, n)).isDirectory()).sort() : [];
  return {
    guides: count(join(repoRoot, "docs"), (n) => n.endsWith(".md")),
    agents: agentNames.length,
    agentNames,
    releases,
    languages: site.locales.length,
  };
}
