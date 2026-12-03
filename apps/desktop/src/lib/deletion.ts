// What a deletion says to the person (ADR-0086): what went, and why the rest stayed.
import type { EraseReport, KeepReason, ProviderRemoval } from "./api.ts";
import { type Key, t } from "./i18n/index.ts";

const WHY: Record<KeepReason, Key> = {
  missing: "deletion.why.missing",
  sub_run: "deletion.why.subRun",
  active: "deletion.why.active",
  workflow: "deletion.why.workflow",
  task: "deletion.why.task",
  report: "deletion.why.report",
};

/** One sentence for what was deleted (none when nothing was), and one for what was left and why (none when nothing was). */
export function eraseSummary(report: EraseReport): { done: string | null; left: string | null } {
  const runs = report.deleted.length ? t("deletion.deletedRuns", { count: report.deleted.length }) : null;
  const done = runs && report.forgotten ? t("deletion.andForgot", { runs, count: report.forgotten }) : runs;
  if (!report.kept.length) return { done, left: null };
  const reasons = [...new Set(report.kept.map((k) => k.why))].map((why) => t(WHY[why]));
  return { done, left: t("deletion.keptRuns", { count: report.kept.length, why: reasons.join("; ") }) };
}

/** What the dialog that removes a provider says: what goes, what stays, and where it is used. */
export function providerSummary(removal: ProviderRemoval): { gone: string[]; kept: string[]; warning: string | null } {
  const list = (names: string[]) => names.join(", ");
  const gone = [removal.built_in ? t("deletion.provider.goneBuiltIn") : t("deletion.provider.gone")];
  if (removal.accounts.length) gone.push(t("deletion.provider.accounts", { count: removal.accounts.length, names: list(removal.accounts) }));
  if (removal.key) gone.push(t("deletion.provider.key"));
  if (removal.aliases_removed.length) gone.push(t("deletion.provider.aliases", { names: list(removal.aliases_removed) }));
  if (removal.routes_removed.length) gone.push(t("deletion.provider.routesRemoved", { names: list(removal.routes_removed) }));
  if (removal.routes_changed.length) gone.push(t("deletion.provider.routesChanged", { names: list(removal.routes_changed) }));
  const warnings: string[] = [];
  if (removal.agents.length) warnings.push(t("deletion.provider.agents", { count: removal.agents.length, names: list(removal.agents) }));
  if (removal.embeddings) warnings.push(t("deletion.provider.embeddings"));
  return { gone, kept: [t("deletion.provider.keptRuns"), t("deletion.provider.keptVariables")], warning: warnings.join(" ") || null };
}
