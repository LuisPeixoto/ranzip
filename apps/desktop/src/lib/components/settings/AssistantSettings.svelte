<script lang="ts">
  import { errorText } from "../../api.ts";
  import { MAX_STEPS, assistantCostLimit } from "../../assistantSettings.ts";
  import { type PickKind, modelPicks } from "../../choices.ts";
  import { type Key, fmt, t } from "../../i18n/index.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { assistant } from "../../stores/assistant.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Card, ChipChoice, ChoiceCards, NumberStepper, Select } from "../../ui/index.ts";

  const saved = $derived(settingsStore.value?.assistant ?? null);
  const models = $derived(store.models?.models ?? []);
  const picks = $derived(modelPicks(models));
  const PICK: Record<PickKind, { label: Key; icon: string }> = {
    free: { label: "pickers.model.free", icon: "sparkles" },
    cheap: { label: "pickers.model.cheap", icon: "activity" },
    capable: { label: "pickers.model.capable", icon: "bot" },
    local: { label: "pickers.model.local", icon: "monitor" },
  };

  $effect(() => {
    void store.refreshProviders();
  });

  const price = (m: (typeof models)[number]) =>
    m.local ? t("pickers.model.noCost") : m.price_known ? t("pickers.model.price", { read: fmt.usd((m.input_price ?? 0) * 1e6), write: fmt.usd((m.output_price ?? 0) * 1e6) }) : t("pickers.model.priceUnknown");

  const cards = $derived([
    { value: "", label: t("pickers.model.default"), description: store.models && "Ok" in store.models.default ? store.models.default.Ok : t("pickers.model.sameAsTasks"), icon: "sparkles" },
    ...picks.map((p) => ({ value: p.model.reference, label: t(PICK[p.kind].label), description: `${p.model.name} · ${price(p.model)}`, icon: PICK[p.kind].icon })),
  ]);
  // Everything else that can be chosen, and whatever is saved even if it cannot be used now.
  const others = $derived(models.filter((m) => m.usable && !picks.some((p) => p.model.reference === m.reference)).map((m) => m.reference));
  const extra = $derived([...(store.models?.routes ?? []).map((r) => `route:${r}`), ...(store.models?.aliases ?? [])]);
  const current = $derived(saved?.model ?? "");
  const listed = $derived(cards.some((c) => c.value === current));
  const selectable = $derived([...new Set([...(listed || current === "" ? [] : [current]), ...others, ...extra])]);

  const COSTS = [null, 100_000, 500_000, 1_000_000, 5_000_000];
  const costOptions = $derived(
    [...new Set([...COSTS, saved?.max_cost_micros ?? null])]
      .sort((a, b) => (a ?? 0) - (b ?? 0))
      .map((micros) => ({ value: String(micros ?? ""), label: micros === null ? t("pickers.noLimit") : fmt.usd(micros) })),
  );

  // What holds now: the number chosen, or the default until the person removes the limit.
  const limit = $derived(saved ? assistantCostLimit(saved) : null);

  let steps = $state(30);
  $effect(() => {
    if (saved) steps = saved.max_iterations;
  });

  async function change(patch: Partial<NonNullable<typeof saved>>) {
    try {
      await settingsStore.save((s) => ({ ...s, assistant: { ...s.assistant, ...patch } }));
      // A model that cannot be used is found out here, not by the first question.
      await assistant.checkReady();
    } catch (error) {
      toast.err(errorText(error));
      await settingsStore.load();
    }
  }
</script>

<Card title={t("settings.assistant.title")} icon="sparkles">
  <p class="mb-3 text-base text-muted">{t("settings.assistant.intro")}</p>
  <p class="mb-2 text-base font-medium">{t("settings.assistant.model")}</p>
  <ChoiceCards label={t("settings.assistant.model")} options={cards} value={current} disabled={saved === null} onchange={(v) => void change({ model: v === "" ? null : v })} />
  {#if selectable.length > 0}
    <div class="mt-2.5 max-w-sm">
      <Select aria-label={t("pickers.model.other")} disabled={saved === null} value={listed ? "-" : current} onchange={(e) => void change({ model: e.currentTarget.value })}>
        <option value="-" disabled>{t("pickers.model.other")}</option>
        {#each selectable as reference (reference)}<option value={reference}>{reference}</option>{/each}
      </Select>
    </div>
  {/if}

  <div class="mt-4 flex flex-wrap items-center gap-3 border-t border-line-soft pt-4">
    <div class="min-w-0 flex-1 basis-56">
      <p class="text-base font-medium">{t("settings.assistant.steps")}</p>
      <p class="text-sm text-muted">{t("settings.assistant.stepsHint", { max: MAX_STEPS })}</p>
    </div>
    <NumberStepper label={t("settings.assistant.steps")} min={1} max={MAX_STEPS} disabled={saved === null} bind:value={steps} onchange={(n) => void change({ max_iterations: n })} />
  </div>

  <div class="mt-4 border-t border-line-soft pt-4">
    <p class="mb-2 text-base font-medium">{t("settings.assistant.cost")}</p>
    <ChipChoice label={t("settings.assistant.cost")} options={costOptions} disabled={saved === null} value={String(limit ?? "")} onchange={(v) => void change({ max_cost_micros: v === "" ? null : Number(v), no_cost_limit: v === "" })} />
  </div>
</Card>
