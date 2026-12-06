<script lang="ts">
  import { errorText } from "../../api.ts";
  import { MAX_STEPS, costToMicros, microsToCost, stepsFrom } from "../../assistantSettings.ts";
  import { t } from "../../i18n/index.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { assistant } from "../../stores/assistant.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Card, Field, Input } from "../../ui/index.ts";

  const saved = $derived(settingsStore.value?.assistant ?? null);
  let model = $state("");
  let steps = $state("");
  let cost = $state("");
  let saving = $state(false);

  // The fields show what is saved, and are set again only when what is saved is something else: saving another card writes a new copy of the same
  // settings, and that must not wipe what is being typed here.
  const savedKey = $derived(saved ? JSON.stringify(saved) : "");
  $effect(() => {
    if (savedKey === "") return;
    const now = JSON.parse(savedKey) as NonNullable<typeof saved>;
    model = now.model ?? "";
    steps = String(now.max_iterations);
    cost = microsToCost(now.max_cost_micros);
  });

  const parsedSteps = $derived(stepsFrom(steps));
  const parsedCost = $derived(costToMicros(cost));
  const changed = $derived(saved !== null && (model.trim() !== (saved.model ?? "") || parsedSteps !== saved.max_iterations || parsedCost !== saved.max_cost_micros));

  async function save() {
    if (parsedSteps === undefined || parsedCost === undefined) return;
    saving = true;
    try {
      await settingsStore.save((s) => ({ ...s, assistant: { model: model.trim() === "" ? null : model.trim(), max_iterations: parsedSteps, max_cost_micros: parsedCost } }));
      toast.ok(t("settings.assistant.saved"));
      // A model that cannot be used is found out here, not by the first question.
      await assistant.checkReady();
    } catch (error) {
      toast.err(errorText(error));
      await settingsStore.load();
    } finally {
      saving = false;
    }
  }
</script>

<Card title={t("settings.assistant.title")} icon="sparkles">
  <p class="mb-3 text-base text-muted">{t("settings.assistant.intro")}</p>
  <div class="grid max-w-xl gap-3">
    <Field label={t("settings.assistant.model")} hint={t("settings.assistant.modelHint")}>
      {#snippet children(f)}<Input id={f.id} mono bind:value={model} placeholder={t("settings.assistant.modelPlaceholder")} disabled={saved === null} />{/snippet}
    </Field>
    <Field label={t("settings.assistant.steps")} hint={parsedSteps === undefined ? t("settings.assistant.badSteps", { max: MAX_STEPS }) : t("settings.assistant.stepsHint", { max: MAX_STEPS })}>
      {#snippet children(f)}<Input id={f.id} mono inputmode="numeric" bind:value={steps} invalid={parsedSteps === undefined} disabled={saved === null} />{/snippet}
    </Field>
    <Field label={t("settings.assistant.cost")} hint={parsedCost === undefined ? t("settings.assistant.badCost") : t("settings.assistant.costHint")}>
      {#snippet children(f)}<Input id={f.id} mono inputmode="decimal" bind:value={cost} invalid={parsedCost === undefined} placeholder="0.50" disabled={saved === null} />{/snippet}
    </Field>
  </div>
  <div class="mt-4">
    <Button variant="primary" disabled={!changed || saving || parsedSteps === undefined || parsedCost === undefined} onclick={() => void save()}>{t("common.save")}</Button>
  </div>
</Card>
