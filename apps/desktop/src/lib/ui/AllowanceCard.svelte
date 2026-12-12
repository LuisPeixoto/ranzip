<script lang="ts">
  import { fmt, t } from "../i18n/index.ts";
  import type { Allowance } from "../api.ts";
  import { accessChoices, outboxChoices } from "../allowance.ts";
  import { oneLine } from "../work.ts";

  import Badge from "./Badge.svelte";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";

  /** The ceiling a person sets once: how far any envelope may go (ADR-0103). It reads the ceiling the way the envelope card reads an
   * envelope, so the two can be compared. `proposed`: a plan carries it because none is saved, and approving the plan saves it. */
  let { allowance, proposed = false, class: klass = "" }: { allowance: Allowance; proposed?: boolean; class?: string } = $props();

  const figures = $derived([
    { key: "money", label: t("work.meter.money"), value: fmt.usd(allowance.max_cost_micros) },
    { key: "time", label: t("work.meter.time"), value: t("work.minutes", { count: allowance.max_active_minutes }) },
    { key: "rounds", label: t("work.meter.rounds"), value: fmt.number(allowance.max_rounds) },
    { key: "agents", label: t("work.envelope.agentsAtOnce"), value: fmt.number(allowance.max_agents) },
    { key: "disk", label: t("work.envelope.disk"), value: t("work.megabytes", { count: allowance.disk_mb }) },
  ]);
  const access = $derived(accessChoices().filter((c) => allowance.access.includes(c.value)));
  const outbox = $derived(outboxChoices().filter((c) => allowance.outbox.includes(c.value)));
</script>

<section class={cn("overflow-hidden rounded-2xl border border-line bg-panel shadow-card", klass)} aria-label={t("ui.allowanceCard.label")}>
  <header class="flex items-center gap-2 border-b border-line-soft bg-panel-2 px-4 py-3">
    <Icon name="sliders" size={15} class="text-accent-ink" />
    <h3 class="min-w-0 flex-1 truncate text-base font-semibold">{t("allowance.title")}</h3>
    {#if proposed}<Badge tone="info"><Icon name="check" size={12} />{t("allowance.proposed")}</Badge>{/if}
  </header>
  <div class="px-4 py-3">
    <dl class="grid grid-cols-[repeat(auto-fit,minmax(7rem,1fr))] gap-3 pb-3">
      {#each figures as f (f.key)}
        <div class="min-w-0">
          <dt class="text-xs text-muted">{f.label}</dt>
          <dd class="text-md font-semibold tabular-nums">{f.value}</dd>
        </div>
      {/each}
    </dl>
    <dl class="divide-y divide-line-soft border-t border-line-soft text-sm">
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.reach")}</dt>
        <dd class="flex min-w-0 flex-wrap gap-1.5">
          {#each access as c (c.value)}<span class="rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-words">{c.label}</span>{:else}<span class="text-muted">{t("work.none")}</span>{/each}
        </dd>
      </div>
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.outbox")}</dt>
        <dd class="flex min-w-0 flex-wrap gap-1.5">
          {#each outbox as c (c.value)}<span class="rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-words">{c.label}</span>{:else}<span class="text-muted">{t("work.envelope.noOutbox")}</span>{/each}
        </dd>
      </div>
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("work.envelope.web")}</dt>
        <dd class="flex min-w-0 flex-wrap gap-1.5">
          {#each allowance.hosts as host (host)}<span class="mono rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-all">{oneLine(host)}</span>{:else}<span class="text-muted">{t("work.envelope.noWebsite")}</span>{/each}
        </dd>
      </div>
      <div class="grid grid-cols-[6.5rem_1fr] gap-3 py-2.5">
        <dt class="pt-0.5 text-xs text-muted">{t("allowance.fetch")}</dt>
        <dd class="min-w-0">
          <Badge tone={allowance.fetch_dependencies ? "warn" : "muted"}>{allowance.fetch_dependencies ? t("allowance.fetchAllowed") : t("allowance.fetchNotAllowed")}</Badge>
        </dd>
      </div>
    </dl>
    {#if proposed}<p class="mt-2 text-xs text-muted">{t("allowance.proposedText")}</p>{/if}
  </div>
</section>
