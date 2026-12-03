<script lang="ts">
  import { t } from "../i18n/index.ts";
  import { type ModelChoices, errorText, listModels, replayRun } from "../api.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import { Button, Field, Modal, Switch } from "../ui/index.ts";
  import { onOpen } from "../ui/onOpen.svelte.ts";

  let { open = $bindable(false), runId }: { open: boolean; runId: string } = $props();

  let choices = $state<ModelChoices | null>(null);
  let model = $state("demo");
  let live = $state(false);
  let busy = $state(false);

  onOpen(
    () => open,
    () => {
      listModels().then(
        (found) => (choices = found),
        (e) => toast.err(errorText(e)),
      );
    },
  );

  async function start() {
    busy = true;
    try {
      const made = await replayRun(runId, model, live);
      open = false;
      await store.refreshList();
      void store.select(made.id);
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title={t("replayModal.title")} icon="refresh" size="md">
  <div class="space-y-4">
    <Field label={t("replayModal.model")} required>
      {#snippet children(f)}
        <select id={f.id} bind:value={model} class="w-full rounded-lg border border-line bg-panel px-3 py-2 text-base">
          <option value="demo">{t("agents.agentDefinition.demoBuiltInNo")}</option>
          {#each choices?.aliases ?? [] as a (a)}<option value={a}>{a}</option>{/each}
          {#each choices?.routes ?? [] as r (r)}<option value={"route:" + r}>{t("agents.agentDefinition.route", { name: r })}</option>{/each}
          {#each choices?.models ?? [] as m (m.reference)}<option value={m.reference}>{m.reference}</option>{/each}
        </select>
      {/snippet}
    </Field>
    <div>
      <Switch bind:checked={live}>{t("replayModal.toolsLive")}</Switch>
      <p class="mt-1.5 text-sm text-muted">{t("replayModal.toolsLiveHint")}</p>
    </div>
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon="play" loading={busy} onclick={start}>{t("replayModal.start")}</Button>
  {/snippet}
</Modal>
