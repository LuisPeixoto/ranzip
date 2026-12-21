<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { type RetentionReport, errorText, retentionPreview, retentionRun } from "../../api.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Card, ChoiceCards, Modal, NumberStepper, Segmented } from "../../ui/index.ts";

  type Mode = "compact" | "delete";
  const PRESETS = [30, 90, 365];

  const saved = $derived(settingsStore.value?.retention ?? null);
  // What is on the screen. It is written as soon as it is chosen, except when the choice can destroy history.
  let days = $state<number | null>(null);
  let mode = $state<Mode>("compact");
  let other = $state(false);
  let custom = $state(60);
  let loaded = $state(false);
  let preview = $state<RetentionReport | null>(null);
  let running = $state(false);
  let confirmRun = $state(false);
  let pending = $state<{ days: number | null; mode: Mode } | null>(null);

  $effect(() => {
    if (saved && !loaded) show(saved);
  });
  function show(value: { days: number | null; mode: Mode }) {
    days = value.days;
    mode = value.mode;
    other = value.days !== null && !PRESETS.includes(value.days);
    if (value.days !== null) custom = value.days;
    loaded = true;
  }

  const period = $derived(other ? "other" : days === null ? "ever" : String(days));
  const periods = $derived([
    { value: "30", label: t("pickers.days", { count: 30 }) },
    { value: "90", label: t("pickers.days", { count: 90 }) },
    { value: "365", label: t("pickers.oneYear") },
    { value: "ever", label: t("settings.forEver") },
    { value: "other", label: t("pickers.other") },
  ]);

  // How many runs are old enough for what is on the screen, before anything is done.
  $effect(() => {
    const [d, m] = [days, mode];
    preview = null;
    if (d === null) return;
    const timer = setTimeout(() => {
      void retentionPreview(d, m).then((r) => (preview = r)).catch(() => (preview = null));
    }, 300);
    return () => clearTimeout(timer);
  });

  /** A shorter period, or turning deletion on, while runs would be deleted: `ranzip serve` applies what is saved once a day. */
  const destroys = (next: { days: number | null; mode: Mode }) =>
    next.mode === "delete" && next.days !== null && (saved?.mode !== "delete" || saved.days === null || next.days < saved.days);

  async function write(next: { days: number | null; mode: Mode }) {
    try {
      await settingsStore.save((s) => ({ ...s, retention: next }));
    } catch (e) {
      toast.err(errorText(e));
      await settingsStore.load();
      if (saved) show(saved);
    }
  }

  function choose(next: { days: number | null; mode: Mode }) {
    days = next.days;
    mode = next.mode;
    if (destroys(next)) pending = next;
    else void write(next);
  }

  function choosePeriod(value: string) {
    other = value === "other";
    choose({ days: other ? custom : value === "ever" ? null : Number(value), mode });
  }

  function keep() {
    pending = null;
    if (saved) show(saved);
  }

  async function runNow() {
    confirmRun = false;
    running = true;
    try {
      const report = await retentionRun();
      toast.ok(t("settings.retentionDone", { count: report.runs }));
      preview = null;
      if (days !== null) preview = await retentionPreview(days, mode);
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      running = false;
    }
  }

  const megabytes = (bytes: number) => fmt.number(Math.max(0.1, Math.round(bytes / 104857.6) / 10));
</script>

<Card title={t("settings.keepRuns")} icon="clock">
  <p class="mb-3 text-base text-muted">{t("settings.oldRunsTakeRoom")}</p>
  <p class="mb-2 text-base font-medium">{t("settings.keepFinishedRunsFor")}</p>
  <div class="flex flex-wrap items-center gap-3">
    <Segmented label={t("settings.keepFinishedRunsFor")} options={periods} bind:value={() => period, choosePeriod} />
    {#if other}
      <NumberStepper label={t("settings.keepFinishedRunsFor")} min={1} max={3650} step={5} format={(n) => t("pickers.days", { count: n })} bind:value={custom} onchange={(n) => choose({ days: n, mode })} />
    {/if}
  </div>
  <p class="mt-4 mb-2 text-base font-medium">{t("settings.whatHappensToAnOldRun")}</p>
  <ChoiceCards
    label={t("settings.whatHappensToAnOldRun")}
    value={mode}
    onchange={(v) => choose({ days, mode: v as Mode })}
    options={[
      { value: "compact", label: t("settings.compact"), description: t("settings.compactKeepsTheRequest"), icon: "database" },
      { value: "delete", label: t("settings.delete"), description: t("settings.deleteRemovesTheRun"), icon: "trash" },
    ]}
  />
  {#if preview && days !== null}
    <div class="mt-4">
      {#if preview.runs === 0}
        <Callout tone="info" title={t("settings.nothingIsOldEnough")}>{t("settings.noFinishedRunIsOlder", { days })}</Callout>
      {:else}
        <Callout tone={mode === "delete" ? "warn" : "info"} title={t("settings.runsAreOlderThan", { count: preview.runs, days })}>
          {mode === "delete" ? t("settings.deletingThemFreesAbout", { size: megabytes(preview.bytes) }) : t("settings.compactingThemFreesAbout", { size: megabytes(preview.bytes) })}
          {#if preview.kept_because_referenced > 0}{" "}{t("settings.referredRunsAreCompacted", { count: preview.kept_because_referenced })}{/if}
        </Callout>
      {/if}
    </div>
    <div class="mt-3 flex justify-end">
      <Button icon="trash" disabled={saved?.days !== days || saved?.mode !== mode || running} loading={running} onclick={() => (confirmRun = true)}>
        {mode === "delete" ? t("settings.deleteNow") : t("settings.compactNow")}
      </Button>
    </div>
  {/if}
</Card>

<Modal bind:open={() => pending !== null, (open) => { if (!open && pending) keep(); }} title={t("settings.deleteOldRuns")} icon="trash" size="sm">
  <p class="text-base text-muted">{t("settings.deleteWillApply", { days: pending?.days ?? 0 })}</p>
  {#snippet footer()}
    <Button onclick={keep}>{t("common.cancel")}</Button>
    <Button variant="danger" onclick={() => { const next = pending; pending = null; if (next) void write(next); }}>{t("settings.turnOnDeleting")}</Button>
  {/snippet}
</Modal>

<Modal bind:open={confirmRun} title={mode === "delete" ? t("settings.deleteOldRuns") : t("settings.compactOldRuns")} icon="trash" size="sm">
  <p class="text-base text-muted">
    {mode === "delete" ? t("settings.thisRemovesEveryFinished", { days: saved?.days ?? 0 }) : t("settings.thisDropsTheEventsThe", { days: saved?.days ?? 0 })}
  </p>
  {#snippet footer()}
    <Button onclick={() => (confirmRun = false)}>{t("common.cancel")}</Button>
    <Button variant="danger" icon="trash" onclick={() => void runNow()}>{mode === "delete" ? t("settings.deleteNow") : t("settings.compactNow")}</Button>
  {/snippet}
</Modal>
