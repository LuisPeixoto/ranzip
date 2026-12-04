<script lang="ts">
  import { type DraftModel, MAX_ASKED } from "../../draft.ts";
  import { t } from "../../i18n/index.ts";
  import { Button, Field, Select, Textarea } from "../../ui/index.ts";

  /** What the agent should do, in the person's words, and the model that drafts it. */
  let { asked = $bindable(""), model = $bindable(""), models, onproviders }: { asked?: string; model?: string; models: DraftModel[]; onproviders: () => void } = $props();

  const label = (m: DraftModel) => (m.kind === "alias" ? t("agents.agentDefinition.alias", { name: m.name }) : m.kind === "route" ? t("agents.agentDefinition.route", { name: m.name }) : m.name);
</script>

<div class="space-y-4">
  <Field label={t("agents.describe.what")} hint={t("agents.describe.whatHint")}>
    {#snippet children(f)}<Textarea id={f.id} rows={5} bind:value={asked} maxlength={MAX_ASKED} aria-describedby={f.describedby} />{/snippet}
  </Field>
  {#if models.length}
    <Field label={t("agents.describe.model")} hint={t("agents.describe.modelHint")}>
      {#snippet children(f)}
        <Select id={f.id} bind:value={model} aria-describedby={f.describedby}>
          {#each models as m (m.value)}<option value={m.value}>{label(m)}</option>{/each}
        </Select>
      {/snippet}
    </Field>
  {:else}
    <div class="flex flex-wrap items-center gap-3 rounded-xl border border-dashed border-line px-3 py-3">
      <p class="min-w-0 flex-1 text-sm text-muted">{t("agents.describe.noModels")}</p>
      <Button size="sm" icon="cloud" onclick={onproviders}>{t("agents.describe.openProviders")}</Button>
    </div>
  {/if}
</div>
