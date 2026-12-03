// What a deletion says to the person (ADR-0086): what went, and why the rest stayed.
import type { EraseReport, KeepReason } from "./api.ts";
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
