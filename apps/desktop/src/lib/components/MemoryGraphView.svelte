<script lang="ts">
  import { untrack } from "svelte";

  import { type GraphEdge, type GraphNode, type MemoryGraphData, type MemoryRow, errorText, listMemory, memoryGraph, undoLearned, updateMemory } from "../api.ts";
  import { ago, shorten } from "../format.ts";
  import { type Filters, firstDay, firstFilters, matches, shown, weekOf } from "../graph.ts";
  import { t } from "../i18n/index.ts";
  import { learning } from "../stores/learning.svelte.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import { Badge, Button, Callout, Card, Chip, EmptyState, Field, IconButton, Input, MemoryGraph, Modal, Segmented, Skeleton, Textarea } from "../ui/index.ts";
  import ForgetMemories from "./ForgetMemories.svelte";

  /** How memories hang together, for everyone or for one agent, with the memory picked beside it and its growth over time below. */
  let { agent = null }: { agent?: string | null } = $props();

  let data = $state.raw<MemoryGraphData | null>(null);
  let rows = $state.raw<MemoryRow[]>([]);
  let error = $state<string | null>(null);
  let read = $state(0);
  let filters = $state<Filters>(firstFilters());
  let query = $state("");
  let how = $state("graph");
  let selected = $state<string | null>(null);
  /** The moment shown; `null` is now. */
  let moment = $state<number | null>(null);
  let canvas = $state<ReturnType<typeof MemoryGraph>>();

  async function load() {
    try {
      const [graph, all] = await Promise.all([memoryGraph(agent), listMemory(true)]);
      [data, rows, error] = [graph, all, null];
      read = Date.now();
    } catch (e) {
      error = errorText(e);
    }
  }
  // Also when something is kept or refused, here or elsewhere, and when a run teaches something.
  $effect(() => {
    void [agent, learning.waiting.length];
    untrack(() => void load());
  });

  const kindName = (kind: string) =>
    kind === "preference" ? t("memory.graph.kind.preference") : kind === "learning" ? t("memory.graph.kind.learning") : t("memory.graph.kind.fact");

  /** The graph with the names the screen gives to what has none of its own. */
  const graph = $derived.by<MemoryGraphData | null>(() => {
    if (!data) return null;
    const named = (node: GraphNode): GraphNode => {
      if (node.id === "g") return { ...node, label: t("memory.everywhere") };
      if (node.kind === "subject" && node.id === `s:${node.owner}::${node.label}`) return { ...node, label: kindName(node.label) };
      return node;
    };
    return { ...data, nodes: data.nodes.map(named) };
  });
  const view = $derived(graph ? shown(graph, filters, moment) : { nodes: [], edges: [] });
  const found = $derived(matches(view.nodes, query));
  const byId = $derived(new Map(view.nodes.map((n) => [n.id, n])));
  const node = $derived(selected ? (byId.get(selected) ?? null) : null);
  const row = $derived(node?.memory ? (rows.find((r) => r.id === node.id) ?? null) : null);

  const first = $derived(graph ? firstDay(graph, read) : 0);
  const span = $derived(read - first);
  /** The timeline's positions, from the first day (0) to now. */
  const STEPS = 500;
  const position = $derived(moment === null ? STEPS : Math.round(((moment - first) / Math.max(1, span)) * STEPS));
  const date = (ms: number) => new Date(ms).toISOString().slice(0, span < 2 * 86_400_000 ? 16 : 10).replace("T", " ");
  const week = $derived(graph ? weekOf(graph.weeks, moment ?? read) : null);

  const kindOf = (n: GraphNode) => {
    if (n.memory) return kindName(n.memory.kind);
    if (n.kind === "agent") return t("memory.graph.kind.agent");
    if (n.kind === "scope") return t("memory.graph.kind.owner");
    return n.kind === "subject" ? t("memory.graph.kind.subject") : t("memory.graph.kind.conversation");
  };
  const describe = (n: GraphNode) => t("memory.graph.said", { kind: kindOf(n), label: n.label });

  function relation(edge: GraphEdge, from: boolean): string {
    switch (edge.kind) {
      case "replaced":
        // While the newer one waits, nothing has been replaced yet.
        if (byId.get(edge.from)?.memory?.status === "waiting") return from ? t("memory.graph.link.wouldReplace") : t("memory.graph.link.wouldBeReplaced");
        return from ? t("memory.graph.link.older") : t("memory.graph.link.newer");
      case "learned_in":
        return from ? t("memory.graph.link.learnedIn") : t("memory.graph.link.learnedHere");
      case "about":
        return from ? t("memory.graph.link.subject") : t("memory.graph.link.aboutIt");
      case "holds":
        return from ? t("memory.graph.link.held") : t("memory.graph.link.holder");
      case "related":
        return t("memory.graph.link.related");
      default:
        return t("memory.graph.link.similar");
    }
  }
  const linked = $derived(
    node
      ? view.edges
          .filter((e) => e.from === node.id || e.to === node.id)
          .map((e) => ({ other: byId.get(e.from === node.id ? e.to : e.from), how: relation(e, e.from === node.id) }))
          .filter((l): l is { other: GraphNode; how: string } => !!l.other)
          .slice(0, 40)
      : [],
  );

  const owners = $derived(view.nodes.filter((n) => n.kind === "agent" || n.kind === "scope"));
  const heldBy = (owner: string) => view.nodes.filter((n) => n.owner === owner && (n.memory || (graph?.grouped && n.kind === "subject")) && (!found || found.has(n.id)));

  const chips: { key: keyof Filters; label: () => string }[] = [
    { key: "fact", label: () => t("memory.graph.facts") },
    { key: "preference", label: () => t("memory.graph.preferences") },
    { key: "learning", label: () => t("memory.graph.learnings") },
    { key: "waiting", label: () => t("memory.graph.waiting") },
    { key: "replaced", label: () => t("memory.graph.replaced") },
  ];

  let editing = $state(false);
  let edited = $state("");
  let editError = $state<string | null>(null);
  let forgetting = $state(false);
  let doomed = $state.raw<MemoryRow[]>([]);

  async function saveEdit() {
    if (!row) return;
    try {
      await updateMemory({ id: row.id, content: edited.trim() });
      editing = false;
      // A changed memory is a new one that replaces the old, so the choice would point at what is hidden.
      selected = null;
      await load();
    } catch (e) {
      editError = errorText(e);
    }
  }

  async function undo(id: string) {
    try {
      await undoLearned(id);
      toast.ok(t("learning.item.undone"));
      selected = null;
      await load();
    } catch (e) {
      toast.err(errorText(e));
    }
  }

  async function forgotten() {
    selected = null;
    await load();
  }
</script>

<div class="flex flex-col gap-3.5">
  {#if error}<Callout tone="err" title={t("memory.graph.couldNot")}>{error}</Callout>{/if}

  {#if !graph}
    {#if !error}<Skeleton class="h-104 w-full rounded-xl" />{/if}
  {:else if graph.memories === 0}
    <EmptyState icon="book" title={t("memory.graph.emptyTitle")} text={t("memory.graph.emptyText")} />
  {:else}
    <div class="flex flex-wrap items-center gap-2.5">
      <Input class="w-64" icon="search" bind:value={query} placeholder={t("memory.graph.search")} aria-label={t("memory.graph.search")} />
      <div class="flex flex-wrap gap-1.5" role="group" aria-label={t("memory.graph.show")}>
        {#each chips as chip (chip.key)}
          <Chip selected={filters[chip.key]} onclick={() => (filters[chip.key] = !filters[chip.key])}>{chip.label()}</Chip>
        {/each}
      </div>
      <span class="flex-1"></span>
      <Segmented class="w-36" label={t("memory.graph.view")} bind:value={how} options={[{ value: "graph", label: t("memory.graph.asGraph") }, { value: "list", label: t("memory.graph.asList") }]} />
      {#if how === "graph"}
        <span class="flex items-center gap-1">
          <IconButton icon="zoom-out" label={t("memory.graph.zoomOut")} onclick={() => canvas?.zoom(0.8)} />
          <IconButton icon="zoom-in" label={t("memory.graph.zoomIn")} onclick={() => canvas?.zoom(1.25)} />
          <Button size="sm" variant="ghost" onclick={() => canvas?.showAll()}>{t("memory.graph.fit")}</Button>
        </span>
      {/if}
    </div>

    {#if graph.grouped}<Callout tone="muted">{t("memory.graph.grouped")}</Callout>{/if}

    <div class="grid gap-3.5 lg:grid-cols-[minmax(0,1fr)_20rem]">
      <div class="raised h-104 overflow-hidden rounded-xl border border-line bg-panel">
        {#if view.nodes.length === 0}
          <div class="grid h-full place-items-center"><EmptyState icon="search" title={t("memory.graph.noneTitle")} text={t("memory.graph.noneText")} /></div>
        {:else if how === "graph"}
          <MemoryGraph bind:this={canvas} bind:selected nodes={view.nodes} edges={view.edges} dim={found} label={t("memory.graph.label")} {describe} class="size-full" />
        {:else}
          <div class="h-full space-y-4 overflow-y-auto p-4">
            {#each owners as owner (owner.id)}
              {@const held = heldBy(owner.id)}
              {#if held.length}
                <section aria-label={owner.label}>
                  <h3 class="mb-1.5 text-base font-semibold">{owner.label}</h3>
                  <ul class="space-y-1">
                    {#each held as item (item.id)}
                      <li>
                        <button type="button" class="flex w-full flex-wrap items-center gap-x-2 gap-y-1 rounded-lg px-2.5 py-1.5 text-left hover:bg-hover aria-pressed:bg-accent-soft" aria-pressed={selected === item.id} onclick={() => (selected = item.id)}>
                          <Badge tone="muted">{kindOf(item)}</Badge>
                          <span class="min-w-0 flex-1 text-sm break-words">{item.label}</span>
                          {#if item.count}<span class="text-xs text-faint">{t("memory.graph.count", { count: item.count })}</span>{/if}
                          {#if item.memory?.status === "waiting"}<Badge tone="warn" dot>{t("learning.waiting.title")}</Badge>{/if}
                          {#if item.memory?.status === "replaced"}<Badge tone="muted">{t("memory.graph.status.replaced")}</Badge>{/if}
                          {#if item.memory?.status === "expired"}<Badge tone="muted">{t("memory.graph.status.expired")}</Badge>{/if}
                        </button>
                      </li>
                    {/each}
                  </ul>
                </section>
              {/if}
            {/each}
          </div>
        {/if}
      </div>

      <Card class="max-h-104 overflow-y-auto" title={node ? kindOf(node) : how === "list" ? t("memory.graph.detailsTitle") : t("memory.graph.legendTitle")} icon="book">
        {#if !node && how === "list"}
          <p class="text-sm text-muted">{t("memory.graph.listHint")}</p>
        {:else if !node}
          <ul class="space-y-2.5 text-sm text-muted">
            <li>{t("memory.graph.legendShapes")}</li>
            <li>{t("memory.graph.legendOthers")}</li>
            <li>{t("memory.graph.legendStates")}</li>
            <li>{t("memory.graph.legendLines")}</li>
            <li>{t("memory.graph.legendKeys")}</li>
          </ul>
        {:else}
          <div class="flex flex-col gap-3">
            <p class="selectable text-base break-words">{node.label}</p>
            {#if node.memory}
              <div class="flex flex-wrap gap-1.5">
                {#if node.memory.learned}<Badge tone="accent">{t("learning.item.badge")}</Badge>{/if}
                {#if node.memory.subject}<Badge tone="muted">{t("memory.graph.about", { subject: node.memory.subject })}</Badge>{/if}
                {#if node.memory.status === "waiting"}<Badge tone="warn" dot>{t("learning.waiting.title")}</Badge>{/if}
                {#if node.memory.status === "replaced"}<Badge tone="muted">{t("memory.graph.status.replaced")}</Badge>{/if}
                {#if node.memory.status === "expired"}<Badge tone="muted">{t("memory.graph.status.expired")}</Badge>{/if}
              </div>
              <p class="text-xs text-faint">
                {#if node.memory.quote}<span class="block break-words">{t("learning.item.words", { quote: node.memory.quote })}</span>{/if}
                {t("memory.graph.meta", { owner: byId.get(node.owner)?.label ?? "", ago: ago(node.at, store.now), count: node.memory.uses })}
              </p>
            {:else if node.count}
              <p class="text-sm text-muted">{t("memory.graph.count", { count: node.count })}</p>
            {/if}
            {#if node.run}
              <Button size="sm" icon="play" class="self-start" onclick={() => void store.select(node.run as string)}>{node.memory ? t("memory.graph.openRun") : t("memory.graph.openLatest")}</Button>
            {/if}
            {#if node.memory && row}
              <div class="flex flex-wrap gap-1.5">
                {#if node.memory.status === "waiting"}
                  <Button size="sm" variant="primary" icon="check" disabled={learning.busy.length > 0} onclick={() => void learning.review([node.id], true)}>{t("learning.waiting.keep")}</Button>
                  <Button size="sm" variant="ghost" icon="x" disabled={learning.busy.length > 0} onclick={() => void learning.review([node.id], false)}>{t("common.refuse")}</Button>
                {:else}
                  {#if row.status === "active"}
                    <Button size="sm" variant="ghost" icon="edit" onclick={() => { [edited, editError, editing] = [row.content, null, true]; }}>{t("learning.item.edit")}</Button>
                    {#if row.learned}<Button size="sm" variant="ghost" icon="undo" onclick={() => void undo(row.id)}>{t("learning.item.undo")}</Button>{/if}
                  {/if}
                  <Button size="sm" variant="danger" icon="trash" onclick={() => { [doomed, forgetting] = [[row], true]; }}>{t("memory.forget")}</Button>
                {/if}
              </div>
            {/if}
            {#if linked.length}
              <div>
                <h3 class="mb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("memory.graph.linkedTo")}</h3>
                <ul class="divide-y divide-line-soft rounded-lg border border-line-soft">
                  {#each linked as link, i (`${link.other.id} ${i}`)}
                    <li>
                      <button type="button" class="block w-full px-2.5 py-1.5 text-left hover:bg-hover" onclick={() => (selected = link.other.id)}>
                        <span class="block text-sm break-words">{shorten(link.other.label, 90)}</span>
                        <span class="block text-xs text-faint">{link.how}</span>
                      </button>
                    </li>
                  {/each}
                </ul>
              </div>
            {/if}
          </div>
        {/if}
      </Card>
    </div>

    {#if span > 120_000}
      <Card>
        <div class="flex flex-wrap items-center gap-x-4 gap-y-2">
          <h3 class="text-base font-semibold">{t("memory.graph.overTime")}</h3>
          <span class="text-xs text-faint tabular-nums">{date(first)}</span>
          <input
            type="range"
            class="min-w-48 flex-1 accent-accent"
            min={0}
            max={STEPS}
            value={position}
            oninput={(e) => { const at = Number(e.currentTarget.value); moment = at >= STEPS ? null : first + Math.round((span * at) / STEPS); }}
            aria-label={t("memory.graph.slider")}
            aria-valuetext={moment === null ? t("memory.graph.now") : date(moment)}
          />
          <span class="text-xs tabular-nums">{moment === null ? t("memory.graph.now") : date(moment)}</span>
          {#if week}<span class="text-xs text-muted tabular-nums">{t("memory.graph.week", { learned: week.learned, reinforced: week.reinforced, corrected: week.corrected })}</span>{/if}
        </div>
      </Card>
    {/if}
  {/if}
</div>

<ForgetMemories bind:open={forgetting} items={doomed} ondone={forgotten} />

<Modal bind:open={editing} title={t("learning.edit.title")} icon="edit">
  <div class="space-y-3">
    <Field label={t("learning.edit.text")}>{#snippet children(f)}<Textarea id={f.id} rows={3} bind:value={edited} maxlength={500} />{/snippet}</Field>
    {#if editError}<Callout tone="err">{editError}</Callout>{/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (editing = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon="check" disabled={!edited.trim() || edited.trim() === row?.content} onclick={() => void saveEdit()}>{t("common.save")}</Button>
  {/snippet}
</Modal>
