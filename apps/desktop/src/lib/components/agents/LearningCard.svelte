<script lang="ts">
  import { type AgentDetail, type LearningSummary, errorText, learningSummary } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { modeOf } from "../../learning.ts";
  import { usd } from "../../shell.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { Button, Callout, Card } from "../../ui/index.ts";

  /** How an agent learns, and the last 30 days of it in numbers. `version` changes when what it learned does. */
  let { detail, version }: { detail: AgentDetail; version: number } = $props();

  const DAYS = 30 * 86_400_000;
  const spec = $derived(detail.version.spec);
  const mode = $derived(spec.agent_memory ? modeOf(spec) : "off");
  const id = $derived(detail.agent.id);

  let summary = $state<LearningSummary | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    void version;
    const agent = id;
    learningSummary(agent, Date.now() - DAYS).then(
      (found) => {
        if (agent === id) [summary, error] = [found, null];
      },
      (e) => (error = errorText(e)),
    );
  });

  const how = $derived(
    !spec.agent_memory ? t("learning.card.noMemory") : mode === "off" ? t("learning.card.off") : mode === "suggest" ? t("learning.card.suggest") : t("learning.card.automatic"),
  );
  const numbers = $derived(
    summary
      ? [
          { label: t("learning.card.learned"), value: String(summary.added) },
          { label: t("learning.card.corrected"), value: String(summary.corrected) },
          { label: t("learning.card.reinforced"), value: String(summary.reinforced) },
          { label: t("learning.card.cost"), value: usd(summary.cost_micros) },
        ]
      : [],
  );
</script>

<Card title={t("learning.card.title")} icon="zap">
  {#snippet actions()}
    <Button size="sm" variant="ghost" icon="sliders" onclick={() => (agents.tab = "definition")}>{t("learning.card.change")}</Button>
  {/snippet}
  <div class="space-y-3">
    <p class="text-base">{how}</p>
    {#if mode !== "off"}<p class="text-sm text-muted">{spec.learning?.model ? t("learning.card.model", { model: spec.learning.model }) : t("learning.card.runModel")}</p>{/if}
    {#if summary && (summary.runs > 0 || mode !== "off")}
      <dl class="flex flex-wrap gap-x-9 gap-y-3">
        {#each numbers as n (n.label)}
          <div><dt class="text-xs text-muted">{n.label}</dt><dd class="tnum text-xl font-semibold">{n.value}</dd></div>
        {/each}
      </dl>
    {/if}
    {#if summary?.problem}<Callout tone="warn">{t("learning.card.problem", { error: summary.problem })}</Callout>{/if}
    {#if error}<Callout tone="err">{error}</Callout>{/if}
  </div>
</Card>
