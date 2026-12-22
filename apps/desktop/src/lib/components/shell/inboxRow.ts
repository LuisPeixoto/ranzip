// One thing that waits for a person, as the bell says it, and where deciding on it happens.
import { t } from "../../i18n/index.ts";
import type { InboxItem } from "../../inbox.ts";
import { integrations } from "../../stores/integrations.svelte.ts";
import { store } from "../../stores/runs.svelte.ts";

export function inboxRow(item: InboxItem): { title: string; detail: string; mono: boolean } {
  switch (item.kind) {
    case "approval":
      return { title: t("shell.bell.wantsToAct", { who: item.agent ?? t("shell.bell.aTask") }), detail: [item.tool, item.target].filter(Boolean).join(" "), mono: true };
    case "ask":
      return { title: t("shell.bell.wantsToAct", { who: item.server }), detail: item.tool, mono: true };
    case "workflow":
      return { title: item.title, detail: item.message || item.workflow, mono: false };
    case "plan":
      return { title: item.title, detail: item.what === "step" ? item.stepTitle : t("inbox.planWaits"), mono: false };
    case "work":
      return { title: item.title, detail: "", mono: false };
    case "task":
      return { title: item.title, detail: `${item.key} · ${item.project}`, mono: false };
    default:
      return { title: item.server, detail: item.why === "login" ? t("inbox.needsYouToSign") : t("inbox.toolsToReviewBefore", { count: item.tools }), mono: false };
  }
}

/** Opens the screen where the item is decided. Nothing is approved from the bell. */
export function openInboxItem(item: InboxItem): void {
  if (item.kind === "approval") void store.select(item.root);
  else if (item.kind === "ask") void store.select(item.execution);
  else if (item.kind === "workflow") store.showWorkflows("run", null, item.run);
  else if (item.kind === "plan") store.showAssistant(item.conversation);
  else if (item.kind === "work") store.showWork(item.work, item.what === "outbox" || item.what === "doubt");
  else if (item.kind === "task") store.showProjects(item.key.slice(0, item.key.lastIndexOf("-")), "board", item.key);
  else {
    store.showIntegrations("connected");
    void integrations.open(item.server);
  }
}
