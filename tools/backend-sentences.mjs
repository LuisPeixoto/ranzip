// Writes the table of sentences the Rust side says to a person (apps/desktop/src/lib/i18n/backend.en.ts), from which the interface
// translates them where it shows them (ADR-0088). Run `node tools/backend-sentences.mjs` after changing such a sentence; `--check`
// fails when the table is stale, so a new sentence cannot ship untranslatable.
//
// Sentences the extractor cannot see (built outside the usual constructors, or the nouns put inside another sentence) are listed in
// tools/backend-sentences-extra.json, each with the file that writes it.
import { createHash } from "node:crypto";
import { readFileSync, readdirSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { literals, sentences } from "./lib/rust-sentences.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const OUT = join(root, "apps/desktop/src/lib/i18n/backend.en.ts");

/** The command line, the benchmarks and the simulator say nothing the desktop app shows. */
const LEFT_OUT = new Set(["ranzip-cli", "ranzip-bench", "ranzip-sim"]);

const walk = (dir) =>
  readdirSync(dir).flatMap((name) => {
    const path = join(dir, name);
    return statSync(path).isDirectory() ? walk(path) : path.endsWith(".rs") && !name.startsWith("testing") ? [path] : [];
  });

function sources() {
  const crates = readdirSync(join(root, "crates")).filter((c) => !LEFT_OUT.has(c)).sort();
  return [...crates.flatMap((c) => walk(join(root, "crates", c, "src"))), ...walk(join(root, "apps/desktop/src-tauri/src"))].sort();
}

const hash = (text) => createHash("sha256").update(text).digest("hex").slice(0, 6);

/**
 * The words of the catalogues the program ships (the MCP servers, the ready-made agents, teams and workflows): the same words in
 * every language, so they are translated like the backend's sentences. Their instructions are not: a model reads those.
 */
export function catalogueTexts({ named = false } = {}) {
  const names = []; // what names or describes something made from a template, which is limited in length
  const read = (path) => readFileSync(join(root, path), "utf8").replace(/\r\n/g, "\n");
  const out = [];
  for (const entry of JSON.parse(read("crates/ranzip-mcp/catalog.json")).entries) {
    out.push(entry.summary, entry.notes, entry.requires, entry.token_help, entry.category, entry.name.includes(" ") ? entry.name : null);
    for (const field of [...(entry.transport?.inputs ?? []), ...(entry.transport?.env ?? [])]) out.push(field.label);
  }
  for (const file of readdirSync(join(root, "crates/ranzip-workflows/starters")).sort()) {
    const { workflow } = JSON.parse(read(`crates/ranzip-workflows/starters/${file}`));
    out.push(workflow.name, workflow.description, workflow.group);
    names.push({ field: "name", text: workflow.name }, { field: "description", text: workflow.description });
  }
  for (const id of readdirSync(join(root, "crates/ranzip-agents/starters")).sort()) {
    const header = read(`crates/ranzip-agents/starters/${id}/agent.md`).split("\n---")[0];
    for (const field of ["name", "description"]) {
      const found = new RegExp(`^${field}: "((?:[^"\\\\]|\\\\.)*)"$`, "m").exec(header);
      if (found) {
        out.push(JSON.parse(`"${found[1]}"`));
        names.push({ field, text: JSON.parse(`"${found[1]}"`) });
      }
    }
  }
  const starters = literals(read("crates/ranzip-agents/src/starters.rs"));
  for (const literal of starters) {
    const field = /\b(name|description):\s*$/.exec(literal.before)?.[1];
    if (field) {
      out.push(literal.text);
      names.push({ field, text: literal.text });
    }
  }
  return named ? names : out.filter((text) => typeof text === "string" && /\p{L}{2}/u.test(text));
}

/** A key that reads like the sentence it stands for, with a hash so two sentences that start alike stay apart. */
export function keyFor(template) {
  const words = template
    .replace(/\{\w+\}/g, " ")
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
    .slice(0, 5)
    .map((w, i) => (i === 0 ? w.toLowerCase() : w[0].toUpperCase() + w.slice(1).toLowerCase()));
  return `said.${words.join("") || "sentence"}_${hash(template)}`;
}

/**
 * Sentences that differ only in how their values are called are one sentence to whoever reads it. The one whose values have the
 * best names stands for them all, so it is translated once and recognised without doubt.
 */
export function oneOfEachShape(templates) {
  const best = new Map();
  const rank = (t) => [(t.match(/\{a\d+\}/g) ?? []).length, t.length, t];
  const before = (a, b) => {
    const [x, y] = [rank(a), rank(b)];
    return x[0] !== y[0] ? x[0] < y[0] : x[1] !== y[1] ? x[1] < y[1] : x[2] < y[2];
  };
  for (const t of templates) {
    const shape = t.replace(/\{\w+\}/g, "{}");
    if (!best.has(shape) || before(t, best.get(shape))) best.set(shape, t);
  }
  return [...best.values()];
}

/** Every sentence of the backend with its key, and what is wrong with the list of extra ones. */
export function table() {
  const found = new Set();
  const problems = [];
  for (const path of sources()) for (const s of sentences(readFileSync(path, "utf8"))) found.add(s.template);
  for (const text of catalogueTexts()) found.add(text);
  const extra = JSON.parse(readFileSync(join(root, "tools/backend-sentences-extra.json"), "utf8"));
  for (const entry of extra) {
    const written = literals(readFileSync(join(root, entry.file), "utf8")).map((l) => l.text);
    const parts = entry.template.split(/\{\w+\}/).filter((p) => p.trim().length > 1);
    if (!parts.every((part) => written.some((text) => text.includes(part.trim())))) {
      problems.push(`${entry.file} no longer writes “${entry.template}”: update tools/backend-sentences-extra.json`);
    }
    found.add(entry.template);
  }
  const entries = oneOfEachShape([...found]).map((template) => [keyFor(template), template]).sort((a, b) => (a[0] < b[0] ? -1 : 1));
  return { entries, problems };
}

export function render(entries) {
  const lines = entries.map(([key, template]) => `  ${JSON.stringify(key)}: ${JSON.stringify(template)},`);
  return [
    "// Generated by tools/backend-sentences.mjs from the Rust sources. Do not edit: change the sentence there and run the tool.",
    "// The sentences the backend says to a person, which the interface translates where it shows them (ADR-0088).",
    "export const backend = {",
    ...lines,
    "} as const;",
    "",
  ].join("\n");
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  const { entries, problems } = table();
  const text = render(entries);
  if (process.argv.includes("--check")) {
    const onDisk = readFileSync(OUT, "utf8").replace(/\r\n/g, "\n");
    if (onDisk !== text) problems.push(`${relative(root, OUT)} is stale: run \`node tools/backend-sentences.mjs\` and translate what is new.`);
  } else writeFileSync(OUT, text);
  if (problems.length) {
    console.error(problems.join("\n"));
    process.exit(1);
  }
  console.log(`backend sentences ok (${entries.length})`);
}
