// The translations the program ships (ADR-0089). Each has every message of the English catalogue and every sentence of the backend:
// a missing one is a type error here, and tools/check-translations.mjs checks the rest.
import type { backend } from "./backend.en.ts";
import type { Message } from "./core.ts";
import type { Language } from "./languages.ts";
import type { en } from "./messages.en.ts";

/** What a translation holds: every key of the source catalogue. */
export type Translation = Record<keyof typeof en | keyof typeof backend, Message>;

export const TRANSLATIONS: Partial<Record<Exclude<Language, "en">, Translation>> = {};
