// The words for values the backend names with identifiers of its own: a screen shows these, never the identifier.
import { t } from "./i18n/index.ts";

/** What a memory is. */
export function memoryKind(kind: string): string {
  switch (kind) {
    case "fact":
      return t("words.memory.fact");
    case "preference":
      return t("words.memory.preference");
    case "learning":
      return t("words.memory.learning");
    default:
      return kind;
  }
}

/** Where a memory or a folder belongs: `global`, `project:<folder>`, `conversation:<id>`, `agent:<id>`. */
export function scopeWords(scope: string): string {
  if (scope === "global") return t("words.scope.global");
  if (scope.startsWith("project:")) return t("words.scope.project", { path: scope.slice("project:".length) });
  if (scope.startsWith("conversation:")) return t("words.scope.conversation", { id: scope.slice("conversation:".length) });
  if (scope.startsWith("agent:")) return t("words.scope.agent", { id: scope.slice("agent:".length) });
  return scope;
}

/** What happened to a file of a watched folder. */
export function fileStatus(status: string): string {
  switch (status) {
    case "indexed":
      return t("words.file.indexed");
    case "failed":
      return t("words.file.failed");
    case "skipped":
      return t("words.file.skipped");
    default:
      return status;
  }
}

/** How a piece of past work ended, as a word inside a line. */
export function endedWord(state: string): string {
  switch (state) {
    case "completed":
      return t("words.ended.completed");
    case "failed":
      return t("words.ended.failed");
    case "cancelled":
      return t("words.ended.cancelled");
    default:
      return state;
  }
}
