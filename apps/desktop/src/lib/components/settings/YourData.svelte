<script lang="ts">
  import { type DatabaseCopy, databaseCopies, deleteDatabaseCopies, errorText } from "../../api.ts";
  import { fmt, t } from "../../i18n/index.ts";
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

  let copies = $state<DatabaseCopy[]>([]);
  let deleting = $state(false);
  const copiesSize = $derived(copies.reduce((sum, c) => sum + c.bytes, 0));

  async function readCopies() {
    try {
      copies = await databaseCopies();
    } catch (e) {
      toast.err(errorText(e));
    }
  }
  void readCopies();

  async function removeCopies() {
    deleting = false;
    try {
      await deleteDatabaseCopies();
      toast.ok(t("settings.copies.deleted"));
    } catch (e) {
      toast.err(errorText(e));
    }
    await readCopies();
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
    <SettingRow id="settings-copies" title={t("settings.copies.title")} hint={t("settings.copies.hint")}>
      {#if copies.length === 0}
        <span class="text-base text-muted">{t("settings.copies.none")}</span>
      {:else}
        <div class="flex flex-col items-end gap-2">
          <ul class="text-right text-sm text-muted">
            {#each copies as copy (copy.path)}
              <li title={copy.path}>{t("settings.copies.one", { date: fmt.stamp(copy.made_at * 1000), size: fmt.bytes(copy.bytes) })}</li>
            {/each}
          </ul>
          <Button icon="trash" onclick={() => (deleting = true)}>{t("settings.copies.delete")}</Button>
        </div>
      {/if}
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

<Modal bind:open={deleting} title={t("settings.copies.delete")} icon="trash" size="sm">
  <p class="text-base text-muted">{t("settings.copies.confirm", { count: copies.length, size: fmt.bytes(copiesSize) })}</p>
  {#snippet footer()}
    <Button onclick={() => (deleting = false)}>{t("common.cancel")}</Button>
    <Button variant="danger" onclick={() => void removeCopies()}>{t("settings.copies.delete")}</Button>
  {/snippet}
</Modal>
