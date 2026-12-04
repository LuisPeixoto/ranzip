<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { type WfRun, errorText, workflowRunDelete } from "../../api.ts";
  import { nothingDeleted } from "../../deletion.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";
  import { Callout, ConfirmDelete } from "../../ui/index.ts";

  /** Confirms deleting one run of a workflow with what it ran; one still going is stopped first. */
  let {
    open = $bindable(false),
    run,
    ondone,
  }: { open?: boolean; run: WfRun | null; ondone?: () => void | Promise<void> } = $props();

  let error = $state<string | null>(null);
  let busy = $state(false);

  onOpen(
    () => open,
    () => (error = null),
  );

  const going = $derived(run?.state === "running" || run?.state === "waiting");

  async function go() {
    if (!run) return;
    busy = true;
    try {
      const done = await workflowRunDelete(run.id, going);
      if (done.kept) {
        error = nothingDeleted(done.kept);
        return;
      }
      toast.ok(t("deletion.workflow.runDeleted"));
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
  title={t("deletion.workflow.runTitle")}
  confirmLabel={going ? t("deletion.stopAndDelete") : t("deletion.workflow.runConfirm")}
  warning={going ? t("deletion.stillGoing", { count: 1 }) : null}
  gone={[t("deletion.workflow.runGone")]}
  kept={[t("deletion.workflow.runKept")]}
  {busy}
  onconfirm={go}
>
  {#if error}<Callout tone="err">{error}</Callout>{/if}
</ConfirmDelete>
