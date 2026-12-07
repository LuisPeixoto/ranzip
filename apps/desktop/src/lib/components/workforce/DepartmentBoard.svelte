<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { type Overview, type WorkerView, errorText, workerMove } from "../../api.ts";
  import { usd } from "../../shell.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { workforce } from "../../stores/workforce.svelte.ts";
  import { Avatar, Badge, TaskBoard } from "../../ui/index.ts";
  import { levelLabel } from "../../workforce.ts";

  /** Workers in their departments. A drop only asks for the move; the core decides whether it may happen. */
  let { overview, selected, onselect }: { overview: Overview; selected: string | null; onselect: (id: string) => void } = $props();

  let moving = $state<string | null>(null);

  const lanes = $derived(overview.settings.departments.map((d) => ({ id: d.slug, name: d.name, tone: "muted" as const })));
  const items = $derived(
    [...overview.workers].sort((a, b) => a.name.localeCompare(b.name)).map((view) => ({ id: view.worker.agent, lane: view.worker.department, label: view.name, view })),
  );
  const members = (view: WorkerView) => {
    const team = workforce.teams.find((x) => x.team.slug === view.worker.agent);
    return team ? new Set([team.team.lead, ...team.team.members]).size : 0;
  };

  async function move(agent: string, name: string, from: string, to: string) {
    if (from === to) return;
    moving = agent;
    try {
      await workerMove(agent, to);
      toast.ok(t("workforce.departments.moved", { name, department: lanes.find((l) => l.id === to)?.name ?? to }));
    } catch (e) {
      toast.err(errorText(e));
    }
    // Read again either way: what is shown is what is true.
    await Promise.all([workforce.refresh(), workforce.refreshDetail()]);
    moving = null;
  }
</script>

<div class="overflow-x-auto">
  <TaskBoard
    {lanes}
    {items}
    {moving}
    pickKey="m"
    countLabel={(count) => t("workforce.departments.workers", { count })}
    onopen={(item) => onselect(item.id)}
    onmove={(item, lane) => void move(item.id, item.view.name, item.view.worker.department, lane)}
  >
    {#snippet card(item, dragging, open)}
      {@const v = item.view}
      <button
        type="button"
        class="flex w-full flex-col gap-2.5 rounded-xl border bg-panel p-3 text-left shadow-sm outline-none focus-visible:ring-2 focus-visible:ring-accent-ink {selected === item.id ? 'border-accent-ink' : 'border-line'} {dragging ? 'rotate-1 shadow-lg' : ''}"
        aria-pressed={selected === item.id}
        onclick={open}
      >
        <span class="flex items-center gap-2.5">
          <Avatar emoji={v.avatar.emoji} color={v.avatar.color} image={v.avatar.image} status={v.status} size="sm" />
          <span class="min-w-0">
            <span class="block truncate text-base font-semibold">{v.name}</span>
            <span class="block truncate text-xs text-muted">{v.worker.role}</span>
          </span>
        </span>
        <span class="flex items-center justify-between gap-2">
          {#if v.worker.kind === "team"}
            <Badge tone="accent">{t("workforce.departments.team", { count: members(v) })}</Badge>
          {:else}
            <Badge tone="muted">{levelLabel(v.worker.autonomy)}</Badge>
          {/if}
          <span class="tnum text-xs text-muted">{t("workforce.departments.week", { spend: usd(v.own.week_micros) })}</span>
        </span>
      </button>
    {/snippet}
  </TaskBoard>
</div>
