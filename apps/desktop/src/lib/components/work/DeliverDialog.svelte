<script lang="ts">
  import { said, t } from "../../i18n/index.ts";
  import type { OutboxItem, Work } from "../../api.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { type FinishPlan, type Outcome, confirmLines, finishPlan, hasWork, isDelivered, outcomes, releaseChoices, stateLook } from "../../review.ts";
  import { commandText, mergeCommand, oneLine, shortId } from "../../work.ts";
  import { Badge, Button, Callout, CodeBlock, Icon, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /**
   * The one confirmation at the end of a piece of work (ADR-0103). It says exactly what will happen: the branch that is added to the
   * repository (nothing is merged), and each item that is sent, as it was shown. Zero items is fine. After it, it shows what came of
   * each item, as the tool said it.
   */
  let { open = $bindable(false), item, items, selected }: { open?: boolean; item: Work; items: readonly OutboxItem[]; selected: ReadonlySet<string> } = $props();

  // What was shown when the dialog opened is what is sent: a list that is read again underneath changes nothing here.
  let shown = $state<{ plan: FinishPlan; items: OutboxItem[] } | null>(null);
  let result = $state<{ branch: string | null; outcomes: Outcome[]; error: string | null } | null>(null);
  onOpen(() => open, () => {
    result = null;
    shown = { plan: finishPlan({ branch: item.deliverable ? (item.workspace?.branch ?? null) : null, delivered: isDelivered(item), before: item.delivered != null, items, selected }), items: [...items] };
  });

  const handed = $derived(item.deliverable);
  const space = $derived(item.workspace);
  const lines = $derived(shown ? confirmLines(shown.plan) : []);

  async function deliver() {
    if (!shown) return;
    const done = await work.finish(item.id, shown.plan.branch !== null, releaseChoices(shown.plan.send));
    if (!done) return;
    result = { branch: done.branch, outcomes: outcomes(done.released, shown.items), error: done.error ? oneLine(done.error) : null };
    if (done.branch) toast.ok(t("work.take.done", { branch: done.branch }));
  }
</script>

<Modal bind:open title={t("review.deliver.title", { title: oneLine(item.title) })} icon="git-branch" size="lg">
  {#if shown}
    <div class="flex flex-col gap-3.5">
      {#if result}
        {#if result.branch}
          <Callout tone="ok" title={t("work.take.addedTitle", { branch: oneLine(result.branch) })}>{t("work.take.addedText")}</Callout>
          <CodeBlock code={mergeCommand(result.branch)} language="text" copy label={t("work.take.mergeCommand")} maxHeight={80} />
        {/if}
        {#if result.error}
          <Callout tone="err" title={t("review.deliver.notSent")}>{oneLine(said(result.error))}</Callout>
        {/if}
        {#if result.outcomes.length > 0}
          <div>
            <p class="mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("review.deliver.results")}</p>
            <ul class="divide-y divide-line-soft rounded-xl border border-line">
              {#each result.outcomes as o (o.item)}
                {@const look = stateLook(o.state)}
                <li class="flex items-start gap-3 px-3 py-2.5">
                  <div class="min-w-0 flex-1">
                    <p class="font-medium break-words">{o.preview}</p>
                    <p class="mt-0.5 text-xs break-words {o.ok ? 'text-muted' : 'text-err'}">{oneLine(said(o.said))}</p>
                  </div>
                  <Badge tone={look.tone} class="shrink-0"><Icon name={o.ok ? "check" : "x-circle"} size={12} />{look.text}</Badge>
                </li>
              {/each}
            </ul>
          </div>
          {#if result.outcomes.some((o) => !o.ok)}<Callout tone="warn">{t("review.deliver.someNotSent")}</Callout>{/if}
        {:else if !result.branch && !result.error}
          <Callout tone="info">{t("review.deliver.nothingDone")}</Callout>
        {/if}
      {:else}
        <p class="text-sm text-muted">{t("review.deliver.intro")}</p>
        <ul class="flex flex-col gap-1.5">
          {#each lines as line (line)}
            <li class="flex gap-2 text-base"><Icon name="check" size={14} class="mt-1 shrink-0 text-ok" /><span class="min-w-0 break-words">{line}</span></li>
          {/each}
        </ul>
        {#if shown.plan.send.length > 0}
          <div>
            <p class="mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("review.deliver.willBeSent")}</p>
            <ul class="divide-y divide-line-soft rounded-xl border border-line">
              {#each shown.plan.send as sent (sent.id)}
                <li class="px-3 py-2">
                  <p class="font-medium break-words">{oneLine(sent.preview)}</p>
                  <p class="mt-0.5 text-xs break-words text-muted"><span class="mono">{oneLine(sent.tool)}</span>{#if sent.agent} · {t("review.outbox.askedBy", { agent: oneLine(sent.agent) })}{/if}</p>
                </li>
              {/each}
            </ul>
          </div>
          <Callout tone="warn" icon="send">{t("review.deliver.sentAsShown")}</Callout>
        {/if}
        {#if shown.plan.branch !== null && handed && space}
          {#if handed.evidence.length > 0}
            <div>
              <p class="mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("work.take.proof")}</p>
              <ul class="flex flex-col gap-1 text-sm">
                {#each handed.evidence as e (e.call_id)}
                  <li class="flex items-center gap-2"><span class="mono min-w-0 flex-1 truncate" title={commandText(e.command)}>{commandText(e.command)}</span><span class={e.exit_code === 0 ? "text-ok" : "text-err"}>{t("work.take.exited", { code: e.exit_code })}</span></li>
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
        {/if}
      {/if}
    </div>
  {/if}
  {#snippet footer()}
    {#if result}
      <Button variant="primary" onclick={() => (open = false)}>{t("common.close")}</Button>
    {:else}
      <Button onclick={() => (open = false)}>{t("work.notNow")}</Button>
      <Button variant="primary" icon="git-branch" loading={work.busy} disabled={work.busy || !shown || !hasWork(shown.plan) || item.status === "running"} onclick={deliver}>{t("review.deliver.button")}</Button>
    {/if}
  {/snippet}
</Modal>
