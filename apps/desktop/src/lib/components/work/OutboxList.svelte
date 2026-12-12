<script lang="ts">
  import { ago } from "../../format.ts";
  import { fmt, said, t } from "../../i18n/index.ts";
  import type { OutboxItem } from "../../api.ts";
  import { shortHash } from "../../plan.ts";
  import { type OutboxGroups, stateLook } from "../../review.ts";
  import { oneLine } from "../../work.ts";
  import { Badge, Button, Callout, Checkbox, CodeBlock, Icon } from "../../ui/index.ts";

  /**
   * What the agents asked to do that leaves the computer, kept for the person (ADR-0103). Each item is shown as the call it will be sent
   * as: the line the tool wrote about it, who asked, and the exact arguments on request. The line was written by a tool from what an
   * agent said, so it is text and nothing else. A ticked item is sent by the one confirmation, exactly as it is shown here.
   */
  let {
    groups,
    selected,
    busy = false,
    now,
    ontoggle,
    ondiscard,
    onsettle,
  }: {
    groups: OutboxGroups;
    selected: ReadonlySet<string>;
    busy?: boolean;
    now: number;
    ontoggle: (id: string, on: boolean) => void;
    ondiscard: (item: OutboxItem) => void;
    onsettle: (item: OutboxItem, sent: boolean) => void;
  } = $props();

  // Kept by item id, so that a list read again does not close what a person opened.
  let opened = $state<Record<string, boolean>>({});
  const panel = $props.id();
  // The arguments are shown whole, up to a size, and the cut says so.
  const SHOWN = 4_000;
  const argumentsOf = (item: OutboxItem): { text: string; cut: boolean } => {
    const text = JSON.stringify(item.arguments ?? null, null, 2) ?? "null";
    return text.length > SHOWN ? { text: text.slice(0, SHOWN), cut: true } : { text, cut: false };
  };
</script>

{#snippet details(item: OutboxItem)}
  {@const call = argumentsOf(item)}
  <div class="mt-2 flex flex-col gap-1.5">
    <button
      type="button"
      class="inline-flex w-fit items-center gap-1 rounded text-xs text-muted transition hover:text-fg"
      aria-expanded={opened[item.id] === true}
      aria-controls={opened[item.id] === true ? `${panel}-${item.id}` : undefined}
      onclick={() => (opened[item.id] = opened[item.id] !== true)}
    >
      <Icon name={opened[item.id] === true ? "chevron-down" : "chevron-right"} size={12} />
      {opened[item.id] === true ? t("review.outbox.hideCall") : t("review.outbox.showCall")}
    </button>
    {#if opened[item.id] === true}
      <div id="{panel}-{item.id}">
        <CodeBlock code={call.text} language="json" maxHeight={200} label={t("review.outbox.callOf", { tool: oneLine(item.tool) })} />
        {#if call.cut}<p class="mt-1 text-xs text-muted">{t("review.outbox.callCut")}</p>{/if}
      </div>
    {/if}
  </div>
{/snippet}

{#snippet origin(item: OutboxItem)}
  <span class="mono break-all">{oneLine(item.tool)}</span>
  {#if item.agent}<span aria-hidden="true">·</span><span class="break-words">{t("review.outbox.askedBy", { agent: oneLine(item.agent) })}</span>{/if}
  <span aria-hidden="true">·</span><span class="tabular-nums">{ago(item.queued_at, now)}</span>
  <span aria-hidden="true">·</span><span class="mono" title={item.call_hash}>{t("review.outbox.fingerprint", { hash: shortHash(item.call_hash) })}</span>
{/snippet}

{#if groups.doubt.length > 0}
  <ul class="mb-3 flex flex-col gap-3">
    {#each groups.doubt as item (item.id)}
      <li>
        <Callout tone="err" icon="alert" title={t("review.outbox.doubtTitle")}>
          <p class="font-medium break-words">{oneLine(item.preview)}</p>
          <p class="mt-1 flex flex-wrap items-center gap-x-1.5 text-xs text-muted">{@render origin(item)}</p>
          <p class="mt-2 text-sm">{t("review.outbox.doubtText")}</p>
          {#snippet actions()}
            <Button size="sm" disabled={busy} onclick={() => onsettle(item, true)}>{t("review.outbox.wentOut")}</Button>
            <Button size="sm" disabled={busy} onclick={() => onsettle(item, false)}>{t("review.outbox.didNotGoOut")}</Button>
          {/snippet}
        </Callout>
      </li>
    {/each}
  </ul>
{/if}

{#if groups.open.length > 0}
  <ul class="divide-y divide-line-soft rounded-xl border border-line">
    {#each groups.open as item (item.id)}
      {@const look = stateLook(item.state)}
      <li class="flex items-start gap-3 px-3 py-2.5">
        <div class="min-w-0 flex-1">
          <Checkbox checked={selected.has(item.id)} disabled={busy} onchange={(e) => ontoggle(item.id, e.currentTarget.checked)}>
            <span class="font-medium break-words">{oneLine(item.preview)}</span>
          </Checkbox>
          <p class="mt-1 ml-6.5 flex flex-wrap items-center gap-x-1.5 text-xs text-muted">{@render origin(item)}</p>
          {#if item.state === "failed" && item.error}
            <p class="mt-1 ml-6.5 text-xs break-words text-err">{t("review.outbox.failedWith", { reason: oneLine(said(item.error)) })}</p>
          {/if}
          <div class="ml-6.5">{@render details(item)}</div>
        </div>
        <Badge tone={look.tone} class="shrink-0">{look.text}</Badge>
        <Button size="sm" variant="ghost" icon="trash" class="shrink-0" disabled={busy} aria-label={t("review.outbox.discardItem", { item: oneLine(item.preview) })} onclick={() => ondiscard(item)}>{t("review.outbox.discard")}</Button>
      </li>
    {/each}
  </ul>
{/if}

{#if groups.closed.length > 0}
  <ul class="mt-3 divide-y divide-line-soft rounded-xl border border-line-soft">
    {#each groups.closed as item (item.id)}
      {@const look = stateLook(item.state)}
      <li class="flex items-start gap-3 px-3 py-2.5">
        <div class="min-w-0 flex-1">
          <p class="break-words text-muted">{oneLine(item.preview)}</p>
          <p class="mt-0.5 flex flex-wrap items-center gap-x-1.5 text-xs text-muted">
            {@render origin(item)}
            {#if item.decided_by && item.decided_at}<span aria-hidden="true">·</span><span>{t("review.outbox.decided", { by: oneLine(item.decided_by), date: fmt.stamp(item.decided_at) })}</span>{/if}
          </p>
          {#if item.state === "sent" && item.result}<p class="mt-1 text-xs break-words text-muted">{t("review.outbox.said", { text: oneLine(said(item.result)) })}</p>{/if}
          {#if item.error}<p class="mt-1 text-xs break-words text-muted">{oneLine(said(item.error))}</p>{/if}
        </div>
        <Badge tone={look.tone} class="shrink-0">{look.text}</Badge>
      </li>
    {/each}
  </ul>
{/if}
