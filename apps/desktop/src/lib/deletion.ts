// What a deletion says to the person (ADR-0086): what went, and why the rest stayed.
import type { AgentUses, EraseReport, KeepReason, ProviderRemoval, WorkflowUses } from "./api.ts";
import { fmt, type Key, t } from "./i18n/index.ts";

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
  const list = (names: string[]) => fmt.series(names);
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

/** What the dialog that deletes an agent says, with the choices the person has ticked. `blocked` means it cannot go yet. */
export function agentSummary(
  uses: AgentUses,
  choices: { conversations: boolean; memory: boolean },
): { gone: string[]; kept: string[]; warning: string | null; blocked: boolean } {
  const list = (names: string[]) => fmt.series(names);
  if (uses.reports.length || uses.leads) {
    const why = uses.reports.length
      ? t("deletion.agent.blockedReports", { names: list(uses.reports) })
      : t("deletion.agent.blockedLeads", { department: uses.leads ?? "" });
    return { gone: [], kept: [], warning: why, blocked: true };
  }
  const gone = [t("deletion.agent.gone")];
  const kept = [t("deletion.agent.keptRuns")];
  if (uses.worker) gone.push(t("deletion.agent.worker"));
  if (uses.conversations) {
    (choices.conversations ? gone : kept).push(t("deletion.agent.conversations", { count: uses.conversations }));
  }
  if (uses.memories) (choices.memory ? gone : kept).push(t("deletion.agent.memories", { count: uses.memories }));
  const warnings: string[] = [];
  if (uses.teams.length) warnings.push(t("deletion.agent.teams", { names: list(uses.teams) }));
  if (uses.workflows.length) warnings.push(t("deletion.agent.workflows", { names: list(uses.workflows) }));
  if (uses.delegators.length) warnings.push(t("deletion.agent.delegators", { names: list(uses.delegators) }));
  if (choices.conversations && uses.running) warnings.push(t("deletion.stillGoing", { count: uses.running }));
  return { gone, kept, warning: warnings.join(" ") || null, blocked: false };
}

/** What the dialog that deletes a workflow says. */
export function workflowSummary(uses: WorkflowUses): { gone: string[]; kept: string[]; warning: string | null } {
  const gone = [t("deletion.workflow.gone")];
  if (uses.runs) gone.push(t("deletion.workflow.runs", { count: uses.runs }));
  const warnings: string[] = [];
  if (uses.used_by.length) warnings.push(t("deletion.workflow.usedBy", { names: fmt.series(uses.used_by) }));
  if (uses.active) warnings.push(t("deletion.stillGoing", { count: uses.active }));
  return { gone, kept: [t("deletion.workflow.keptNumbers")], warning: warnings.join(" ") || null };
}

/** Why nothing of a workflow or of its run was deleted. */
export function nothingDeleted(why: KeepReason): string {
  return t("deletion.nothing", { why: t(WHY[why]) });
}
