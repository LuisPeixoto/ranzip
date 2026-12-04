// What agents learned that waits for a person (ADR-0085). The runs store refreshes it with the rest of the Inbox.
import { type WaitingMemory, errorText, reviewMemory, waitingMemory } from "../api.ts";
import { t } from "../i18n/index.ts";
import { toast } from "./toast.svelte.ts";

class LearningStore {
  waiting = $state<WaitingMemory[]>([]);
  /** The ids being answered. */
  busy = $state<string[]>([]);

  async refresh(): Promise<void> {
    const found = await waitingMemory();
    // A new list only when something changed, so that what reads it is not redone on every look.
    if (found.map((m) => m.id).join() !== this.waiting.map((m) => m.id).join()) this.waiting = found;
  }

  async review(ids: string[], approve: boolean): Promise<void> {
    this.busy = ids;
    try {
      const count = await reviewMemory(ids, approve);
      toast.ok(approve ? t("learning.waiting.kept", { count }) : t("learning.waiting.refused", { count }));
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      this.busy = [];
      await this.refresh().catch((e) => toast.err(errorText(e)));
    }
  }
}

export const learning = new LearningStore();
