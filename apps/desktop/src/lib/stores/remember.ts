import { type Decided, errorText } from "../api.ts";
import { t } from "../i18n/index.ts";
import { agents } from "./agents.svelte.ts";
import { toast } from "./toast.svelte.ts";

/** Say what became of "approve and don't ask again", and show the agent's new version where agents are listed. */
export async function announceRemembered(decided: Decided): Promise<void> {
  if (decided.saved) toast.ok(t("approvalCard.willNotAskAgain", decided.saved));
  if (decided.not_saved) toast.err(t("approvalCard.freedButNotSaved", { detail: errorText(decided.not_saved) }));
  if (decided.saved) await agents.reload();
}
