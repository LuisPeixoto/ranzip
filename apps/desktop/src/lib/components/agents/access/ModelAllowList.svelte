<script lang="ts">
  import { t } from "../../../i18n/index.ts";
  import { store } from "../../../stores/runs.svelte.ts";
  import { Chip, Field, Select } from "../../../ui/index.ts";

  /** The models an agent may use, picked from the ones there are. Empty means any. */
  let { allowed, onchange }: { allowed: string[]; onchange: (next: string[]) => void } = $props();

  const models = $derived((store.models?.models ?? []).map((m) => m.reference));
  const providers = $derived([...new Set(models.filter((m) => m.includes("/")).map((m) => m.split("/")[0]))]);

  function pick(event: Event) {
    const select = event.target as HTMLSelectElement;
    if (select.value && !allowed.includes(select.value)) onchange([...allowed, select.value]);
    select.value = "";
  }
</script>

<Field label={t("agents.agentDefinition.modelsItMayUse")} hint={allowed.length ? t("access.models.hint") : t("access.models.any")}>
  {#snippet children(f)}
    {#if allowed.length}
      <div class="flex flex-wrap gap-1.5">
        {#each allowed as entry (entry)}<Chip selected onremove={() => onchange(allowed.filter((a) => a !== entry))}>{entry}</Chip>{/each}
      </div>
    {/if}
    <Select id={f.id} onchange={pick}>
      <option value="">{t("access.models.add")}</option>
      <option value="demo">{t("agents.agentDefinition.demoBuiltInNo")}</option>
      {#each providers as p (p)}<option value={`${p}/*`}>{t("access.models.allOf", { provider: p })}</option>{/each}
      {#each models as m (m)}<option value={m}>{m}</option>{/each}
    </Select>
  {/snippet}
</Field>
