// What a translation must keep from English, checked the same way for a file of the app and for a block a translator is working on.
// Used by tools/check-translations.mjs and tools/translation-chunks.mjs (ADR-0089).
import { createHash } from "node:crypto";

/** The languages translated from English, and the plural forms each needs for a message that counts. */
export const LANGUAGES = { "pt-BR": ["one", "other"], es: ["one", "other"], "zh-CN": ["other"] };

const PLACEHOLDER = /\{([A-Za-z_]\w*)\}/g;
/** Commands, workflow templates and other things written in backquotes or double braces: they are copied byte for byte. */
const VERBATIM = /`[^`]*`|\{\{.*?\}\}/g;

const forms = (message) => (typeof message === "string" ? [message] : Object.values(message));
const placeholders = (text) => new Set([...text.replace(/\{\{.*?\}\}/g, "").matchAll(PLACEHOLDER)].map((m) => m[1]));
const union = (message) => new Set(forms(message).flatMap((t) => [...placeholders(t)]));
const same = (a, b) => a.size === b.size && [...a].every((x) => b.has(x));

export const hashOf = (message) => createHash("sha256").update(JSON.stringify(message)).digest("hex").slice(0, 12);

/** True when nothing in the text is a word a translator would change. */
function wordless(text, keep) {
  const rest = text.replace(VERBATIM, " ").replace(PLACEHOLDER, " ");
  const words = rest.match(/\p{L}[\p{L}'’.-]*/gu) ?? [];
  return words.every((w) => w.length < 2 || keep.has(w.replace(/[.'’-]+$/, "").toLowerCase()));
}

/**
 * The problems of one translated message. `glossary` has `keep` (words written the same in the language), `avoid` (English words
 * that must not be left in a translation, with the word to use) and `sameAsEnglish` (keys whose translation really is the English).
 */
export function problemsOf(key, english, translated, language, glossary) {
  const out = [];
  if (translated === undefined) return [`${key}: missing`];
  const plural = typeof english !== "string";
  if (plural !== (typeof translated !== "string")) return [`${key}: ${plural ? "needs its plural forms" : "is one sentence, not plural forms"}`];
  if (plural) {
    for (const form of LANGUAGES[language]) if (!translated[form]) out.push(`${key}: the plural form “${form}” is missing`);
    for (const form of Object.keys(translated)) if (!["zero", "one", "two", "few", "many", "other"].includes(form)) out.push(`${key}: “${form}” is not a plural form`);
    if (!translated.other) return out;
    const needed = placeholders(english.other);
    for (const name of needed) if (name !== "count" && !placeholders(translated.other).has(name)) out.push(`${key}: {${name}} is lost in “other”`);
  }
  if (!same(union(english), union(translated))) out.push(`${key}: the placeholders differ (${[...union(english)].join(", ") || "none"} in English, ${[...union(translated)].join(", ") || "none"} here)`);
  const copied = (message) => forms(message).flatMap((t) => t.match(VERBATIM) ?? []);
  for (const piece of new Set(copied(english))) if (!copied(translated).includes(piece)) out.push(`${key}: ${piece} must be copied as it is`);
  const first = forms(translated)[0];
  const original = forms(english)[0];
  for (const text of forms(translated)) if (!text.trim() && original.trim()) out.push(`${key}: empty`);
  if (/^\s/.test(original) !== /^\s/.test(first) || /\s$/.test(original) !== /\s$/.test(first)) out.push(`${key}: the spaces at the ends differ from English`);
  const keep = new Set(glossary.keep.map((w) => w.toLowerCase()));
  if (JSON.stringify(translated) === JSON.stringify(english) && !glossary.sameAsEnglish.includes(key) && !forms(english).every((t) => wordless(t, keep))) {
    out.push(`${key}: still in English`);
  }
  // A few sentences name what a person types (`agent:SLUG`, `org:team`, `[[provider]]`), which stays in English.
  for (const [word, use] of glossary.avoidExempt?.includes(key) ? [] : Object.entries(glossary.avoid)) {
    const pattern = new RegExp(`(?<![\\p{L}\\p{N}_./-])${word}(?![\\p{L}\\p{N}_./-])`, "iu");
    if (forms(translated).some((t) => pattern.test(t.replace(VERBATIM, " ").replace(PLACEHOLDER, " ")))) out.push(`${key}: says “${word}”; the glossary uses “${use}”`);
  }
  return out;
}

/** Names of agents, teams and workflows made from a template are limited like any other name. */
export const LIMITS = { name: 80, description: 280 };
