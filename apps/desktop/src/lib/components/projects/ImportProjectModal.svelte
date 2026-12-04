<script lang="ts">
  import { fmt, t as tr } from "../../i18n/index.ts";
  import { type ProjectImportPreview, errorText, projectImport, projectImportPreview } from "../../api.ts";
  import { isProjectKey } from "../../project.ts";
  import { projects } from "../../stores/projects.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Field, Input, KeyValue, Modal } from "../../ui/index.ts";

  /** Reads a project file, shows what it would make, and makes it only when asked. The core checks everything. */
  let { open = $bindable(false) }: { open?: boolean } = $props();

  const MAX_BYTES = 5 * 1024 * 1024;
  let picker = $state<HTMLInputElement | null>(null);
  let name = $state("");
  let contents = $state("");
  let key = $state("");
  let preview = $state<ProjectImportPreview | null>(null);
  let problem = $state("");
  let busy = $state(false);

  $effect(() => {
    if (open) return;
    name = contents = key = problem = "";
    preview = null;
  });

  const wanted = $derived(key.trim().toUpperCase());
  const keyError = $derived(wanted !== "" && !isProjectKey(wanted) ? tr("projects.newProjectModal.use2To5") : preview?.taken ? tr("projects.newProjectModal.anotherProjectAlreadyUses") : null);

  async function look() {
    problem = "";
    if (!contents || (wanted !== "" && !isProjectKey(wanted))) return;
    try {
      preview = await projectImportPreview(contents, wanted || null);
    } catch (e) {
      preview = null;
      problem = errorText(e);
    }
  }

  async function chosen(file: File | undefined) {
    if (!file) return;
    name = file.name;
    preview = null;
    key = "";
    if (file.size > MAX_BYTES) {
      contents = "";
      problem = tr("projects.import.tooLarge");
      return;
    }
    contents = await file.text();
    await look();
  }

  async function make() {
    if (!preview || preview.taken || keyError || busy) return;
    busy = true;
    try {
      const made = await projectImport(contents, wanted || null);
      toast.ok(tr("projects.import.made", { name: made.name }));
      open = false;
      await projects.refreshList();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<Modal bind:open title={tr("projects.import.title")} icon="arrow-up" size="md">
  <p class="mb-4 text-sm text-muted">{tr("projects.import.what")}</p>
  <input bind:this={picker} type="file" accept=".json,application/json" class="sr-only" tabindex="-1" aria-hidden="true" onchange={(e) => { void chosen(e.currentTarget.files?.[0]); e.currentTarget.value = ""; }} />
  <div class="mb-4 flex flex-wrap items-center gap-3">
    {#if name}<span class="mono text-sm">{name}</span>{/if}
    <Button size="sm" icon="book" onclick={() => picker?.click()}>{name ? tr("projects.import.chooseAnother") : tr("projects.import.chooseAFile")}</Button>
  </div>
  {#if problem}<Callout tone="err" title={tr("projects.import.cannot")}>{problem}</Callout>{/if}
  {#if preview}
    <KeyValue
      items={[
        { key: tr("projects.import.project"), value: `${preview.key} · ${preview.name}` },
        { key: tr("projects.import.lanes"), value: fmt.series(preview.lanes) },
        { key: tr("projects.import.tasks"), value: tr("projects.import.tasksRepeat", { count: preview.tasks, repeating: preview.repeating }) },
        { key: tr("projects.import.links"), value: preview.links },
      ]}
    />
    {#if preview.taken || key}
      <div class="mt-4">
        <Field label={tr("projects.import.anotherKey")} error={keyError}>
          {#snippet children(f)}<Input id={f.id} mono maxlength={5} bind:value={key} invalid={f.invalid} oninput={() => void look()} />{/snippet}
        </Field>
      </div>
    {/if}
    {#if preview.missing.length > 0}
      <div class="mt-4"><Callout tone="warn" title={tr("projects.import.notHere", { count: preview.missing.length })}>{tr("projects.import.becomeYours", { names: fmt.series(preview.missing) })}</Callout></div>
    {/if}
  {/if}
  {#snippet footer()}
    <Button disabled={busy} onclick={() => (open = false)}>{tr("common.cancel")}</Button>
    <Button variant="primary" disabled={!preview || preview.taken || keyError !== null || busy} onclick={() => void make()}>{tr("projects.import.importProject")}</Button>
  {/snippet}
</Modal>
