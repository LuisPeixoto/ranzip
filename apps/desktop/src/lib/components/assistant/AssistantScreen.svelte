<script lang="ts">
  import { untrack } from "svelte";

  import { ago } from "../../format.ts";
  import { t } from "../../i18n/index.ts";
  import { usd } from "../../shell.ts";
  import { assistant } from "../../stores/assistant.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { planLook } from "../../plan.ts";
  import { Badge, Button, Card, ConfirmDelete, Field, Icon, IconButton, Input, KeyValue, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import type { AssistantConversation } from "../../api.ts";
  import AssistantChat from "./AssistantChat.svelte";

  // The plan the side panel talks about: the newest one that is not over, else the newest.
  const current = $derived([...assistant.views].reverse().find((v) => ["proposed", "approved", "applying", "waiting"].includes(v.plan.status)) ?? assistant.views.at(-1) ?? null);
  const stepsDone = $derived(current ? current.plan.steps.filter((s) => s.status === "done").length : 0);

  // Naming and deleting: one conversation at a time, or all of them.
  let renaming = $state<AssistantConversation | null>(null);
  let renameOpen = $state(false);
  let newName = $state("");
  let deleting = $state<AssistantConversation | null>(null);
  let deleteOpen = $state(false);
  let deleteAllOpen = $state(false);
  let working = $state(false);
  onOpen(() => renameOpen, () => {
    newName = renaming?.title ?? "";
  });
  const startRename = (c: AssistantConversation) => {
    renaming = c;
    renameOpen = true;
  };
  const startDelete = (c: AssistantConversation) => {
    deleting = c;
    deleteOpen = true;
  };
  async function saveName() {
    if (!renaming) return;
    working = true;
    const done = await assistant.rename(renaming.conversation, newName);
    working = false;
    if (done) {
      renameOpen = false;
      toast.ok(t("assistant.rename.done"));
    }
  }
  async function deleteOne() {
    if (!deleting) return;
    working = true;
    const report = await assistant.remove(deleting.conversation);
    working = false;
    if (report) {
      deleteOpen = false;
      toast.ok(t("assistant.delete.done"));
    }
  }
  async function deleteAll() {
    working = true;
    const { deleted, kept } = await assistant.removeAll();
    working = false;
    deleteAllOpen = false;
    toast.ok(t("assistant.deleteAll.done", { count: deleted }));
    if (kept > 0) toast.err(t("assistant.deleteAll.kept", { count: kept }));
  }

  // The conversation is kept fresh while this screen is shown.
  $effect(() => assistant.acquire());
  // A link or a start view may ask for a conversation while the screen is already showing, so this follows the request.
  $effect(() => {
    const wanted = store.assistantConversation;
    if (!wanted) return;
    untrack(() => {
      store.assistantConversation = null;
      void assistant.init().then(() => assistant.select(wanted));
    });
  });
</script>

<div class="@container flex h-full min-h-0">
  <aside class="flex w-64 shrink-0 flex-col border-r border-line bg-panel-2" aria-label={t("assistant.conversations")}>
    <header class="flex items-center justify-between gap-2 border-b border-line-soft px-4 py-3">
      <h2 class="text-base font-semibold">{t("assistant.conversations")}</h2>
      <button type="button" class="grid size-7 place-items-center rounded-lg text-muted transition hover:bg-hover hover:text-fg" aria-label={t("assistant.newConversation")} onclick={() => void assistant.select(null)}>
        <Icon name="plus" size={15} />
      </button>
    </header>
    <ul class="min-h-0 flex-1 overflow-y-auto">
      {#each assistant.conversations as c (c.conversation)}
        <li class="group relative border-b border-line-soft transition hover:bg-hover {assistant.active === c.conversation ? 'bg-select' : ''}">
          <button type="button" class="w-full px-4 py-2.5 pr-16 text-left" aria-current={assistant.active === c.conversation ? "true" : undefined} onclick={() => void assistant.select(c.conversation)}>
            <span class="block truncate text-base font-medium" title={c.title}>{c.title}</span>
            <span class="mt-0.5 flex items-center gap-1.5 text-xs text-muted">
              {#if c.going}<Badge tone="info" live>{t("common.working")}</Badge>{/if}
              <span>{ago(c.last_at)}</span>
            </span>
          </button>
          <span class="absolute top-1.5 right-1.5 flex opacity-0 transition group-focus-within:opacity-100 group-hover:opacity-100">
            <IconButton size="sm" icon="edit" label={t("assistant.renameAria", { title: c.title })} onclick={() => startRename(c)} />
            <IconButton size="sm" icon="trash" label={t("assistant.deleteAria", { title: c.title })} onclick={() => startDelete(c)} />
          </span>
        </li>
      {:else}
        {#if !assistant.loading}<li class="px-4 py-6 text-sm text-muted">{t("assistant.noConversations")}</li>{/if}
      {/each}
    </ul>
    {#if assistant.conversations.length > 0}
      <footer class="border-t border-line-soft p-2.5">
        <Button size="sm" variant="ghost" icon="trash" class="w-full" onclick={() => (deleteAllOpen = true)}>{t("assistant.deleteAll")}</Button>
      </footer>
    {/if}
  </aside>

  <section class="flex min-w-0 flex-1 flex-col">
    <header class="flex items-center gap-3 border-b border-line-soft px-6 py-3">
      <span class="grid size-9 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent-ink"><Icon name="sparkles" size={16} /></span>
      <div class="min-w-0 flex-1">
        <h1 class="text-md font-semibold">{t("assistant.name")}</h1>
        <p class="truncate text-xs text-muted">{t("assistant.subtitle")}</p>
      </div>
      <Button size="sm" variant="ghost" icon="plus" onclick={() => void assistant.select(null)}>{t("assistant.newConversation")}</Button>
    </header>

    <div class="min-h-0 flex-1"><AssistantChat where={null} /></div>
  </section>

  <aside class="hidden w-72 shrink-0 space-y-4 overflow-y-auto border-l border-line bg-panel-2 p-4 @min-[1000px]:block" aria-label={t("assistant.thisConversation")}>
    <Card title={t("assistant.thisConversation")} icon="message">
      <p class="mb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("assistant.progress")}</p>
      {#if current}
        {@const look = planLook(current.plan.status)}
        <p class="flex items-center gap-2 text-sm"><Badge tone={look.tone} live={look.live}>{look.text}</Badge><span class="text-muted tabular-nums">{t("assistant.stepsDone", { done: stepsDone, total: current.plan.steps.length })}</span></p>
      {:else}
        <p class="text-sm text-muted">{t("assistant.noPlanYet")}</p>
      {/if}
      <p class="mt-4 mb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("assistant.waitingForYou")}</p>
      <p class="text-sm text-muted">{assistant.waiting.length > 0 ? t("assistant.plansWait", { count: assistant.waiting.length }) : t("assistant.nothingWaits")}</p>
      <p class="mt-4 mb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("assistant.details")}</p>
      <KeyValue
        items={[
          { key: t("assistant.key.model"), value: assistant.model === "default" ? t("pickers.model.default") : (assistant.model ?? "–") },
          { key: t("assistant.key.spent"), value: usd(assistant.spent), mono: true },
          { key: t("assistant.key.reads"), value: assistant.reads, mono: true },
        ]}
      />
    </Card>
  </aside>
</div>

<Modal bind:open={renameOpen} title={t("assistant.rename.title")} icon="edit" size="sm">
  <Field label={t("assistant.rename.name")} hint={t("assistant.rename.hint")}>
    {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} maxlength={80} bind:value={newName} onkeydown={(e) => e.key === "Enter" && void saveName()} />{/snippet}
  </Field>
  {#snippet footer()}
    <Button onclick={() => (renameOpen = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" disabled={working} onclick={() => void saveName()}>{t("common.save")}</Button>
  {/snippet}
</Modal>

<ConfirmDelete
  bind:open={deleteOpen}
  title={t("assistant.delete.title", { title: deleting?.title ?? "" })}
  confirmLabel={t("assistant.delete.confirm")}
  gone={[t("assistant.delete.gone")]}
  kept={[t("assistant.delete.kept")]}
  warning={deleting?.going ? t("assistant.delete.going") : null}
  busy={working}
  onconfirm={deleteOne}
/>
<ConfirmDelete
  bind:open={deleteAllOpen}
  title={t("assistant.deleteAll.title")}
  confirmLabel={t("assistant.deleteAll.confirm", { count: assistant.conversations.length })}
  gone={[t("assistant.delete.gone")]}
  kept={[t("assistant.delete.kept")]}
  busy={working}
  onconfirm={deleteAll}
/>
