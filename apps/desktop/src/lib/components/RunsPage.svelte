<script lang="ts">
  import { t } from "../i18n/index.ts";
  import { ago, shorten, shortId } from "../format.ts";
  import { inFilter, type RunFilter, runningCount, usd } from "../shell.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { Badge, Button, Checkbox, EmptyState, Icon, IconButton, PageHeader, Segmented, Stat } from "../ui/index.ts";
  import type { Execution } from "../api.ts";
  import DeleteRuns from "./DeleteRuns.svelte";
  import StatusBadge from "./StatusBadge.svelte";

  let filter = $state<RunFilter>("all");

  const shown = $derived(store.runs.filter((r) => inFilter(r, filter)));
  const count = (f: RunFilter) => store.runs.filter((r) => inFilter(r, f)).length;
  const waiting = $derived(count("waiting"));
  const spent = $derived(store.runs.reduce((sum, r) => sum + r.usage.cost_micros, 0));

  let selected = $state<string[]>([]);
  // Only what is on screen can be deleted: a selection hidden by the filter is not acted on.
  const picked = $derived(shown.filter((r) => selected.includes(r.id)));
  const toggle = (id: string) => (selected = selected.includes(id) ? selected.filter((other) => other !== id) : [...selected, id]);

  let confirming = $state(false);
  let doomed = $state<Execution[]>([]);
  let allFinished = $state(false);
  function ask(runs: Execution[], finished = false) {
    doomed = runs;
    allFinished = finished;
    confirming = true;
  }
</script>

<div class="h-full overflow-y-auto">
  <div class="mx-auto max-w-[1100px] p-6">
    <PageHeader title={t("common.runs")} subtitle={t("runsPage.everythingYouAskedRanzip")} glow>
      {#snippet actions()}
        {#if count("finished") > 0}<Button variant="ghost" icon="trash" onclick={() => ask([], true)}>{t("runsPage.deleteAllFinished")}</Button>{/if}
        <Button variant="primary" icon="plus" onclick={() => { store.continuing = null; store.showForm(); }}>{t("common.newRun")}</Button>
      {/snippet}
    </PageHeader>

    {#if store.runs.length === 0}
      <EmptyState icon="history" title={t("common.noRunsYet")} text={t("runsPage.sayWhatYouWant")}>
        {#snippet actions()}<Button variant="primary" icon="plus" onclick={() => store.showForm()}>{t("common.newRun")}</Button>{/snippet}
      </EmptyState>
    {:else}
      <div class="mb-5 grid gap-4 sm:grid-cols-3">
        <Stat icon="play" label={t("runsPage.runningNow")} value={runningCount(store.runs)} detail={t("runsPage.listed", { count: store.runs.length })} />
        <Stat icon="shield" label={t("common.waitingForYou")} value={waiting} detail={t("runsPage.needDecision", { count: waiting })} />
        <Stat icon="dollar" label={t("runsPage.costOfTheseRuns")} value={usd(spent)} detail={t("runsPage.withWhatAgentsStarted")} />
      </div>

      <div class="mb-3 flex flex-wrap items-center justify-between gap-3">
        <Segmented
          label={t("common.show")}
          bind:value={filter}
          options={[
            { value: "all", label: t("runsPage.filter.all", { count: store.runs.length }) },
            { value: "running", label: t("runsPage.filter.running", { count: count("running") }) },
            { value: "waiting", label: t("runsPage.filter.waiting", { count: waiting }) },
            { value: "finished", label: t("runsPage.filter.finished", { count: count("finished") }) },
          ]}
        />
        {#if picked.length}
          <div class="flex items-center gap-2.5">
            <span class="text-sm text-muted" role="status">{t("runsPage.selected", { count: picked.length })}</span>
            <Button variant="ghost" size="sm" onclick={() => (selected = [])}>{t("runsPage.clearSelection")}</Button>
            <Button variant="danger" size="sm" icon="trash" onclick={() => ask(picked)}>{t("deletion.runsConfirm", { count: picked.length })}</Button>
          </div>
        {/if}
      </div>

      {#if shown.length === 0}
        <p class="rounded-2xl border border-dashed border-line-strong bg-panel px-6 py-8 text-center text-base text-muted">{t("runsPage.noRunsHere")}</p>
      {:else}
        <ul aria-label={t("common.runs")} class="divide-y divide-line-soft overflow-hidden rounded-2xl border border-line bg-panel shadow-card">
          {#each shown as run (run.id)}
            <li class={["flex items-center gap-3 pr-3 pl-4 transition duration-150", selected.includes(run.id) ? "bg-select" : "hover:bg-hover"]}>
              <Checkbox checked={selected.includes(run.id)} onchange={() => toggle(run.id)} aria-label={t("runsPage.selectRun", { prompt: shorten(run.request.prompt, 60) })} />
              <button type="button" onclick={() => void store.select(run.id)} class="flex min-w-0 flex-1 items-center gap-3 py-3 text-left">
                <span class="min-w-0 flex-1">
                  <span class="block truncate text-md font-medium">{shorten(run.request.prompt, 110)}</span>
                  <span class="mt-0.5 flex flex-wrap items-center gap-x-3 gap-y-1 text-xs text-muted">
                    <span class="mono">{shortId(run.id)}</span>
                    {#if run.agent}
                      <span class="inline-flex items-center gap-1"><Icon name={run.agent.team ? "users" : "bot"} size={12} />{run.agent.team ?? run.agent.slug} v{run.agent.version}</span>
                    {/if}
                    {#if store.subRuns[run.id]}
                      <span class="inline-flex items-center gap-1"><Icon name="branch" size={12} />{store.subRuns[run.id]} sub-run{store.subRuns[run.id] === 1 ? "" : "s"}</span>
                    {/if}
                    <span class="mono tnum">{usd(run.usage.cost_micros)}</span>
                  </span>
                </span>
                {#if store.needsYou[run.id]}<Badge tone="warn" dot>{t("runsPage.needsYouInThe")}</Badge>{/if}
                <StatusBadge state={run.state} />
                <span class="tnum min-w-20 shrink-0 text-right text-xs whitespace-nowrap text-muted">{ago(run.created_at, store.now)}</span>
              </button>
              <IconButton label={t("runsPage.deleteRun", { prompt: shorten(run.request.prompt, 60) })} icon="trash" size="sm" onclick={() => ask([run])} />
            </li>
          {/each}
        </ul>
      {/if}
    {/if}
  </div>
</div>

<DeleteRuns bind:open={confirming} runs={doomed} {allFinished} ondone={() => (selected = [])} />
