<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import type { Work } from "../../api.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { oneLine } from "../../work.ts";
  import { Button, Callout, Modal } from "../../ui/index.ts";

  /** Take back a delivery: the branch the work added to the repository is removed, if it is still what was delivered. Nothing else of the
   * repository is touched, and what was already sent from the outbox is not taken back. */
  let { open = $bindable(false), item }: { open?: boolean; item: Work } = $props();

  const branch = $derived(item.workspace?.branch ?? "");

  async function undo() {
    const removed = await work.undoDelivery(item.id);
    if (removed === null) return;
    toast.ok(t("review.undo.done", { branch: oneLine(removed) }));
    open = false;
  }
</script>

<Modal bind:open title={t("review.undo.title")} icon="undo" size="sm">
  <div class="flex flex-col gap-3">
    <p class="text-base">{t("review.undo.text", { branch: oneLine(branch) })}</p>
    <Callout tone="info">{t("review.undo.only")}</Callout>
    <p class="text-sm text-muted">{t("review.undo.sentStays")}</p>
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="danger" icon="undo" loading={work.busy} disabled={work.busy} onclick={undo}>{t("review.undo.button")}</Button>
  {/snippet}
</Modal>
