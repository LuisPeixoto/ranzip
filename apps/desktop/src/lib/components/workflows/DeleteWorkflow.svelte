<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { type WorkflowUses, errorText, workflowRemove, workflowUses } from "../../api.ts";
  import { nothingDeleted, workflowSummary } from "../../deletion.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";
  import { Callout, ConfirmDelete, Skeleton } from "../../ui/index.ts";

  /** Confirms deleting a workflow with its runs, saying which other workflows name it. */
  let {
    open = $bindable(false),
    id,
    name,
    ondone,
  }: { open?: boolean; id: string; name: string; ondone?: () => void | Promise<void> } = $props();

  let uses = $state<WorkflowUses | null>(null);
  let error = $state<string | null>(null);
  let busy = $state(false);

  onOpen(
    () => open,
    () => {
      uses = null;
      error = null;
      void load(id);
    },
  );

  async function load(of: string) {
    try {
      const found = await workflowUses(of);
      if (of === id) uses = found;
    } catch (e) {
      error = errorText(e);
    }
  }

  const summary = $derived(uses ? workflowSummary(uses) : null);

  async function go() {
    if (!uses) return;
    busy = true;
    try {
      const done = await workflowRemove(id, uses.active > 0);
      if (done.kept) {
        error = nothingDeleted(done.kept);
        return;
      }
      toast.ok(t("deletion.workflow.deleted", { name }));
      open = false;
      await ondone?.();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<ConfirmDelete
  bind:open
  title={t("deletion.workflow.title", { name })}
  confirmLabel={uses?.active ? t("deletion.stopAndDelete") : t("deletion.workflow.confirm")}
  warning={summary?.warning}
  gone={summary?.gone ?? []}
  kept={summary?.kept ?? []}
  disabled={!summary}
  {busy}
  onconfirm={go}
>
  {#if error}<Callout tone="err">{error}</Callout>{/if}
  {#if !uses && !error}<Skeleton class="h-16 rounded-lg" />{/if}
</ConfirmDelete>
