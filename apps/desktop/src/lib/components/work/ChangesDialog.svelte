<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { fmt } from "../../i18n/index.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { oneLine } from "../../work.ts";
  import { Button, CodeBlock, Modal, Spinner } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** What the work changed, file by file, and the patch of the file a person opens. Read from the copy by Ranzip, never from what an
   * agent said it did. */
  let { open = $bindable(false), id, title }: { open?: boolean; id: string; title: string } = $props();

  let loading = $state(false);
  onOpen(() => open, () => {
    loading = true;
    work.patch = null;
    void work.loadChanges(id).finally(() => (loading = false));
  });
  const figure = (n: number | null) => (n === null ? "–" : fmt.number(n));
</script>

<Modal bind:open title={t("work.changes.title", { title: oneLine(title) })} icon="git-branch" size="lg">
  {#if loading}
    <p class="flex items-center gap-2 text-sm text-muted"><Spinner size={14} />{t("common.loading")}</p>
  {:else if !work.changes || work.changes.files.length === 0}
    <p class="text-sm text-muted">{t("work.changes.none")}</p>
  {:else}
    <p class="mb-3 text-sm text-muted tabular-nums">{t("work.changes.summary", { count: work.changes.total_files, added: work.changes.added, removed: work.changes.removed })}</p>
    <ul class="divide-y divide-line-soft rounded-xl border border-line">
      {#each work.changes.files as f (f.path)}
        <li>
          <button type="button" class="flex w-full items-center gap-3 px-3 py-2 text-left text-sm transition hover:bg-hover {work.patch?.file === f.path ? 'bg-select' : ''}" onclick={() => void work.loadPatch(id, f.path)}>
            <span class="mono min-w-0 flex-1 truncate" title={oneLine(f.path)}>{oneLine(f.path)}</span>
            <span class="text-ok tabular-nums">+{figure(f.added)}</span>
            <span class="text-err tabular-nums">−{figure(f.removed)}</span>
          </button>
        </li>
      {/each}
    </ul>
    {#if work.changes.truncated}<p class="mt-2 text-xs text-muted">{t("work.changes.cut")}</p>{/if}
    {#if work.patch}
      <div class="mt-3">
        <CodeBlock code={work.patch.text} language="text" maxHeight={320} label={t("work.changes.patchOf", { file: oneLine(work.patch.file) })} />
        {#if work.patch.truncated}<p class="mt-1 text-xs text-muted">{t("work.changes.patchCut")}</p>{/if}
      </div>
    {/if}
  {/if}
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.close")}</Button>
  {/snippet}
</Modal>
