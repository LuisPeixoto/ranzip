<script lang="ts">
  import type { WaitingMemory } from "../api.ts";
  import { shortId, shorten } from "../format.ts";
  import { t } from "../i18n/index.ts";
  import { memoryKind } from "../words.ts";
  import { whyItWaits } from "../learning.ts";
  import { learning } from "../stores/learning.svelte.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { Badge, Button, Icon } from "../ui/index.ts";

  /** What was learned and waits for a person: one card each, and *Keep all*. With `named`, each says whose it is. */
  let { items, title, named = false }: { items: WaitingMemory[]; title: string; named?: boolean } = $props();

  const busy = $derived(learning.busy.length > 0);

  function why(item: WaitingMemory): string {
    const reason = whyItWaits(item);
    if (reason === "replaces") return t("learning.waiting.whyReplaces", { old: shorten(item.replaced[0], 90) });
    return reason === "words" ? t("learning.waiting.whyWords") : t("learning.waiting.whyOutside");
  }
</script>

{#if items.length > 0}
  <section aria-label={title}>
    <div class="mb-3 flex items-center gap-2">
      <Icon name="shield" size={15} class="text-warn" />
      <h2 class="flex-1 text-lg font-semibold">{title} <span class="text-sm font-normal text-faint">{items.length}</span></h2>
      <Button size="sm" icon="check" disabled={busy} onclick={() => void learning.review(items.map((m) => m.id), true)}>{t("learning.waiting.keepAll")}</Button>
    </div>
    <ul class="space-y-2">
      {#each items as item (item.id)}
        <li class="rounded-xl border border-warn/40 bg-panel px-3.5 py-3 shadow-card">
          {#if named}<p class="mb-1 text-xs font-semibold">{item.agent_name ?? item.agent}</p>{/if}
          <p class="selectable text-base break-words">{item.content}</p>
          <p class="mt-1.5 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-muted">
            <Badge tone="muted">{memoryKind(item.kind)}</Badge>
            <span class="min-w-0 break-words">{why(item)}</span>
            {#if item.proposed_in}
              <span aria-hidden="true">·</span>
              <button type="button" class="mono underline decoration-line-strong underline-offset-2 hover:text-fg" aria-label={t("learning.item.run")} onclick={() => void store.select(item.proposed_in as string)}>{shortId(item.proposed_in)}</button>
            {/if}
          </p>
          {#if item.quote}<p class="mt-1 text-xs text-faint">{t("learning.item.words", { quote: item.quote })}</p>{/if}
          <div class="mt-2.5 flex gap-2">
            <Button size="sm" variant="primary" icon="check" loading={learning.busy.includes(item.id)} disabled={busy} onclick={() => void learning.review([item.id], true)}>{t("learning.waiting.keep")}</Button>
            <Button size="sm" variant="ghost" icon="x" disabled={busy} onclick={() => void learning.review([item.id], false)}>{t("common.refuse")}</Button>
          </div>
        </li>
      {/each}
    </ul>
  </section>
{/if}
