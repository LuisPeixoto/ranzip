import type { Dropped, ModelChoices } from "./api.ts";
import { t } from "./i18n/index.ts";

export const MAX_ASKED = 4000;

export interface DraftModel {
  value: string;
  kind: "alias" | "route" | "model";
  name: string;
}

/** The models that can draft: what `default` means first, then aliases, routes and models. The simulated model cannot. */
export function draftModels(choices: ModelChoices | null): DraftModel[] {
  if (!choices) return [];
  const aliases = choices.aliases.filter((name) => name !== "default");
  const meant = (choices.default as { Ok?: string }).Ok !== undefined;
  if (choices.aliases.includes("default") || meant) aliases.unshift("default");
  return [
    ...aliases.map((name): DraftModel => ({ value: name, kind: "alias", name })),
    ...choices.routes.map((name): DraftModel => ({ value: `route:${name}`, kind: "route", name })),
    ...choices.models.map((m): DraftModel => ({ value: m.reference, kind: "model", name: m.reference })),
  ];
}

/** The sentence for something a draft was not given. */
export function droppedLine(item: Dropped): string {
  if (item.kind === "server") return t("agents.draft.server", { name: item.value });
  if (item.kind === "site") return t("agents.draft.site", { host: item.value });
  return t("agents.draft.level", { level: item.value });
}
