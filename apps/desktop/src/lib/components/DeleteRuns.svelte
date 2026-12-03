<script lang="ts">
  import { t } from "../i18n/index.ts";
  import { isFinished } from "../format.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { ConfirmDelete } from "../ui/index.ts";
  import type { Execution } from "../api.ts";

  /** Confirms deleting the runs it is given, or every finished one. One that is still going is stopped first, and the dialog says so. */
  let {
    open = $bindable(false),
    runs = [],
    allFinished = false,
    ondone,
  }: { open?: boolean; runs?: Execution[]; allFinished?: boolean; ondone?: () => void } = $props();

  const going = $derived(allFinished ? 0 : runs.filter((r) => !isFinished(r.state)).length);
  const title = $derived(allFinished ? t("deletion.allFinishedTitle") : t("deletion.runsTitle", { count: runs.length }));
  const confirm = $derived(allFinished ? t("deletion.allFinishedConfirm") : going ? t("deletion.stopAndDelete") : t("deletion.runsConfirm", { count: runs.length }));

  async function go() {
    const ok = allFinished ? await store.deleteFinishedRuns() : await store.deleteRuns(runs.map((r) => r.id), going > 0);
    if (ok) {
      open = false;
      ondone?.();
    }
  }
</script>

<ConfirmDelete
  bind:open
  {title}
  confirmLabel={confirm}
  warning={going ? t("deletion.stillGoing", { count: going }) : null}
  gone={[t("deletion.runs.goneContent"), t("deletion.runs.goneTraces")]}
  kept={[t("deletion.runs.keptNumbers"), t("deletion.runs.keptWork")]}
  busy={store.busy}
  onconfirm={go}
/>
