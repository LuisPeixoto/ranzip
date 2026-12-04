<script lang="ts">
  import { t as tr, said } from "../../i18n/index.ts";
  import { onDestroy } from "svelte";

  import {
    type AgentDetail,
    type CompareRow,
    type EvalCase,
    type EvalRun,
    type StoredCase,
    errorText,
    evalCancel,
    evalCases,
    evalCompare,
    evalDelete,
    evalPutCase,
    evalRemoveCase,
    evalRunning,
    evalRuns,
    evalStart,
    errorCode,
    evalCollect,
  } from "../../api.ts";
  import { eraseSummary } from "../../deletion.ts";
  import { ago, shorten } from "../../format.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Badge, Button, Callout, Card, ConfirmDelete, EmptyState, Icon, IconButton, Input, ScoreMatrix, Skeleton, Switch } from "../../ui/index.ts";
  import CaseEditor from "./CaseEditor.svelte";

  let { detail }: { detail: AgentDetail } = $props();
  const slug = $derived(detail.agent.slug);

  let cases = $state<StoredCase[]>([]);
  let runs = $state<EvalRun[]>([]);
  let running = $state(false);
  // Until the first answer arrives there is nothing to say about the cases: not even that there are none.
  let loaded = $state(false);
  let models = $state("");
  let offline = $state(false);
  let batch = $state(false);
  let collecting = $state<string | null>(null);
  const waiting = $derived(runs.find((r) => r.status === "pending_batch"));

  async function collect(id: string) {
    collecting = id;
    try {
      const run = await evalCollect(id);
      if (run.status === "pending_batch") toast.ok(tr("agents.agentEvals.stillWaiting"));
      await load();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      collecting = null;
    }
  }
  let selected = $state<{ caseName: string; runId: string } | null>(null);
  let change = $state<CompareRow[]>([]);
  let error = $state<string | null>(null);
  let editing = $state<EvalCase | null>(null);
  let editorOpen = $state(false);
  let timer: ReturnType<typeof setTimeout> | null = null;
  let alive = true;

  const shown = $derived(runs.slice(0, 5));
  const matrixRuns = $derived(shown.map((r) => ({ id: r.id, label: `v${r.version} · ${r.model}`, sub: r.status === "running" ? tr("agents.agentEvals.running") : ago(r.started_at, store.now) })));
  const names = $derived([...new Set([...cases.map((c) => c.case.name), ...shown.flatMap((r) => r.results.map((x) => x.case))])]);
  const cell = (caseName: string, runId: string) => {
    const result = runs.find((r) => r.id === runId)?.results.find((x) => x.case === caseName);
    if (!result) return { state: "none" as const };
    return { state: result.passed ? ("pass" as const) : ("fail" as const), note: (result.error ? said(result.error) : null) ?? result.checks.filter((c) => !c.passed).map((c) => c.check).join("; ") };
  };
  const result = $derived(selected ? runs.find((r) => r.id === selected!.runId)?.results.find((x) => x.case === selected!.caseName) : undefined);
  const counts = $derived({
    fixed: change.filter((c) => c.change === "Fixed").length,
    broke: change.filter((c) => c.change === "Broke").length,
  });

  async function load() {
    try {
      [cases, runs, running] = await Promise.all([evalCases(slug), evalRuns(slug), evalRunning(slug)]);
      error = null;
      if (runs.length >= 2) change = await evalCompare(runs[1].id, runs[0].id);
      else change = [];
    } catch (e) {
      error = errorText(e);
    }
    loaded = true;
    if (alive && (running || runs.some((r) => r.status === "running"))) {
      if (timer) clearTimeout(timer);
      timer = setTimeout(load, 1000);
    }
  }
  $effect(() => {
    void slug;
    loaded = false;
    void load();
  });
  onDestroy(() => {
    alive = false;
    if (timer) clearTimeout(timer);
  });

  async function run() {
    try {
      await evalStart({ batch, slug, models: models.split(",").map((m) => m.trim()).filter(Boolean), offline });
      running = true;
      await load();
    } catch (e) {
      toast.err(errorText(e));
    }
  }

  async function stop() {
    try {
      await evalCancel(slug);
    } catch (e) {
      toast.err(errorText(e));
    }
  }

  async function saveCase(c: EvalCase): Promise<{ text: string; code: string | null } | null> {
    try {
      await evalPutCase(slug, c);
      await load();
      return null;
    } catch (e) {
      return { text: errorText(e), code: errorCode(e) };
    }
  }

  // What is about to be deleted: a case by name, or an evaluation run.
  let doomedCase = $state("");
  let caseOpen = $state(false);
  let doomedRun = $state<EvalRun | null>(null);
  let runOpen = $state(false);
  let deleting = $state(false);

  async function removeCase() {
    deleting = true;
    try {
      await evalRemoveCase(slug, doomedCase);
      caseOpen = false;
      await load();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      deleting = false;
    }
  }

  async function removeRun() {
    if (!doomedRun) return;
    deleting = true;
    try {
      const done = await evalDelete(doomedRun.id);
      if (selected?.runId === doomedRun.id) selected = null;
      runOpen = false;
      toast.ok(tr("deletion.eval.deleted"));
      const { left } = eraseSummary(done);
      if (left) toast.info(left);
      await load();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      deleting = false;
    }
  }

  function openRun(id: string) {
    store.showRuns();
    void store.select(id);
  }
</script>

<div class="h-full overflow-y-auto">
  <div class="mx-auto flex max-w-5xl flex-col gap-6 p-8">
    {#if error}<Callout tone="err" title={tr("agents.agentEvals.evaluationsCouldNotBe")}>{error}</Callout>{/if}

    <section aria-labelledby="results-title">
      <div class="mb-3 flex flex-wrap items-center gap-3">
        <h2 id="results-title" class="text-lg font-semibold">{tr("agents.agentEvals.results")}</h2>
        {#if counts.fixed || counts.broke}
          <span class="flex gap-1.5 text-xs"><Badge tone="ok">{tr("agents.agentEvals.fixed", { count: counts.fixed })}</Badge><Badge tone={counts.broke ? "err" : "muted"}>{tr("agents.agentEvals.broke", { count: counts.broke })}</Badge><span class="self-center text-faint">{tr("agents.agentEvals.sinceTheRunBefore")}</span></span>
        {/if}
        <span class="flex-1"></span>
        <Input class="w-64" size="sm" bind:value={models} placeholder={tr("agents.agentEvals.otherModelsToTry")} aria-label={tr("agents.agentEvals.modelsToTry")} disabled={running} />
        <Switch bind:checked={offline} disabled={running}>{tr("agents.agentEvals.offline")}</Switch>
        <Switch bind:checked={batch} disabled={running}>{tr("agents.agentEvals.batch")}</Switch>
        {#if running}
          <Button icon="stop" onclick={stop}>{tr("common.stop")}</Button>
        {:else}
          <Button variant="primary" icon="play" disabled={cases.length === 0} onclick={run}>{tr("agents.agentEvals.runEvaluation")}</Button>
        {/if}
      </div>

      {#if waiting}
        <Callout tone="info" class="mb-4" title={tr("agents.agentEvals.waitingTitle")}>
          {tr("agents.agentEvals.waitingText")}
          {#snippet actions()}
            <Button size="sm" icon="refresh" loading={collecting === waiting.id} onclick={() => collect(waiting.id)}>{tr("agents.agentEvals.checkNow")}</Button>
          {/snippet}
        </Callout>
      {/if}
      {#if !loaded}
        <Skeleton class="h-40 rounded-2xl" />
      {:else if cases.length === 0}
        <EmptyState icon="flask" title={tr("agents.agentEvals.noCasesYet")} text={tr("agents.agentEvals.aCaseIsSomething")} />
      {:else if shown.length === 0}
        <EmptyState icon="flask" title={tr("agents.agentEvals.notRunYet")} text={tr("agents.agentEvals.runTheEvaluationTo")} />
      {:else}
        <ScoreMatrix cases={names} runs={matrixRuns} {cell} {selected} onselect={(caseName, runId) => (selected = { caseName, runId })} onremove={(column) => { doomedRun = runs.find((r) => r.id === column.id) ?? null; runOpen = true; }} />
        {#if result && selected}
          <Card class="mt-4" title={selected.caseName} icon={result.passed ? "check-circle" : "x-circle"}>
            {#snippet actions()}{#if result.execution}<Button size="sm" icon="external" onclick={() => openRun(result.execution!)}>{tr("common.openTheRun")}</Button>{/if}{/snippet}
            <p class="mb-3 text-sm text-muted">{tr("agents.agentEvals.resultSummary", {
              steps: tr("agents.agentEvals.steps", { count: result.steps }),
              tools: tr("agents.agentEvals.toolCalls", { count: result.tool_calls }),
              state: result.state.replaceAll("_", " "),
            })}</p>
            {#if result.error}<p class="mb-2 text-sm text-err" role="alert">{said(result.error)}</p>{/if}
            <ul class="space-y-1.5">
              {#each result.checks as c (c.check)}
                <li class="flex items-start gap-2 text-sm"><Icon name={c.passed ? "check" : "x"} size={14} stroke={2.4} class="mt-0.5 shrink-0 {c.passed ? 'text-ok' : 'text-err'}" /><span><span class="font-medium">{c.check}</span>{#if !c.passed}<span class="text-muted"> — {shorten(c.detail, 200)}</span>{/if}</span></li>
              {/each}
            </ul>
            {#if result.judge}
              <div class="mt-3 rounded-xl border border-line bg-panel-2 p-3 text-sm"><p class="font-medium">{tr("agents.agentEvals.graderOutOf5", { score: result.judge.score })} <span class="font-normal text-faint">· {result.judge.model}</span></p><p class="mt-1 text-muted">{result.judge.reasons}</p></div>
            {/if}
          </Card>
        {/if}
      {/if}
    </section>

    <section aria-labelledby="cases-title">
      <div class="mb-3 flex items-center gap-3">
        <h2 id="cases-title" class="flex-1 text-lg font-semibold">{tr("agents.agentEvals.cases")} <span class="text-sm font-normal text-faint">{cases.length}</span></h2>
        <Button size="sm" icon="plus" onclick={() => { editing = null; editorOpen = true; }}>{tr("agents.agentEvals.newCase")}</Button>
      </div>
      <div class="space-y-2">
        {#each cases as c (c.id)}
          <div class="raised flex items-start gap-3 rounded-xl border border-line bg-panel px-3.5 py-3">
            <div class="min-w-0 flex-1">
              <p class="mono text-md font-medium">{c.case.name}</p>
              <p class="mt-0.5 line-clamp-2 text-sm text-muted">{c.case.prompt}</p>
              <p class="mt-1.5 flex flex-wrap items-center gap-1.5 text-xs text-faint">{tr("agents.agentEvals.checkCount", { count: c.case.checks.length })}{#if c.case.judge}<Badge tone="accent">{tr("agents.agentEvals.graded")}</Badge>{/if}{#each c.case.tags as t (t)}<Badge tone="muted">{t}</Badge>{/each}</p>
            </div>
            <IconButton icon="edit" label={tr("agents.agentEvals.edit", { name: c.case.name })} onclick={() => { editing = c.case; editorOpen = true; }} />
            <IconButton icon="trash" label={tr("agents.agentEvals.delete", { name: c.case.name })} onclick={() => { doomedCase = c.case.name; caseOpen = true; }} />
          </div>
        {/each}
      </div>
    </section>
  </div>
</div>

<CaseEditor bind:open={editorOpen} initial={editing} onsave={saveCase} />

<ConfirmDelete bind:open={caseOpen} title={tr("deletion.eval.caseTitle", { name: doomedCase })} confirmLabel={tr("deletion.eval.caseConfirm")} gone={[tr("deletion.eval.caseGone")]} kept={[tr("deletion.eval.caseKept")]} busy={deleting} onconfirm={removeCase} />

<ConfirmDelete
  bind:open={runOpen}
  title={tr("deletion.eval.runTitle")}
  confirmLabel={tr("deletion.eval.runConfirm")}
  warning={doomedRun?.status === "pending_batch" ? tr("deletion.eval.batch") : null}
  gone={[tr("deletion.eval.runGone", { count: doomedRun?.results.length ?? 0 })]}
  kept={[tr("deletion.eval.runKept")]}
  busy={deleting}
  onconfirm={removeRun}
/>
