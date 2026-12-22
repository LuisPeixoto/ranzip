// What New run tells a person before they start: where the conversation goes, and what the run may use. Pure, tested in newRun.test.ts.
import type { ModelRow } from "./api.ts";
import { t as tr } from "./i18n/index.ts";

export type Destination =
  | { kind: "demo" }
  | { kind: "local"; provider: string }
  | { kind: "cloud"; provider: string }
  /** An alias or a route: where it ends up is decided by the router, not known here. */
  | { kind: "routed"; name: string }
  | { kind: "none" };

const PROVIDER_NAMES: Record<string, string> = { anthropic: tr("newRun.anthropic"), openai: tr("newRun.openai"), gemini: tr("newRun.gemini"), ollama: tr("newRun.ollama") };

/** `anthropic` becomes "Anthropic"; a provider this does not know keeps its own name. */
export const providerName = (id: string): string => PROVIDER_NAMES[id] ?? id;

/**
 * Where the conversation of a run goes. `model` is what the person chose ("" means the default), `defaultRef` what the default means
 * (a `provider/model` reference, an alias, or nothing), `models` the catalogue that says which are local.
 */
export function destination(model: string, defaultRef: string | null, models: readonly Pick<ModelRow, "reference" | "local">[]): Destination {
  const ref = model || defaultRef;
  if (!ref) return { kind: "demo" };
  if (ref === "demo") return { kind: "demo" };
  if (ref.startsWith("route:")) return { kind: "routed", name: ref.slice(6) };
  const slash = ref.indexOf("/");
  if (slash < 0) return { kind: "routed", name: ref };
  const provider = ref.slice(0, slash);
  const row = models.find((m) => m.reference === ref);
  return row?.local || provider === "ollama" ? { kind: "local", provider } : { kind: "cloud", provider };
}

/** No AI is connected: a task would be answered by the demonstration. */
export function noAi(defaultRef: string | null, models: readonly Pick<ModelRow, "reference" | "local" | "usable">[]): boolean {
  return destination("", defaultRef, models).kind === "demo" && !models.some((m) => m.usable);
}

/** Whether a built-in tool is granted unless the person says otherwise: file and git tools need a folder of their own, so they start off. */
export const onByDefault = (id: string): boolean => !(id.startsWith("workspace.") || id.startsWith("git."));

/** What a task started from Home may use: the built-in and memory tools that are on by default, never a connected server's. */
export function homeTools(tools: readonly { id: string; source?: { kind: string } | null }[]): string[] {
  return tools.filter((tool) => (!tool.source || tool.source.kind === "builtin" || tool.source.kind === "memory") && onByDefault(tool.id)).map((tool) => tool.id);
}

/** What a task started in the app may cost until the person chooses otherwise, in dollars as the pickers hold it. */
export const DEFAULT_BUDGET = "0.5";

/** Whether the default budget may be put on a task for `model` ("" is the default model). A model with no known price is
 * refused when a limit is set, so it gets none unless the person chooses one. */
export function canLimit(model: string, defaultRef: string | null, models: readonly Pick<ModelRow, "reference" | "price_known" | "local">[]): boolean {
  const row = models.find((m) => m.reference === (model || defaultRef));
  return !row || row.local || row.price_known;
}

/** How many of the chosen tools ask first, and how many are granted in all. */
export function grantSummary(tools: readonly { requires_approval: boolean }[]): { granted: number; asks: number } {
  return { granted: tools.length, asks: tools.filter((t) => t.requires_approval).length };
}
