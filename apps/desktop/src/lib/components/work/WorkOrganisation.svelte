<script lang="ts">
  import type { Work } from "../../api.ts";
  import { arrangementNotes, classLabel, classTone, memberRows, rankLabel } from "../../allocation.ts";
  import { ago } from "../../format.ts";
  import { t } from "../../i18n/index.ts";
  import { oneLine } from "../../work.ts";
  import { Badge, Callout, Card, Icon } from "../../ui/index.ts";

  /**
   * How a piece of work is arranged (ADR-0097): who leads, who answers to whom, the rank and class each member works with and what
   * each has to do. It is the arrangement a person gave, the coordinator set, or Ranzip made from the organisation, and it says which.
   */
  let { work, events, now }: { work: Work; events: { seq: number; at: number; kind: string; text: string }[]; now: number } = $props();

  const rows = $derived(work.structure ? memberRows(work.structure, work.activities) : []);
  const notes = $derived(arrangementNotes(events).slice(-4).reverse());
  const origin = $derived(work.structure?.derived ? t("allocation.org.fromOrganisation") : t("allocation.org.arranged"));
</script>

{#if rows.length > 0}
  <Card title={t("allocation.org.title")} icon="users" padding="none">
    {#snippet actions()}<Badge tone="muted">{origin}</Badge>{/snippet}
    <ul>
      {#each rows as row (row.agent)}
        <!-- Positioned: the words for screen readers are absolute, and without a positioned parent they stretch the whole document. -->
        <li class="relative flex items-start gap-3 border-b border-line-soft px-4 py-2.5 last:border-b-0" style:padding-left="{1 + row.depth * 1.5}rem">
          {#if row.depth > 0}<Icon name="arrow-right" size={14} class="mt-1 shrink-0 text-faint" />{/if}
          <div class="min-w-0 flex-1">
            <p class="flex flex-wrap items-center gap-x-2 gap-y-0.5">
              <span class="font-mono text-sm font-medium">{oneLine(row.agent)}</span>
              <span class="text-xs text-muted"><span class="sr-only">{t("allocation.worker.rank")}: </span>{rankLabel(row.rank)}</span>
              {#if row.depth > 0 && row.boss}<span class="sr-only">{t("allocation.org.reportsTo", { boss: oneLine(row.boss) })}</span>{/if}
            </p>
            {#if row.responsibility}<p class="text-xs break-words text-muted">{oneLine(row.responsibility)}</p>{/if}
            {#if row.doing + row.done + row.blocked > 0}
              <p class="text-xs text-muted tabular-nums">{t("allocation.org.activities", { doing: row.doing, done: row.done, blocked: row.blocked })}</p>
            {/if}
          </div>
          <Badge tone={row.class ? classTone(row.class) : "muted"}><span class="sr-only">{t("allocation.worker.class")}: </span>{row.class ? classLabel(row.class) : t("allocation.org.followsRank")}</Badge>
        </li>
      {/each}
    </ul>
    {#if notes.length > 0}
      <ul class="border-t border-line-soft px-4 py-2.5 text-xs text-muted">
        {#each notes as note (note.seq)}
          <li class="flex gap-2 py-0.5"><Icon name="history" size={13} class="mt-0.5 shrink-0" /><span class="min-w-0 break-words">{oneLine(note.text)} <span class="text-muted">· {ago(note.at, now)}</span></span></li>
        {/each}
      </ul>
    {/if}
  </Card>
  <Callout tone="info" icon="info">{t("allocation.org.bounds")}</Callout>
{/if}
