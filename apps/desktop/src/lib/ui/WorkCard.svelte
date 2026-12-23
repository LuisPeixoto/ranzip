<script lang="ts">
  import { t } from "../i18n/index.ts";
  import type { WorkRow } from "../api.ts";
  import { kindLabel, meters, nowLine, oneLine, workActions, workLook } from "../work.ts";

  import Avatar from "./Avatar.svelte";
  import Badge from "./Badge.svelte";
  import Button from "./Button.svelte";
  import Icon from "./Icon.svelte";
  import Sparkbar from "./Sparkbar.svelte";
  import { cn } from "./cn.ts";

  /** A piece of work the agents do in rounds: where it stands, what it has used of its envelope and who is on it (ADR-0092). Every
   * sentence is written from the record, so no model phrases it; the title and the agents' names are shown as data. */
  let {
    row,
    goal,
    busy = false,
    onopen,
    onpause,
    oncontinue,
    class: klass = "",
  }: {
    row: WorkRow;
    /** The goal in the person's words, when the card has room for it. */
    goal?: string;
    busy?: boolean;
    onopen?: () => void;
    onpause?: () => void;
    oncontinue?: () => void;
    class?: string;
  } = $props();

  const look = $derived(workLook(row.status));
  const bars = $derived(meters(row));
  const actions = $derived(workActions(row.status, row.open_questions));
  const asks = $derived(row.status === "waiting_you" && row.open_questions > 0);
  const take = $derived(row.status === "done" && row.handed_over);
</script>

<section
  class={cn(
    "overflow-hidden rounded-2xl border bg-panel shadow-card",
    row.status === "waiting_you" ? "border-warn/45 shadow-2 ring-4 ring-warn/10" : "border-line",
    klass,
  )}
  aria-label={t("ui.workCard.label", { title: oneLine(row.title) })}
>
  <header class="flex items-center gap-2.5 border-b border-line-soft bg-panel-2 px-4 py-3 font-semibold">
    <Icon name="target" size={15} class="text-accent-ink" />
    <span class="min-w-0 flex-1 truncate" title={oneLine(row.title)}>{oneLine(row.title)}</span>
    <Badge tone="muted" variant="outline">{kindLabel(row.kind)}</Badge>
    <span role="status">
      <Badge tone={look.tone} live={look.live}>{#if look.icon}<Icon name={look.icon} size={12} />{/if}{look.text}</Badge>
    </span>
  </header>

  <div class="px-4 py-3">
    {#if goal}<p class="mb-3 leading-relaxed break-words text-muted">{oneLine(goal)}</p>{/if}
    <div class="grid grid-cols-3 gap-4">
      {#each bars as bar (bar.key)}
        <div class="min-w-0">
          <div class="flex items-baseline justify-between gap-2 text-xs"><span class="text-muted">{bar.label}</span><span class="font-semibold tabular-nums">{bar.used} <span class="font-normal text-faint">/ {bar.limit}</span></span></div>
          <Sparkbar value={bar.share} label={bar.label} tone={bar.tone} class="mt-1 w-full" />
        </div>
      {/each}
    </div>
    <p class="mt-3 flex items-center gap-2 text-xs text-muted">
      <span class="flex -space-x-1.5">
        {#each row.agents.slice(0, 4) as name (name)}<Avatar size="xs" label={oneLine(name)} />{/each}
      </span>
      <span class="min-w-0 break-words">{nowLine(row)}</span>
    </p>
  </div>

  <footer class="flex flex-wrap items-center justify-end gap-2 border-t border-line-soft bg-panel-2 px-4 py-2.5">
    {#if actions.pause && onpause}<Button size="sm" variant="ghost" icon="pause" disabled={busy} onclick={onpause}>{t("work.pause")}</Button>{/if}
    {#if actions.continue && oncontinue && !take}<Button size="sm" variant="ghost" icon="refresh" disabled={busy} onclick={oncontinue}>{t("work.continue")}</Button>{/if}
    {#if asks}
      <Button size="sm" variant="primary" icon="message" onclick={onopen}>{t("work.answer")}</Button>
    {:else if take}
      <Button size="sm" variant="primary" icon="git-branch" onclick={onopen}>{t("work.takeBranch")}</Button>
    {/if}
    <Button size="sm" onclick={onopen}>{t("work.open")}</Button>
  </footer>
</section>
