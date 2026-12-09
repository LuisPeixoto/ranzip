<script lang="ts">
  import { fmt, t } from "../i18n/index.ts";
  import { onMount } from "svelte";

  import { type OrgNode, ZOOM_MAX, ZOOM_MIN, fitScale, layoutChart, zoomStep } from "../workforce.ts";
  import Avatar from "./Avatar.svelte";
  import IconButton from "./IconButton.svelte";
  import WorkerCard from "./WorkerCard.svelte";
  import { cn } from "./cn.ts";

  /**
   * The workforce as an organisation: you at the top, then who answers to you and who answers to them, as cards joined by elbow
   * connectors, and everyone below as small chips. A person's card is dashed with a round avatar. The chart takes the room it is given:
   * it shrinks to fit, grows a little when it is small, and can be zoomed by hand (design system: OrgChart).
   */
  let { nodes, selected = null, onselect, class: klass = "" }: { nodes: OrgNode[]; selected?: string | null; onselect?: (id: string) => void; class?: string } = $props();

  const chart = $derived(layoutChart(nodes.map((n) => ({ id: n.id, parent: n.parent }))));
  const byId = $derived(new Map(nodes.map((n) => [n.id, n])));
  /** The height the zoom bar takes at the bottom, kept free so it never covers a card. */
  const BAR = 44;
  let room = $state(0);
  let roomHeight = $state(0);
  let box: HTMLElement | undefined = $state();
  /** The scale a person chose, or none while the chart fits itself. */
  let zoomed = $state<number | null>(null);
  const fit = $derived(fitScale(chart.width, room, chart.height, roomHeight));
  const scale = $derived(zoomed ?? fit);
  // The least height the chart needs at its width. It does not follow the zoom, or measuring the room would chase itself.
  const least = $derived(chart.height * Math.min(1, fitScale(chart.width, room)));

  onMount(() => {
    if (!box) return;
    const observer = new ResizeObserver(([entry]) => {
      room = entry.contentRect.width - 8;
      roomHeight = entry.contentRect.height - BAR;
    });
    observer.observe(box);
    return () => observer.disconnect();
  });
</script>

<div bind:this={box} class={cn("relative flex-1", klass)} style:min-height="{least + BAR}px">
  <div class="absolute inset-x-0 top-0 bottom-11 overflow-auto" role="group" aria-label={t("ui.orgChart.organisationChart")}>
  <div class="relative mx-auto" style:width="{chart.width * scale}px" style:height="{chart.height * scale}px">
    <div class="absolute top-0 left-0 origin-top-left" style:width="{chart.width}px" style:height="{chart.height}px" style:transform="scale({scale})">
      <svg class="absolute inset-0" width={chart.width} height={chart.height} fill="none" stroke="var(--line-strong)" stroke-width="1.5" aria-hidden="true">
        {#each chart.paths as d (d)}<path {d} />{/each}
      </svg>
      {#each chart.nodes as placed (placed.id)}
        {@const n = byId.get(placed.id)}
        {#if n}
          <div class="absolute" style:left="{placed.x}px" style:top="{placed.y}px" style:width="{placed.w}px" style:height="{placed.h}px">
            {#if placed.chip}
              <button
                type="button"
                aria-pressed={selected === n.id}
                aria-label={n.label}
                onclick={() => onselect?.(n.id)}
                class={cn(
                  "flex size-full items-center gap-1.5 rounded-full border border-line bg-panel px-2 text-left text-xs font-medium shadow-1 outline-none hover:border-line-strong focus-visible:ring-2 focus-visible:ring-accent-ink/60",
                  selected === n.id && "border-accent-ink ring-2 ring-accent-ink/30",
                )}
              >
                <Avatar emoji={n.emoji} color={n.color} image={n.image} status={n.status} size="xs" class="size-4.5 rounded-md" />
                <span class="truncate">{n.name}</span>
              </button>
            {:else}
              <WorkerCard
                name={n.name}
                role={n.role}
                emoji={n.emoji}
                image={n.image}
                color={n.color}
                status={n.status}
                human={n.human}
                rank={n.rank}
                figures={n.figures}
                selected={selected === n.id}
                label={n.label}
                onclick={() => onselect?.(n.id)}
              />
            {/if}
          </div>
        {/if}
      {/each}
    </div>
  </div>
  </div>
  <div class="absolute right-0 bottom-0 flex items-center gap-1 rounded-lg border border-line bg-panel p-1 shadow-1" role="group" aria-label={t("ui.orgChart.chartZoom")}>
    <IconButton size="sm" icon="zoom-out" label={t("ui.orgChart.zoomOut")} disabled={scale <= ZOOM_MIN} onclick={() => (zoomed = zoomStep(scale, -1))} />
    <span class="tnum min-w-10 text-center text-xs text-muted" aria-live="polite">{fmt.percent(scale)}</span>
    <IconButton size="sm" icon="plus" label={t("ui.orgChart.zoomIn")} disabled={scale >= ZOOM_MAX} onclick={() => (zoomed = zoomStep(scale, 1))} />
    <IconButton size="sm" icon="maximize" label={t("ui.orgChart.fitToWindow")} disabled={zoomed === null} onclick={() => (zoomed = null)} />
  </div>
</div>
