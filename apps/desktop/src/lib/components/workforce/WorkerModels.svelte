<script lang="ts">
  import type { ModelClass, Rank, WorkerView } from "../../api.ts";
  import { CLASSES, RANKS, classLabel, rankLabel } from "../../allocation.ts";
  import { t } from "../../i18n/index.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { workforce } from "../../stores/workforce.svelte.ts";
  import { Button, Field, Input, Select } from "../../ui/index.ts";

  /**
   * How much responsibility a worker carries, and which models it works with (ADR-0097). Each is *automatic* until a person chooses:
   * the rank follows who reports to the worker, the class follows the rank, and the model is chosen for each task.
   */
  let { view }: { view: WorkerView } = $props();

  let rank = $state<Rank | "">("");
  let cls = $state<ModelClass | "">("");
  let model = $state("");
  let busy = $state(false);
  let seen = $state("");

  // The fields start from the worker, and start again only when somebody else changed it.
  $effect(() => {
    const w = view.worker;
    const key = `${w.agent}:${w.revision}`;
    if (key === seen) return;
    seen = key;
    rank = w.rank ?? "";
    cls = w.class ?? "";
    model = w.model ?? "";
  });

  const automaticRank: Rank = $derived(view.reports.length > 0 ? "strategic" : "specialist");
  const changed = $derived(rank !== (view.worker.rank ?? "") || cls !== (view.worker.class ?? "") || model.trim() !== (view.worker.model ?? ""));

  async function save() {
    busy = true;
    try {
      const done = await workforce.edit(view.worker.agent, (f) => ({ ...f, rank: rank || null, class: cls || null, model: model.trim() || null }));
      if (done) toast.ok(t("common.saved"));
    } finally {
      busy = false;
    }
  }
</script>

<section class="flex flex-col gap-3 rounded-2xl border border-line bg-panel p-4 shadow-card" aria-label={t("allocation.worker.title")}>
  <h3 class="text-2xs font-semibold tracking-wider text-muted uppercase">{t("allocation.worker.title")}</h3>
  <div class="grid grid-cols-2 gap-3">
    <Field label={t("allocation.worker.rank")}>
      {#snippet children({ id })}
        <Select {id} bind:value={rank}>
          <option value="">{t("allocation.worker.automatic", { value: rankLabel(automaticRank) })}</option>
          {#each RANKS as r (r)}<option value={r}>{rankLabel(r)}</option>{/each}
        </Select>
      {/snippet}
    </Field>
    <Field label={t("allocation.worker.class")}>
      {#snippet children({ id })}
        <Select {id} bind:value={cls}>
          <option value="">{t("allocation.worker.automaticClass")}</option>
          {#each CLASSES as c (c)}<option value={c}>{classLabel(c)}</option>{/each}
        </Select>
      {/snippet}
    </Field>
  </div>
  <Field label={t("allocation.worker.model")} hint={t("allocation.worker.modelHint")}>
    {#snippet children({ id, describedby })}<Input {id} aria-describedby={describedby} mono bind:value={model} placeholder={t("allocation.policy.automatic")} />{/snippet}
  </Field>
  <p class="text-xs text-muted">{t("allocation.worker.costNote")}</p>
  <Button variant="primary" size="sm" class="self-start" disabled={busy || !changed} onclick={save}>{t("common.save")}</Button>
</section>
