// Exports what a round of a real-world phase leaves as evidence (docs/evidence/README.md): the work report, the calls, the proofs and
// the usage, and then looks for keys in every text file of the phase's folder. A key that is found is named by file and line, never
// printed, and the command fails.
// Usage: node tools/evidence-round.mjs HOME WORK-ID FOLDER [--cli PATH]
import { execFileSync } from "node:child_process";
import { mkdirSync, readdirSync, readFileSync, statSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";

const KEYS = [
  /\bsk-[A-Za-z0-9_-]{20,}/,
  /\bAIza[0-9A-Za-z_-]{30,}/,
  /\b(ghp|gho|ghs|ghr)_[A-Za-z0-9]{30,}/,
  /\bgithub_pat_[A-Za-z0-9_]{30,}/,
  /\bxox[abprs]-[A-Za-z0-9-]{10,}/,
  /\bAKIA[0-9A-Z]{16}\b/,
  /-----BEGIN [A-Z ]*PRIVATE KEY-----/,
  /\b(authorization|x-api-key)\s*[:=]\s*(bearer\s+)?[A-Za-z0-9._~+/-]{20,}/i,
];

/** The lines of `text` that hold what looks like a key. */
export function keyLines(text) {
  return text.split("\n").flatMap((line, i) => (KEYS.some((k) => k.test(line)) ? [i + 1] : []));
}

/** Every `file:line` under `folder` that holds what looks like a key. Pictures are not read: they are looked at by a person. */
export function keysUnder(folder) {
  return readdirSync(folder).flatMap((name) => {
    const path = join(folder, name);
    if (statSync(path).isDirectory()) return keysUnder(path);
    if (/\.(png|jpe?g|webp|gif)$/i.test(name)) return [];
    return keyLines(readFileSync(path, "utf8")).map((line) => `${path}:${line}`);
  });
}

/** What `cli` prints. `partial` is the exit code by which it says that not everything holds yet: its output is still the record. */
export function outputOf(cli, args, partial) {
  try {
    return execFileSync(cli, args, { encoding: "utf8", env: { ...process.env, RANZIP_SECRETS: "env" }, stdio: ["ignore", "pipe", "inherit"] });
  } catch (error) {
    if (partial !== undefined && error.status === partial) return error.stdout;
    throw error;
  }
}

function main(args) {
  const at = args.indexOf("--cli");
  const cli = resolve(at >= 0 ? args.splice(at, 2)[1] : "target/debug/ranzip");
  const [home, work, folder] = args;
  if (!home || !work || !folder) {
    console.error("Usage: node tools/evidence-round.mjs HOME WORK-ID FOLDER [--cli PATH]");
    return 2;
  }
  mkdirSync(folder, { recursive: true });
  for (const [file, command, partial] of [
    ["report.md", ["work", "report", work]],
    ["calls.txt", ["work", "calls", work]],
    // Exits 3 while a criterion is unproved, which is every round before the last.
    ["proofs.txt", ["work", "proofs", work], 3],
    ["usage.txt", ["usage", "--by", "work", "--days", "30"]],
  ]) {
    const out = outputOf(cli, ["--home", resolve(home), ...command], partial);
    writeFileSync(join(folder, file), out);
    console.log(`wrote ${join(folder, file)}`);
  }
  // The whole phase, not only this round: what was added by hand is looked at too.
  const found = keysUnder(resolve(folder, ".."));
  if (found.length) {
    console.error(`What looks like a key is in:\n  ${found.join("\n  ")}\nRemove it, and revoke the key.`);
    return 1;
  }
  console.log("No key found in the text files.");
  return 0;
}

if (process.argv[1]?.endsWith("evidence-round.mjs")) process.exit(main(process.argv.slice(2)));
