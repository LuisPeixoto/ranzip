// What a failed command tells the interface (ADR-0040). Pure: the node tests read it, and `api.ts` re-exports it.
import { knows, said, t } from "./i18n/index.ts";

/** The values of a coded error that are sentences of their own (what went wrong, why), rather than names or numbers. */
const SENTENCES = new Set(["detail", "why", "message", "error"]);

/** What a command rejects with: a stable code, the values for its sentence, and the English sentence the command line would print. */
export interface UiError {
  code: string;
  args: Record<string, string>;
  message: string;
}

const isUiError = (value: unknown): value is UiError =>
  typeof value === "object" && value !== null && typeof (value as UiError).code === "string" && typeof (value as UiError).message === "string";

/** The code of what an invoke rejected with, for a screen that marks the field it is about. */
export function errorCode(error: unknown): string | null {
  return isUiError(error) ? error.code : null;
}

/** Turn whatever an invoke rejected with into a sentence in the active language. A code this interface does not know shows its English sentence. */
export function errorText(error: unknown): string {
  if (isUiError(error)) {
    const key = `reason.${error.code}`;
    if (!knows(key)) return said(error.message);
    return t(key, Object.fromEntries(Object.entries(error.args).map(([name, value]) => [name, SENTENCES.has(name) ? said(value) : value])));
  }
  return typeof error === "string" ? said(error) : error instanceof Error ? error.message : JSON.stringify(error);
}
