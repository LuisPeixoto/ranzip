// The translations the program ships (ADR-0089). Each has every message of the English catalogue and every sentence of the backend:
// a missing one is a type error here, and tools/check-translations.mjs checks the rest.
import type { backend } from "./backend.en.ts";
import { esBackend } from "./backend.es.ts";
import { ptBRBackend } from "./backend.pt-BR.ts";
import { zhCNBackend } from "./backend.zh-CN.ts";
import type { Message } from "./core.ts";
import type { Language } from "./languages.ts";
import type { en } from "./messages.en.ts";
import { es } from "./messages.es.ts";
import { ptBR } from "./messages.pt-BR.ts";
import { zhCN } from "./messages.zh-CN.ts";

/** What a translation holds: every key of the source catalogue. */
export type Translation = Record<keyof typeof en | keyof typeof backend, Message>;

const translation = (messages: object, sentences: object): Translation => ({ ...messages, ...sentences }) as Translation;

export const TRANSLATIONS: Partial<Record<Exclude<Language, "en">, Translation>> = {
  "pt-BR": translation(ptBR, ptBRBackend),
  es: translation(es, esBackend),
  "zh-CN": translation(zhCN, zhCNBackend),
};
