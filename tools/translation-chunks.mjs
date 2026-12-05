// Splits English into blocks a translator can work through, and puts translated blocks together into the app's files (ADR-0089).
//   node --experimental-strip-types tools/translation-chunks.mjs export DIR        writes DIR/chunk-NN.en.json
//   node --experimental-strip-types tools/translation-chunks.mjs check DIR LANG    checks DIR/chunk-NN.LANG.json against English
//   node --experimental-strip-types tools/translation-chunks.mjs assemble DIR LANG writes messages.LANG.ts and backend.LANG.ts
import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { glossaryOf, sources } from "./check-translations.mjs";
import { problemsOf } from "./lib/translations.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const i18n = join(root, "apps/desktop/src/lib/i18n");
const PER_CHUNK = 250;

const [command, dir, language] = process.argv.slice(2);
const english = await sources();
const all = { ...english.messages, ...english.backend };

const chunks = (kind) => readdirSync(dir).filter((f) => new RegExp(`^chunk-\\d+\\.${kind}\\.json$`).test(f)).sort();
const read = (file) => JSON.parse(readFileSync(join(dir, file), "utf8"));

if (command === "export") {
  mkdirSync(dir, { recursive: true });
  // Interface messages stay in the order of their keys, which keeps a screen's messages together; the backend's come after.
  const keys = [...Object.keys(english.messages).sort(), ...Object.keys(english.backend).sort()];
  for (let i = 0; i * PER_CHUNK < keys.length; i += 1) {
    const slice = keys.slice(i * PER_CHUNK, (i + 1) * PER_CHUNK);
    writeFileSync(join(dir, `chunk-${String(i + 1).padStart(2, "0")}.en.json`), `${JSON.stringify(Object.fromEntries(slice.map((k) => [k, all[k]])), null, 1)}\n`);
  }
  console.log(`${keys.length} messages in ${Math.ceil(keys.length / PER_CHUNK)} chunks`);
} else if (command === "check" || command === "assemble") {
  const glossary = glossaryOf(language);
  const translated = {};
  const problems = [];
  for (const file of chunks("en")) {
    const source = read(file);
    const target = file.replace(".en.json", `.${language}.json`);
    if (!existsSync(join(dir, target))) {
      if (command === "assemble") problems.push(`${target}: not translated yet`);
      continue;
    }
    let block;
    try {
      block = read(target);
    } catch (error) {
      problems.push(`${target}: not valid JSON (${error.message})`);
      continue;
    }
    for (const key of Object.keys(source)) problems.push(...problemsOf(key, source[key], block[key], language, glossary).map((p) => `${target} ${p}`));
    for (const key of Object.keys(block)) if (!(key in source)) problems.push(`${target} ${key}: not in this chunk`);
    Object.assign(translated, block);
  }
  if (problems.length) {
    console.error(problems.slice(0, 100).join("\n"));
    console.error(`\n${problems.length} problem(s).`);
    process.exit(1);
  }
  if (command === "assemble") {
    const name = language.replace(/-(\w)/g, (_, c) => c.toUpperCase());
    const literal = (v) => (typeof v === "string" ? JSON.stringify(v) : `{ ${Object.entries(v).map(([f, t]) => `${f}: ${JSON.stringify(t)}`).join(", ")} }`);
    const file = (variable, keys, what) =>
      [`// ${what} in ${language}, translated from English (docs/translating.md). Check with tools/check-translations.mjs.`, `export const ${variable} = {`, ...keys.map((k) => `  ${JSON.stringify(k)}: ${literal(translated[k])},`), "} as const;", ""].join("\n");
    writeFileSync(join(i18n, `messages.${language}.ts`), file(name, Object.keys(english.messages), "The interface's messages"));
    writeFileSync(join(i18n, `backend.${language}.ts`), file(`${name}Backend`, Object.keys(english.backend), "The backend's sentences"));
    console.log(`assembled ${language}`);
  } else console.log(`${Object.keys(translated).length} translated messages ok`);
} else {
  console.error("Usage: translation-chunks.mjs export DIR | check DIR LANG | assemble DIR LANG");
  process.exit(2);
}
