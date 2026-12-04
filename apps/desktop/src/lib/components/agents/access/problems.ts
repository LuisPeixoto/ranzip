import type { AccessProblem } from "../../../api.ts";
import { t } from "../../../i18n/index.ts";

/** Why an entry will not do what it says, in words. */
export function explain(p: AccessProblem): string {
  const detail = p.detail;
  switch (p.kind) {
    case "invalid":
      return detail;
    case "missing_server":
      return t("access.problem.missingServer", { detail });
    case "server_off":
      return t("access.problem.serverOff", { detail });
    case "missing_agent":
      return t("access.problem.missingAgent", { detail });
    case "missing_project":
      return t("access.problem.missingProject", { detail });
    case "missing_connection":
      if (detail === "database") return t("access.problem.noDatabase");
      if (detail === "repository") return t("access.problem.noRepository");
      if (p.entry.startsWith("db:")) return t("access.problem.missingDatabase", { detail });
      return t("access.problem.missingConnection", { detail });
    case "unreviewed":
      return t("access.problem.unreviewed", { detail });
    case "unknown_tool":
      return t("access.problem.unknownTool");
  }
}
