// The interface's text and formats (ADR-0040). `t("runs.title")` gives a message of the active locale; every sentence a person reads is in a
// catalogue, none in a component. English is the source and the fallback for any key another language lacks.
//
// The locale is read once, when the app starts, and changing it reloads the window: nothing here is reactive, so any module may call `t`
// while it is being set up, and the node tests of the helpers run without a browser.
import { type Args, type Catalogue, type Message, type Part, detectLocale, pick, pseudoCatalogue, render, segments } from "./core.ts";
import { type Formats, formatsFor } from "./format.ts";
import { backend } from "./backend.en.ts";
import { type Language, LANGUAGE_NAMES } from "./languages.ts";
import { en } from "./messages.en.ts";
import { recognize } from "./said.ts";
import { TRANSLATIONS } from "./translations.ts";

export type { Args, Catalogue, Message, Part } from "./core.ts";
export type { Formats } from "./format.ts";
export { type Language, LANGUAGE_NAMES } from "./languages.ts";

/** The source catalogue: the interface's own messages, and the sentences of the backend (ADR-0088). */
const source = { ...en, ...backend };

/** Every key of the source catalogue. */
export type Key = keyof typeof source;

/** Every locale: the languages, and the pseudo-locale that tests and screenshots use to find text that does not fit. */
export type Locale = Language | "en-XA";

/** What a person chose: a language, or the system's. */
export type Preference = Language | "system";

const STORAGE_KEY = "ranzip.locale";

/** The languages the program can be shown in. */
export const available = (): Language[] => (Object.keys(LANGUAGE_NAMES) as Language[]).filter((code) => code === "en" || code in TRANSLATIONS);

const isChoice = (value: string | null | undefined): value is Locale => value === "en-XA" || (available() as string[]).includes(value ?? "");

/** The language the system asks for, among those the program has. Without a browser (the tests) it is English. */
export function systemLanguage(): Language {
  if (typeof document === "undefined") return "en";
  return detectLocale(globalThis.navigator?.languages ?? [], available()) as Language;
}

/** What the person chose in Settings; the system's language until they choose. */
export function preference(): Preference {
  try {
    const stored = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (isChoice(stored) && stored !== "en-XA") return stored as Language;
  } catch {
    // A browser with storage blocked: the system's language.
  }
  return "system";
}

function chosen(): Locale {
  // A build for screenshots can ask for a locale (`VITE_START_LOCALE=en-XA`); a person's choice is remembered in storage.
  const asked = (import.meta as { env?: Record<string, string | undefined> }).env?.VITE_START_LOCALE;
  if (isChoice(asked)) return asked;
  try {
    const stored = globalThis.localStorage?.getItem(STORAGE_KEY);
    if (isChoice(stored)) return stored;
  } catch {
    // Storage blocked: the system's language.
  }
  return systemLanguage();
}

function catalogueOf(next: Locale): Catalogue {
  if (next === "en-XA") return pseudoCatalogue(source);
  return next === "en" ? source : (TRANSLATIONS[next] ?? source);
}

let current: Locale = chosen();
let catalogue: Catalogue = catalogueOf(current);
let formats: Formats = formatsFor(current);
announce();

/** The page says which language it is in, for screen readers, the browser's own hyphenation and the fonts of Chinese. */
function announce(): void {
  try {
    if (typeof document !== "undefined") document.documentElement.lang = current === "en-XA" ? "en" : current;
  } catch {
    // No document (the tests): nothing to say.
  }
}

/** The active locale. */
export const locale = (): Locale => current;

/** Use a locale in this program (tests, and the start of the app). The app itself changes language by remembering it and reloading. */
export function useLocale(next: Locale): void {
  current = next;
  catalogue = catalogueOf(next);
  formats = formatsFor(next);
  announce();
}

/** Remember what the person chose, and say which language that means now. */
export function rememberPreference(next: Preference): Language {
  try {
    if (next === "system") globalThis.localStorage?.removeItem(STORAGE_KEY);
    else globalThis.localStorage?.setItem(STORAGE_KEY, next);
  } catch {
    // Not remembered; the window still shows what it shows.
  }
  return next === "system" ? systemLanguage() : next;
}

/** True when this is a key of the catalogue: for a code that a newer backend may send and this interface does not know yet. */
export const knows = (key: string): key is Key => key in source;

/** The message of a key, filled in. A key with plural forms needs a `count`. */
export function t(key: Key, args?: Args): string {
  const message: Message | undefined = catalogue[key] ?? source[key];
  return message === undefined ? key : render(message, current === "en-XA" ? "en" : current, args);
}

/** The message of a key cut at the placeholders `args` does not fill: the parts a screen draws itself (see Rich.svelte). */
export function parts(key: Key, args?: Args): Part[] {
  const message: Message | undefined = catalogue[key] ?? source[key];
  return message === undefined ? [{ text: key }] : segments(pick(message, current === "en-XA" ? "en" : current, args), args);
}

/**
 * A sentence the backend said, in the person's language: recognised in the table generated from its sources, and written again with the
 * same values (a value that is itself such a sentence too). English is left exactly as it came, and what is not recognised as well.
 */
export function said(text: string, depth = 0): string {
  if (current === "en" || !text || depth > 4) return text;
  const found = recognize(text);
  if (!found) return text;
  return t(found.key, Object.fromEntries(Object.entries(found.args).map(([name, value]) => [name, said(value, depth + 1)])));
}

/** Formatters for the active locale. */
export const fmt: Formats = new Proxy({} as Formats, {
  get: (_target, name: string) => (formats as unknown as Record<string, unknown>)[name],
});
