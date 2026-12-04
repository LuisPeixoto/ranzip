<script lang="ts">
  import { untrack } from "svelte";
  import { t, said } from "../../i18n/index.ts";
  import { memoryKind } from "../../words.ts";
  import { type AgentDetail, type MemoryRow, addMemory, errorText, listMemory, undoLearned, updateMemory } from "../../api.ts";
  import { ago, shortId } from "../../format.ts";
  import ForgetMemories from "../ForgetMemories.svelte";
  import LearnedWaiting from "../LearnedWaiting.svelte";
  import MemoryGraphView from "../MemoryGraphView.svelte";
  import ForgetSince from "./ForgetSince.svelte";
  import LearningCard from "./LearningCard.svelte";
  import { learning } from "../../stores/learning.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Badge, Button, Callout, Card, EmptyState, Field, IconButton, Input, Modal, Segmented, Textarea } from "../../ui/index.ts";

  let { detail }: { detail: AgentDetail } = $props();
  const scope = $derived(`agent:${detail.agent.id}`);

  let rows = $state<MemoryRow[]>([]);
  let shape = $state("list");
  let content = $state("");
  let kind = $state<"fact" | "preference">("fact");
  let saving = $state(false);
  let error = $state<string | null>(null);
  const own = $derived(rows.filter((r) => r.scope === scope && r.status === "active"));
  const waiting = $derived(learning.waiting.filter((w) => w.scope === scope));
  /** Counts the changes to what is remembered, so that the numbers are read again. */
  let version = $state(0);

  async function load() {
    try {
      rows = await listMemory(false);
      version += 1;
      error = null;
    } catch (e) {
      error = errorText(e);
    }
  }
  // Also when something is kept or refused, here or in the Inbox, and when a run teaches something that waits.
  $effect(() => {
    void scope;
    void learning.waiting.length;
    untrack(() => void load());
  });

  async function add() {
    saving = true;
    try {
      toast.ok(await addMemory({ content: content.trim(), kind, scope }));
      content = "";
      await load();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      saving = false;
    }
  }

  let doomed = $state<MemoryRow[]>([]);
  let forgetting = $state(false);
  let forgettingSince = $state(false);

  async function undo(m: MemoryRow) {
    try {
      await undoLearned(m.id);
      toast.ok(t("learning.item.undone"));
      await load();
    } catch (e) {
      toast.err(errorText(e));
    }
  }

  let editing = $state<MemoryRow | null>(null);
  let editOpen = $state(false);
  let edited = $state("");
  let editError = $state<string | null>(null);

  function edit(m: MemoryRow) {
    [editing, edited, editError, editOpen] = [m, m.content, null, true];
  }

  async function saveEdit() {
    if (!editing) return;
    try {
      await updateMemory({ id: editing.id, content: edited.trim() });
      editOpen = false;
      await load();
    } catch (e) {
      editError = errorText(e);
    }
  }
</script>

<div class="h-full overflow-y-auto">
  <div class="mx-auto flex flex-col gap-5 p-8 {shape === 'graph' ? 'max-w-6xl' : 'max-w-3xl'}">
    {#if shape === "graph"}
      <Button size="sm" variant="ghost" icon="chevron-left" class="self-start" onclick={() => (shape = "list")}>{t("memory.graph.back")}</Button>
      <MemoryGraphView agent={detail.agent.id} />
    {:else}
    <Button size="sm" icon="layers" class="self-end" onclick={() => (shape = "graph")}>{t("memory.graph.open")}</Button>
    {#if error}<Callout tone="err" title={t("agents.agentMemory.memoryCouldNotBe")}>{error}</Callout>{/if}
    {#if !detail.version.spec.agent_memory}
      <Callout tone="warn" title={t("agents.agentMemory.thisAgentHasNo")}>{t("agents.agentMemory.itDoesNotSee")}</Callout>
    {/if}
    <Callout tone="muted" title={t("agents.agentMemory.onlySeesThese", { name: detail.version.spec.name })} icon="lock">
      {t("agents.agentMemory.factsHereAreVisible")}
    </Callout>

    <LearningCard {detail} {version} />

    <LearnedWaiting items={waiting} title={t("learning.waiting.title")} />

    <Card title={t("agents.agentMemory.addAFact")} icon="plus">
      <form class="space-y-3" onsubmit={(e) => { e.preventDefault(); void add(); }}>
        <Field label={t("agents.agentMemory.whatShouldItRemember")}>{#snippet children(f)}<Input id={f.id} bind:value={content} maxlength={2000} placeholder={t("agents.agentMemory.alwaysGiveAmountsWith")} />{/snippet}</Field>
        <div class="flex items-center gap-3">
          <Segmented label={t("common.kind")} bind:value={kind} options={[{ value: "fact", label: t("agents.agentMemory.fact") }, { value: "preference", label: t("agents.agentMemory.preference") }]} />
          <span class="flex-1"></span>
          <Button type="submit" variant="primary" icon="check" loading={saving} disabled={!content.trim()}>{t("agents.agentMemory.remember")}</Button>
        </div>
      </form>
    </Card>

    <section aria-labelledby="own-title">
      <div class="mb-3 flex items-center gap-2">
        <h2 id="own-title" class="flex-1 text-lg font-semibold">{t("agents.agentMemory.whatItRemembers")} <span class="text-sm font-normal text-faint">{own.length}</span></h2>
        {#if waiting.length > 0 || own.some((m) => m.learned)}<Button size="sm" variant="ghost" icon="trash" onclick={() => (forgettingSince = true)}>{t("learning.since.button")}</Button>{/if}
      </div>
      {#if own.length === 0}
        <EmptyState icon="book" title={t("agents.agentMemory.nothingYet")} text={t("agents.agentMemory.factsThatOnlyThis")} />
      {:else}
        <ul class="space-y-2">
          {#each own as m (m.id)}
            <li class="raised flex items-start gap-3 rounded-xl border border-line bg-panel px-3.5 py-3">
              <div class="min-w-0 flex-1">
                <p class="selectable text-base break-words">{m.content}</p>
                <p class="mt-1 flex flex-wrap items-center gap-x-2 gap-y-1 text-xs text-faint">
                  {#if m.learned}<Badge tone="accent">{t("learning.item.badge")}</Badge>{/if}
                  <Badge tone="muted">{memoryKind(m.kind)}</Badge>
                  {#if !m.learned}<span>{t("agents.agentMemory.addedBy", { by: said(m.by) })}</span> <span aria-hidden="true">·</span>
                  {:else if m.approved}<span>{t("learning.item.approved")}</span> <span aria-hidden="true">·</span>
                  {:else if m.quote}<span class="min-w-0 break-words">{t("learning.item.words", { quote: m.quote })}</span> <span aria-hidden="true">·</span>{/if}
                  <time>{ago(m.created_at, store.now)}</time>
                  {#if m.use_count}<span aria-hidden="true">·</span> <span>{t("agents.agentMemory.used", { count: m.use_count })}</span>{/if}
                  {#if m.proposed_in}<span aria-hidden="true">·</span> <button type="button" class="mono underline decoration-line-strong underline-offset-2 hover:text-fg" aria-label={t("learning.item.run")} onclick={() => void store.select(m.proposed_in as string)}>{shortId(m.proposed_in)}</button>{/if}
                </p>
              </div>
              {#if m.learned}<IconButton icon="undo" label={t("learning.item.undo")} onclick={() => void undo(m)} />{/if}
              <IconButton icon="edit" label={t("learning.item.edit")} onclick={() => edit(m)} />
              <IconButton icon="trash" label={t("agents.agentMemory.forgetThis")} onclick={() => { doomed = [m]; forgetting = true; }} />
            </li>
          {/each}
        </ul>
      {/if}
    </section>
    {/if}
  </div>
</div>

<ForgetMemories bind:open={forgetting} items={doomed} ondone={load} />
<ForgetSince bind:open={forgettingSince} agent={detail.agent.id} ondone={load} />

<Modal bind:open={editOpen} title={t("learning.edit.title")} icon="edit">
  <div class="space-y-3">
    <Field label={t("learning.edit.text")}>{#snippet children(f)}<Textarea id={f.id} rows={3} bind:value={edited} maxlength={500} />{/snippet}</Field>
    {#if editError}<Callout tone="err">{editError}</Callout>{/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (editOpen = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon="check" disabled={!edited.trim() || edited.trim() === editing?.content} onclick={() => void saveEdit()}>{t("common.save")}</Button>
  {/snippet}
</Modal>
