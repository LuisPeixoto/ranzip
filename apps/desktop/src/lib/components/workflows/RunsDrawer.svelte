<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { type WfRun, workflowRuns } from "../../api.ts";
  import { ago } from "../../format.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { Badge, Drawer, EmptyState, IconButton } from "../../ui/index.ts";
  import DeleteWorkflowRun from "./DeleteWorkflowRun.svelte";
  import { RUN_STATE_LABEL, ms } from "../../workflow.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  let { open = $bindable(false), id }: { open?: boolean; id: string } = $props();

  let runs = $state<WfRun[]>([]);
  let loaded = $state(false);

  onOpen(
    () => open,
    () => {
      loaded = false;
      void workflowRuns(id, 40).then((r) => {
        runs = r;
        loaded = true;
      });
    },
  );

  const TONE = { running: "info", waiting: "warn", completed: "ok", failed: "err", cancelled: "muted" } as const;
  const usd = (micros: number) => fmt.usd2(micros);

  let doomed = $state<WfRun | null>(null);
  let deleting = $state(false);
</script>

<Drawer bind:open title={t("common.runs")} subtitle={t("workflows.runsDrawer.theRunsOfThis")} icon="history">
  {#if loaded && runs.length === 0}
    <EmptyState icon="play" title={t("common.noRunsYet")} text={t("workflows.runsDrawer.pressTestRunTo")} />
  {:else}
    <ul class="divide-y divide-line-soft overflow-hidden rounded-2xl border border-line bg-panel">
      {#each runs as run (run.id)}
        <li class="flex items-center pr-2 transition duration-150 hover:bg-hover">
          <button type="button" class="flex min-w-0 flex-1 items-center gap-3 px-4 py-3 text-left" onclick={() => store.showWorkflows("run", run.workflow, run.id)}>
            <span class="min-w-0 flex-1">
              <span class="block truncate text-base font-medium">{run.fired.label}{run.test ? t("workflows.runsDrawer.test") : ""}</span>
              <span class="mt-0.5 block text-xs text-muted">{run.version ? `v${run.version}` : t("workflows.draftWord")} · {ago(run.started_at, store.now)} · {run.finished_at ? ms(Math.max(run.finished_at - run.started_at, 60_000)) : t("workflows.runsDrawer.going")} · <span class="mono">{usd(run.cost_micros)}</span></span>
            </span>
            <Badge tone={TONE[run.state]} dot={run.state === "running" || run.state === "waiting"} live={run.state === "running" || run.state === "waiting"}>{RUN_STATE_LABEL[run.state]}</Badge>
          </button>
          <IconButton size="sm" icon="trash" label={t("workflows.runsDrawer.delete", { when: ago(run.started_at, store.now) })} onclick={() => { doomed = run; deleting = true; }} />
        </li>
      {/each}
    </ul>
  {/if}
</Drawer>

<DeleteWorkflowRun bind:open={deleting} run={doomed} ondone={() => void (runs = runs.filter((r) => r.id !== doomed?.id))} />
