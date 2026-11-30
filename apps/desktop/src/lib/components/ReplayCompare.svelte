<script lang="ts">
  import { fmt, t } from "../i18n/index.ts";
  import { type Execution, errorText, runDetail } from "../api.ts";
  import { tokens } from "../format.ts";
  import { usd } from "../shell.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { Button, Callout, Card, Markdown, Skeleton } from "../ui/index.ts";

  /** A replay beside the run it repeats (ADR-0061). */
  let { original, replay, recorded }: { original: string; replay: Execution; recorded: boolean } = $props();

  let source = $state<Execution | null>(null);
  let error = $state<string | null>(null);

  $effect(() => {
    const id = original;
    runDetail(id).then(
      (d) => {
        if (id === original) [source, error] = [d.execution, null];
      },
      (e) => (error = errorText(e)),
    );
  });

  const rows = (run: Execution) => [
    { key: t("replayCompare.model"), value: run.request.model },
    { key: t("replayCompare.steps"), value: String(run.usage.model_calls) },
    { key: t("replayCompare.toolCalls"), value: String(run.tool_calls_requested) },
    { key: t("replayCompare.tokens"), value: fmt.number(tokens(run.usage)) },
    { key: t("replayCompare.cost"), value: usd(run.usage.cost_micros) },
  ];
</script>

<Card title={t("replayCompare.title")} icon="refresh">
  {#if error}
    <Callout tone="err">{error}</Callout>
  {:else if !source}
    <Skeleton class="h-32 rounded-xl" />
  {:else}
    <div class="grid gap-4 md:grid-cols-2">
      {#each [{ title: t("replayCompare.original"), run: source }, { title: t("replayCompare.replay"), run: replay }] as side (side.title)}
        <section aria-label={side.title} class="min-w-0">
          <h3 class="mb-2 text-sm font-semibold">{side.title}</h3>
          <dl class="mb-3 space-y-1 text-sm">
            {#each rows(side.run) as row (row.key)}
              <div class="flex justify-between gap-3"><dt class="text-muted">{row.key}</dt><dd class="mono truncate tabular-nums">{row.value}</dd></div>
            {/each}
          </dl>
          <div class="selectable max-h-64 overflow-y-auto rounded-xl border border-line bg-panel-2 px-3 py-2">
            {#if side.run.result}<Markdown text={side.run.result.text} />{:else}<p class="text-sm text-muted">{t("replayCompare.noAnswer")}</p>{/if}
          </div>
        </section>
      {/each}
    </div>
    <div class="mt-3 flex flex-wrap items-center justify-between gap-2">
      {#if recorded}<p class="text-xs text-faint">{t("replayCompare.recorded")}</p>{:else}<span></span>{/if}
      <Button size="sm" variant="ghost" icon="external" onclick={() => void store.select(original)}>{t("replayCompare.open")}</Button>
    </div>
  {/if}
</Card>
