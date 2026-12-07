<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import type { Work } from "../../api.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { commandText, mergeCommand, oneLine, shortId } from "../../work.ts";
  import { Button, Callout, CodeBlock, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** Take the branch the work made into the person's own repository. It adds a branch and nothing else: nothing is merged and nothing
   * is pushed. The dialog says what was handed over and what proved it, and after it, how to merge it. */
  let { open = $bindable(false), item }: { open?: boolean; item: Work } = $props();

  let taken = $state<string | null>(null);
  onOpen(() => open, () => {
    taken = null;
  });
  const handed = $derived(item.deliverable);
  const space = $derived(item.workspace);

  async function take() {
    taken = await work.deliver(item.id);
    if (taken) toast.ok(t("work.take.done", { branch: taken }));
  }
</script>

<Modal bind:open title={t("work.take.title", { title: oneLine(item.title) })} icon="git-branch" size="lg">
  {#if handed && space}
    <div class="flex flex-col gap-3.5">
      {#if taken}
        <Callout tone="ok" title={t("work.take.addedTitle", { branch: taken })}>{t("work.take.addedText")}</Callout>
        <CodeBlock code={mergeCommand(taken)} language="text" copy label={t("work.take.mergeCommand")} maxHeight={80} />
      {:else}
        <p class="text-sm text-muted">{t("work.take.intro", { count: handed.files_changed, added: handed.added, removed: handed.removed })}</p>
        <p class="text-sm break-words whitespace-pre-line">{oneLine(handed.summary)}</p>
        {#if handed.evidence.length > 0}
          <div>
            <p class="mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("work.take.proof")}</p>
            <ul class="flex flex-col gap-1 text-sm">
              {#each handed.evidence as e (e.call_id)}
                <li class="flex items-center gap-2"><span class="mono min-w-0 flex-1 truncate">{commandText(e.command)}</span><span class={e.exit_code === 0 ? "text-ok" : "text-err"}>{t("work.take.exited", { code: e.exit_code })}</span></li>
              {/each}
            </ul>
            <p class="mt-1.5 text-xs text-faint">{t("work.take.proofNote")}</p>
          </div>
        {:else}
          <Callout tone="warn">{t("work.take.noProof")}</Callout>
        {/if}
        <dl class="grid grid-cols-[max-content_1fr] gap-x-4 gap-y-1.5 text-sm">
          <dt class="text-muted">{t("work.take.branch")}</dt><dd class="mono break-all">{oneLine(space.branch)}</dd>
          <dt class="text-muted">{t("work.take.from")}</dt><dd class="mono">{shortId(space.base)}</dd>
          <dt class="text-muted">{t("work.take.commit")}</dt><dd class="mono">{handed.tip ? shortId(handed.tip) : "–"}</dd>
          <dt class="text-muted">{t("work.take.into")}</dt><dd class="mono break-all">{oneLine(space.repository)}</dd>
        </dl>
        <p class="text-sm text-muted">{t("work.take.nothingElse")}</p>
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    {#if taken}
      <Button variant="primary" onclick={() => (open = false)}>{t("common.close")}</Button>
    {:else}
      <Button onclick={() => (open = false)}>{t("work.notNow")}</Button>
      <Button variant="primary" icon="git-branch" disabled={work.busy || !handed?.tip} onclick={take}>{t("work.takeBranch")}</Button>
    {/if}
  {/snippet}
</Modal>
