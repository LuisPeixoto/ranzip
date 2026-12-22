<script lang="ts">
  import { errorText } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { type Retention, destroys } from "../../retention.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Modal, Select } from "../../ui/index.ts";
  import SettingRow from "./SettingRow.svelte";

  const saved = $derived(settingsStore.value?.retention ?? null);
  const periods = $derived([...new Set([30, 90, 365, saved?.days ?? 30])].sort((a, b) => a - b));
  let pending = $state<Retention | null>(null);
  // Shown again after a refusal, so the list goes back to what is saved.
  let attempt = $state(0);

  async function write(next: Retention) {
    try {
      await settingsStore.save((s) => ({ ...s, retention: next }));
    } catch (e) {
      toast.err(errorText(e));
      await settingsStore.load();
      attempt += 1;
    }
  }

  function choose(value: string) {
    if (!saved) return;
    const next: Retention = { days: value === "" ? null : Number(value), mode: saved.mode };
    if (destroys(saved, next)) pending = next;
    else void write(next);
  }

  function keep() {
    pending = null;
    attempt += 1;
  }

  async function copyDataFolder() {
    try {
      await navigator.clipboard.writeText(store.info?.data_dir ?? "");
      toast.ok(t("settings.pathCopied"));
    } catch {
      toast.err(t("settings.otherTools.notCopied"));
    }
  }
</script>

<section aria-labelledby="settings-data-title">
  <h2 id="settings-data-title" class="mb-3 text-xl font-semibold">{t("settings.data")}</h2>
  <div class="rounded-2xl border border-line bg-panel shadow-card">
    <SettingRow id="settings-data" title={t("settings.whereItIs")} hint={t("settings.dataShort")}>
      <Button icon="copy" title={store.info?.data_dir} onclick={() => void copyDataFolder()}>{t("settings.copyPath")}</Button>
    </SettingRow>
    <SettingRow id="settings-keep-for" title={t("settings.keepDone")} hint={t("settings.keepDoneHint")}>
      {#key attempt}
        <Select class="w-44" aria-label={t("settings.keepDone")} disabled={saved === null} value={String(saved?.days ?? "")} onchange={(e) => choose(e.currentTarget.value)}>
          <option value="">{t("settings.forEver")}</option>
          {#each periods as days (days)}<option value={String(days)}>{days === 365 ? t("pickers.oneYear") : t("pickers.days", { count: days })}</option>{/each}
        </Select>
      {/key}
    </SettingRow>
  </div>
</section>

<Modal bind:open={() => pending !== null, (open) => { if (!open && pending) keep(); }} title={t("settings.deleteOldRuns")} icon="trash" size="sm">
  <p class="text-base text-muted">{t("settings.deleteWillApply", { days: pending?.days ?? 0 })}</p>
  {#snippet footer()}
    <Button onclick={keep}>{t("common.cancel")}</Button>
    <Button variant="danger" onclick={() => { const next = pending; pending = null; if (next) void write(next); }}>{t("settings.turnOnDeleting")}</Button>
  {/snippet}
</Modal>
