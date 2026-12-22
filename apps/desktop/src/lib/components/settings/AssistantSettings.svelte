<script lang="ts">
  import { errorText } from "../../api.ts";
  import { assistantCostLimit } from "../../assistantSettings.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { noAi } from "../../newRun.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { assistant } from "../../stores/assistant.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Icon, Segmented, Select, Switch } from "../../ui/index.ts";
  import SettingRow from "./SettingRow.svelte";

  const saved = $derived(settingsStore.value?.assistant ?? null);
  const models = $derived(store.models?.models ?? []);
  const demoOnly = $derived(store.models ? noAi("Ok" in store.models.default ? store.models.default.Ok : null, models) : false);
  const summaries = $derived(settingsStore.value?.context.summaries ?? true);

  $effect(() => {
    void store.refreshProviders();
  });

  const price = (m: (typeof models)[number]) =>
    m.local ? t("pickers.model.noCost") : m.price_known ? t("pickers.model.price", { read: fmt.usd((m.input_price ?? 0) * 1e6), write: fmt.usd((m.output_price ?? 0) * 1e6) }) : t("pickers.model.priceUnknown");

  // What can be chosen, and whatever is saved even if it cannot be used now.
  const current = $derived(saved?.model ?? "");
  const usable = $derived(models.filter((m) => m.usable));
  const extra = $derived([...(store.models?.routes ?? []).map((r) => `route:${r}`), ...(store.models?.aliases ?? [])]);
  const missing = $derived(current !== "" && !usable.some((m) => m.reference === current) && !extra.includes(current));

  const EFFORTS = [10, 30, 60];
  const efforts = $derived([
    { value: "10", label: t("settings.assistant.little") },
    { value: "30", label: t("settings.assistant.normal") },
    { value: "60", label: t("settings.assistant.lots") },
  ]);
  const steps = $derived(saved?.max_iterations ?? 30);

  const COSTS = [100_000, 500_000, 1_000_000, 5_000_000];
  const limit = $derived(saved ? assistantCostLimit(saved) : null);
  const costs = $derived([...new Set([...COSTS, ...(limit === null ? [] : [limit])])].sort((a, b) => a - b));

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

  async function summarise(on: boolean) {
    try {
      await settingsStore.save((s) => ({ ...s, context: { ...s.context, summaries: on } }));
      toast.ok(on ? t("settings.summariesAreOn") : t("settings.summariesAreOff"));
    } catch (e) {
      toast.err(errorText(e));
      await settingsStore.load();
    }
  }
</script>

<section aria-labelledby="settings-assistant-title">
  <h2 id="settings-assistant-title" class="mb-3 text-xl font-semibold">{t("settings.assistant.title")}</h2>
  <div class="overflow-hidden rounded-2xl border border-line bg-panel shadow-card">
    {#if demoOnly}
      <div class="flex flex-wrap items-center gap-3 border-b border-line-soft bg-warn/8 px-5 py-4">
        <Icon name="info" size={16} class="text-warn" />
        <p class="min-w-0 flex-1 basis-56 text-base"><strong>{t("settings.assistant.noAi")}</strong> {t("settings.assistant.demoAnswers")}</p>
        <Button variant="primary" size="sm" onclick={() => store.showProviders()}>{t("home.setup.connect")}</Button>
      </div>
    {/if}
    <SettingRow id="settings-assistant" title={t("settings.assistant.model")} hint={t("settings.assistant.intro")}>
      <Select class="w-64" aria-label={t("settings.assistant.model")} disabled={saved === null} value={current} onchange={(e) => void change({ model: e.currentTarget.value === "" ? null : e.currentTarget.value })}>
        <option value="">{t("pickers.model.default")}</option>
        {#each usable as m (m.reference)}<option value={m.reference}>{m.name} · {price(m)}</option>{/each}
        {#each extra as reference (reference)}<option value={reference}>{reference}</option>{/each}
        {#if missing}<option value={current}>{current}</option>{/if}
      </Select>
    </SettingRow>
    <SettingRow id="settings-steps" title={t("settings.assistant.effort")} hint={t("settings.assistant.upToSteps", { count: steps })}>
      <Segmented label={t("settings.assistant.effort")} options={efforts} bind:value={() => (EFFORTS.includes(steps) ? String(steps) : ""), (v) => void change({ max_iterations: Number(v) })} />
    </SettingRow>
    <SettingRow id="settings-cost" title={t("settings.assistant.cost")} hint={t("settings.assistant.costHint")}>
      <Select class="w-36" aria-label={t("settings.assistant.cost")} disabled={saved === null} value={String(limit ?? "")} onchange={(e) => void change({ max_cost_micros: e.currentTarget.value === "" ? null : Number(e.currentTarget.value), no_cost_limit: e.currentTarget.value === "" })}>
        <option value="">{t("pickers.noLimit")}</option>
        {#each costs as micros (micros)}<option value={String(micros)}>{fmt.usd2(micros)}</option>{/each}
      </Select>
    </SettingRow>
    <SettingRow id="settings-long" title={t("settings.summariseShort")} hint={t("settings.summariseShortHint")}>
      <Switch aria-label={t("settings.summariseShort")} checked={summaries} disabled={settingsStore.value === null} onchange={(e) => void summarise(e.currentTarget.checked)} />
    </SettingRow>
  </div>
</section>
