<script lang="ts">
  import { fmt, t as tr, said } from "../../i18n/index.ts";
  import { type AutonomyLevel, type OrgPreview, type OrgPreviewRow, type OrgRowChange, errorText, orgExport, orgImport, orgImportPreview } from "../../api.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { levelLabel, money } from "../../workforce.ts";
  import { workforce } from "../../stores/workforce.svelte.ts";
  import { Badge, Button, Callout, Modal } from "../../ui/index.ts";
  import type { UiTone } from "../../ui/tone.ts";

  /** Reads an org chart file, shows row by row what would change, and applies exactly that, when asked. */
  let { open = $bindable(false) }: { open?: boolean } = $props();

  const MAX_BYTES = 1024 * 1024;
  let picker = $state<HTMLInputElement | null>(null);
  let name = $state("");
  let contents = $state("");
  let preview = $state<OrgPreview | null>(null);
  let problem = $state("");
  let busy = $state(false);

  $effect(() => {
    if (open) return;
    name = contents = problem = "";
    preview = null;
  });

  const bad = $derived(preview?.rows.filter((r) => r.action === "error") ?? []);
  const valid = $derived(preview !== null && bad.length === 0 && preview.problem === null);
  const ACTIONS: Record<OrgPreviewRow["action"], { label: string; tone: UiTone }> = {
    none: { label: tr("workforce.import.none"), tone: "muted" },
    update: { label: tr("workforce.import.update"), tone: "accent" },
    hire: { label: tr("workforce.import.hire"), tone: "ok" },
    hire_team: { label: tr("workforce.import.hireTeam"), tone: "ok" },
    error: { label: tr("workforce.import.error"), tone: "err" },
  };

  const valueOf = (change: OrgRowChange, v: string | null): string => {
    if (v === null) return change.field === "budget" ? tr("workforce.import.noLimit") : tr("common.nobody");
    if (change.field === "level") return levelLabel(v as AutonomyLevel);
    if (change.field === "budget") return money(Number(v));
    if (change.field === "manager") return v === "true" ? tr("workforce.import.yes") : tr("workforce.import.no");
    return v;
  };
  const FIELDS = {
    level: "workforce.import.level",
    budget: "workforce.import.budget",
    still_ask: "workforce.import.stillAsk",
    manager: "workforce.import.manager",
    task_time: "workforce.import.taskTime",
  } as const;
  const changeText = (c: OrgRowChange) =>
    c.before === null && c.field !== "still_ask"
      ? tr("workforce.import.starts", { field: tr(FIELDS[c.field]), value: valueOf(c, c.after) })
      : tr("workforce.import.changes", { field: tr(FIELDS[c.field]), before: valueOf(c, c.before), after: valueOf(c, c.after) });

  async function look() {
    problem = "";
    try {
      preview = await orgImportPreview(contents);
    } catch (e) {
      preview = null;
      problem = errorText(e);
    }
  }

  async function chosen(file: File | undefined) {
    if (!file) return;
    name = file.name;
    preview = null;
    if (file.size > MAX_BYTES) {
      problem = tr("workforce.import.tooLarge");
      return;
    }
    contents = await file.text();
    await look();
  }

  async function apply() {
    if (!preview || !valid || preview.changes === 0 || busy) return;
    busy = true;
    try {
      const done = await orgImport(contents, preview.fingerprint);
      toast.ok(tr("workforce.import.applied", { count: done.changes }));
      open = false;
      await workforce.refresh();
    } catch (e) {
      toast.err(errorText(e));
      // What is shown must be what would be applied.
      await look();
    } finally {
      busy = false;
    }
  }

  async function copyOrg() {
    try {
      await navigator.clipboard.writeText(await orgExport());
      toast.ok(tr("workforce.import.orgCopied"));
    } catch (e) {
      toast.err(errorText(e));
    }
  }
</script>

<Modal bind:open title={tr("workforce.import.title")} icon="arrow-up" size="lg">
  <p class="mb-4 text-sm text-muted">{tr("workforce.import.what")}</p>
  <input bind:this={picker} type="file" accept=".json,.csv,application/json,text/csv" class="sr-only" tabindex="-1" aria-hidden="true" onchange={(e) => { void chosen(e.currentTarget.files?.[0]); e.currentTarget.value = ""; }} />
  <div class="mb-4 flex flex-wrap items-center gap-3">
    {#if name}<span class="mono text-sm">{name}</span>{/if}
    <Button size="sm" icon="book" onclick={() => picker?.click()}>{name ? tr("projects.import.chooseAnother") : tr("projects.import.chooseAFile")}</Button>
    <Button size="sm" variant="ghost" icon="copy" class="ml-auto" onclick={() => void copyOrg()}>{tr("workforce.import.copyOrg")}</Button>
  </div>
  {#if problem}<Callout tone="err" title={tr("projects.import.cannot")}>{problem}</Callout>{/if}
  {#if preview}
    <div class="max-h-80 overflow-auto rounded-xl border border-line-soft">
      <table class="w-full text-left text-base">
        <thead class="sticky top-0 bg-panel-2 text-2xs font-semibold tracking-wider text-muted uppercase">
          <tr>
            {#each [tr("workforce.import.name"), tr("workforce.import.role"), tr("workforce.import.department"), tr("workforce.import.reportsTo"), tr("workforce.import.whatHappens")] as column (column)}
              <th scope="col" class="px-3.5 py-2">{column}</th>
            {/each}
          </tr>
        </thead>
        <tbody>
          {#each preview.rows as row, index (index)}
            <tr class="border-t border-line-soft align-top">
              <th scope="row" class="px-3.5 py-2.5 font-semibold">{row.name}</th>
              <td class="px-3.5 py-2.5 text-muted">{row.role}</td>
              <td class="px-3.5 py-2.5 text-muted">{row.department}</td>
              <td class="px-3.5 py-2.5 text-muted">{row.reports_to || tr("workforce.import.you")}</td>
              <td class="px-3.5 py-2.5">
                <Badge tone={ACTIONS[row.action].tone}>{ACTIONS[row.action].label}</Badge>
                {#if row.problem}<p class="mt-1 text-xs text-err">{said(row.problem)}</p>{/if}
                {#each row.changes as change (change.field)}<p class="mt-1 text-xs text-muted">{changeText(change)}</p>{/each}
              </td>
            </tr>
          {/each}
        </tbody>
      </table>
    </div>
    {#if preview.new_departments.length > 0}<p class="mt-3 text-sm text-muted">{tr("workforce.import.newDepartments", { names: fmt.series(preview.new_departments) })}</p>{/if}
    <div class="mt-3">
      {#if bad.length > 0}
        <Callout tone="warn" title={tr("workforce.import.fixRows", { count: bad.length })}>{tr("workforce.import.neverCreated")}</Callout>
      {:else if preview.problem}
        <Callout tone="warn" title={tr("workforce.import.cannotApply")}>{preview.problem}</Callout>
      {:else}
        <p class="text-xs text-muted">{tr("workforce.import.neverCreated")}</p>
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    <Button disabled={busy} onclick={() => (open = false)}>{tr("common.cancel")}</Button>
    <Button variant="primary" disabled={!valid || preview?.changes === 0 || busy} onclick={() => void apply()}>{tr("workforce.import.apply", { count: preview?.changes ?? 0 })}</Button>
  {/snippet}
</Modal>
