<script lang="ts">
  import { fmt, t } from "../i18n/index.ts";
  import type { Envelope } from "../api.ts";
  import { shortHash } from "../plan.ts";
  import { commandText, minutes, oneLine } from "../work.ts";

  import Avatar from "./Avatar.svelte";
  import Badge from "./Badge.svelte";
  import Button from "./Button.svelte";
  import Callout from "./Callout.svelte";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";

  /** What a person approved for a piece of work: the most it may spend, the agents it may use, what they may reach and the commands
   * they may run without asking, and, always, what no envelope covers (ADR-0093). Nothing here edits a limit: a limit is changed by
   * writing a new envelope, which a person approves again. */
  let {
    envelope,
    state = "proposed",
    used,
    by,
    at,
    fingerprint,
    busy = false,
    onapprove,
    onreject,
    onwiden,
    class: klass = "",
  }: {
    envelope: Envelope;
    /** `proposed`: inside a plan, to be approved. `approved`: what the work runs with. */
    state?: "proposed" | "approved";
    /** What the work has used so far, beside each limit. */
    used?: { cost_micros: number; active_ms: number; rounds: number };
    by?: string;
    at?: number;
    fingerprint?: string;
    busy?: boolean;
    onapprove?: () => void;
    onreject?: () => void;
    onwiden?: () => void;
    class?: string;
  } = $props();

  const figures = $derived([
    { key: "money", label: t("work.meter.money"), value: fmt.usd(envelope.max_cost_micros), used: used ? fmt.usd(used.cost_micros) : null },
    { key: "time", label: t("work.meter.time"), value: t("work.minutes", { count: envelope.max_active_minutes }), used: used ? t("work.minutes", { count: minutes(used.active_ms) }) : null },
    { key: "rounds", label: t("work.meter.rounds"), value: fmt.number(envelope.max_rounds), used: used ? fmt.number(used.rounds) : null },
    { key: "agents", label: t("work.envelope.agentsAtOnce"), value: fmt.number(envelope.max_agents), used: null },
    { key: "disk", label: t("work.envelope.disk"), value: t("work.megabytes", { count: envelope.disk_mb }), used: null },
  ]);
  const commands = $derived(envelope.commands.map(commandText));
</script>

<section class={cn("overflow-hidden rounded-2xl border border-line bg-panel shadow-card", klass)} aria-label={t("ui.envelopeCard.label")}>
  <header class="flex items-center gap-2 border-b border-line-soft bg-panel-2 px-4 py-3">
    <Icon name="shield-check" size={15} class="text-accent-ink" />
    <h3 class="min-w-0 flex-1 truncate text-base font-semibold">{t("work.envelope.title")}</h3>
    {#if state === "proposed"}
      <Badge tone="warn"><Icon name="shield" size={12} />{t("plan.asksYou")}</Badge>
    {:else}
      <Badge tone="ok"><Icon name="check" size={12} />{by && at ? t("work.envelope.approvedBy", { by: oneLine(by), date: fmt.day(at) }) : t("work.envelope.approved")}</Badge>
    {/if}
  </header>

  <div class="px-4 py-3">
    <dl class="grid grid-cols-[repeat(auto-fit,minmax(7rem,1fr))] gap-3 pb-3">
      {#each figures as f (f.key)}
        <div class="min-w-0">
          <dt class="text-xs text-muted">{f.label}</dt>
          <dd class="text-md font-semibold tabular-nums">{f.value}</dd>
          {#if f.used}<dd class="text-xs text-faint tabular-nums">{t("work.envelope.used", { used: f.used })}</dd>{/if}
        </div>
      {/each}
    </dl>

    <dl class="divide-y divide-line-soft border-t border-line-soft text-sm">
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.agents")}</dt>
        <dd class="flex min-w-0 flex-wrap items-center gap-2">
          {#each envelope.agents as name (name)}<span class="inline-flex items-center gap-1.5"><Avatar size="xs" label={oneLine(name)} /><span class="break-words">{oneLine(name)}</span></span>{:else}<span class="text-muted">{t("work.none")}</span>{/each}
        </dd>
      </div>
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.reach")}</dt>
        <dd class="flex min-w-0 flex-wrap gap-1.5">
          {#each envelope.access as entry (entry)}<span class="mono rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-all">{oneLine(entry)}</span>{:else}<span class="text-muted">{t("work.none")}</span>{/each}
        </dd>
      </div>
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.commands")}</dt>
        <dd class="flex min-w-0 flex-wrap gap-1.5">
          {#each commands as line (line)}<span class="mono rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-all">{line}</span>{:else}<span class="text-muted">{t("work.none")}</span>{/each}
        </dd>
      </div>
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.web")}</dt>
        <dd class="flex min-w-0 flex-wrap gap-1.5">
          {#each envelope.hosts as host (host)}<span class="mono rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-all">{oneLine(host)}</span>{:else}<span class="text-muted">{t("work.envelope.noWebsite")}</span>{/each}
        </dd>
      </div>
    </dl>

    <Callout tone="warn" icon="shield" title={t("work.envelope.alwaysAsks")} class="mt-2">{t("work.envelope.alwaysAsksText")}</Callout>
  </div>

  {#if fingerprint || onapprove || onreject || onwiden}
    <footer class="flex items-center gap-2 border-t border-line-soft bg-panel-2 px-4 py-2.5">
      <span class="mono min-w-0 flex-1 truncate text-xs text-faint" title={fingerprint}>{fingerprint ? t("ui.planCard.fingerprint", { hash: shortHash(fingerprint) }) : ""}</span>
      {#if onreject}<Button size="sm" class="shrink-0" disabled={busy} onclick={onreject}>{t("ui.planCard.reject")}</Button>{/if}
      {#if onapprove}<Button size="sm" class="shrink-0" variant="primary" icon="check" disabled={busy} onclick={onapprove}>{t("work.envelope.approve")}</Button>{/if}
      {#if onwiden}<Button size="sm" class="shrink-0" icon="sliders" disabled={busy} onclick={onwiden}>{t("work.envelope.widen")}</Button>{/if}
    </footer>
  {/if}
</section>
