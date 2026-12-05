// Checks every translation against English (ADR-0089). Run with `node --experimental-strip-types tools/check-translations.mjs`.
// `--stamp <language>` records which English each translation was made from, after it was checked by a person.
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { catalogueTexts } from "./backend-sentences.mjs";
import { LANGUAGES, LIMITS, hashOf, problemsOf } from "./lib/translations.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const i18n = join(root, "apps/desktop/src/lib/i18n");
const load = async (file, name) => (await import(pathToFileURL(join(i18n, file)))) [name];

const camel = (language) => language.replace(/-(\w)/g, (_, c) => c.toUpperCase());
export const sources = async () => ({ messages: await load("messages.en.ts", "en"), backend: await load("backend.en.ts", "backend") });
export const glossaryOf = (language) => JSON.parse(readFileSync(join(root, `tools/translations/${language}.glossary.json`), "utf8"));

const stampsFile = (language) => join(root, `tools/translations/${language}.stamps.json`);

/** The keys whose text names something made from a template, with how long it may be. */
function limited(backend) {
  const byText = new Map(Object.entries(backend).map(([key, text]) => [text, key]));
  const texts = catalogueTexts({ named: true });
  return texts.flatMap(({ field, text }) => (byText.has(text) ? [[byText.get(text), LIMITS[field]]] : []));
}

async function main() {
  const stampOnly = process.argv.indexOf("--stamp");
  const english = await sources();
  const all = { ...english.messages, ...english.backend };
  const problems = [];
  const present = Object.keys(LANGUAGES).filter((language) => existsSync(join(i18n, `messages.${language}.ts`)));
  for (const language of present) {
    const name = camel(language);
    const translated = { ...(await load(`messages.${language}.ts`, name)), ...(await load(`backend.${language}.ts`, `${name}Backend`)) };
    if (stampOnly >= 0 && process.argv[stampOnly + 1] === language) {
      const stamps = Object.fromEntries(Object.keys(all).sort().map((key) => [key, hashOf(all[key])]));
      writeFileSync(stampsFile(language), `${JSON.stringify(stamps, null, 1)}\n`);
    }
    const stamps = existsSync(stampsFile(language)) ? JSON.parse(readFileSync(stampsFile(language), "utf8")) : {};
    const glossary = glossaryOf(language);
    for (const [key, source] of Object.entries(all)) {
      problems.push(...problemsOf(key, source, translated[key], language, glossary).map((p) => `${language} ${p}`));
      if (translated[key] !== undefined && stamps[key] !== hashOf(source)) problems.push(`${language} ${key}: stale, English changed since it was translated`);
    }
    for (const key of Object.keys(translated)) if (!(key in all)) problems.push(`${language} ${key}: no such message in English`);
    for (const [key, limit] of limited(english.backend)) {
      const text = translated[key];
      if (typeof text === "string" && [...text].length > limit) problems.push(`${language} ${key}: ${[...text].length} characters, ${limit} at most`);
    }
  }
  if (problems.length) {
    console.error(problems.slice(0, 200).join("\n"));
    console.error(`\n${problems.length} problem(s) in the translations. See docs/translating.md.`);
    process.exit(1);
  }
  console.log(`translations ok (${present.join(", ") || "none yet"}; ${Object.keys(all).length} messages)`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) await main();
