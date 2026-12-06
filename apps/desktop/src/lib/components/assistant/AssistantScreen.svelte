<script lang="ts">
  import { onDestroy, onMount, tick, untrack } from "svelte";

  import { errorText, openExternal } from "../../api.ts";
  import { ago } from "../../format.ts";
  import { said, t } from "../../i18n/index.ts";
  import { usd } from "../../shell.ts";
  import { assistant } from "../../stores/assistant.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { planLook } from "../../plan.ts";
  import { Badge, Button, Callout, Card, ChatBubble, Chip, Composer, EmptyState, Icon, KeyValue, Markdown, PlanCard, ReasoningBlock, ToolCallCard } from "../../ui/index.ts";
  import type { ToolStatus } from "../../ui/ToolCallCard.svelte";

  let draft = $state("");
  let scroller: HTMLDivElement | undefined = $state();
  let stick = true;
  let openReads = $state<Record<string, boolean>>({});

  const items = $derived(assistant.items);
  const problem = $derived(assistant.readiness?.problem ?? null);
  // The plan the side panel talks about: the newest one that is not over, else the newest.
  const current = $derived([...assistant.views].reverse().find((v) => ["proposed", "approved", "applying", "waiting"].includes(v.plan.status)) ?? assistant.views.at(-1) ?? null);
  const stepsDone = $derived(current ? current.plan.steps.filter((s) => s.status === "done").length : 0);
  const TRY = [t("assistant.try.waiting"), t("assistant.try.failed"), t("assistant.try.tasks"), t("assistant.try.team")];

  onMount(async () => {
    await assistant.init();
    assistant.attach();
  });
  // A link or a start view may ask for a conversation while the screen is already showing, so this follows the request.
  $effect(() => {
    const wanted = store.assistantConversation;
    if (!wanted) return;
    untrack(() => {
      store.assistantConversation = null;
      void assistant.init().then(() => assistant.select(wanted));
    });
  });
  onDestroy(() => {
    stick = false;
    assistant.detach();
  });
  // Another conversation starts at its latest message, wherever the last one was scrolled to.
  $effect(() => {
    void assistant.active;
    stick = true;
  });

  async function send(text: string) {
    stick = true;
    // The box was emptied when it sent. A question that was not sent comes back, unless the person already wrote something else.
    if (!(await assistant.send(text, null)) && draft.trim() === "") draft = text;
  }

  $effect(() => {
    void items.length;
    void assistant.live?.text;
    if (stick) void tick().then(() => scroller?.scrollTo({ top: scroller.scrollHeight }));
  });

  function onscroll() {
    if (!scroller) return;
    stick = scroller.scrollHeight - scroller.scrollTop - scroller.clientHeight < 80;
  }

  const toolStatus = (status: string): ToolStatus => status as ToolStatus;
  const open = (href: string) => void openExternal(href).catch((error) => toast.err(errorText(error)));
  const planOf = (id: string) => assistant.views.find((v) => v.plan.id === id);
  const where = (place: string) => {
    if (place === "providers") store.showProviders();
    else if (place === "integrations") store.showIntegrations();
    else store.showSettings();
  };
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
        <li>
          <button
            type="button"
            class="w-full border-b border-line-soft px-4 py-2.5 text-left transition hover:bg-hover {assistant.active === c.conversation ? 'bg-select' : ''}"
            aria-current={assistant.active === c.conversation ? "true" : undefined}
            onclick={() => void assistant.select(c.conversation)}
          >
            <span class="block truncate text-base font-medium" title={c.title}>{c.title}</span>
            <span class="mt-0.5 flex items-center gap-1.5 text-xs text-muted">
              {#if c.going}<Badge tone="info" live>{t("common.working")}</Badge>{/if}
              <span>{ago(c.last_at)}</span>
            </span>
          </button>
        </li>
      {:else}
        {#if !assistant.loading}<li class="px-4 py-6 text-sm text-muted">{t("assistant.noConversations")}</li>{/if}
      {/each}
    </ul>
  </aside>

  <section class="flex min-w-0 flex-1 flex-col">
    <header class="flex items-center gap-3 border-b border-line-soft px-6 py-3">
      <span class="grid size-9 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent"><Icon name="sparkles" size={16} /></span>
      <div class="min-w-0 flex-1">
        <h1 class="text-md font-semibold">{t("assistant.name")}</h1>
        <p class="truncate text-xs text-muted">{t("assistant.subtitle")}</p>
      </div>
      <Button size="sm" variant="ghost" icon="plus" onclick={() => void assistant.select(null)}>{t("assistant.newConversation")}</Button>
    </header>

    <div bind:this={scroller} {onscroll} class="min-h-0 flex-1 overflow-y-auto" role="log" aria-label={t("assistant.thread")}>
      <div class="mx-auto flex max-w-3xl flex-col gap-5 px-6 py-6">
        {#if assistant.loading}
          <p class="py-16 text-center text-sm text-muted">{t("common.loading")}</p>
        {:else if items.length === 0}
          <div class="py-10">
            <EmptyState icon="sparkles" title={t("assistant.emptyTitle")} text={t("assistant.emptyText")}>
              {#snippet actions()}
                <div class="flex flex-wrap justify-center gap-2" aria-label={t("assistant.thingsToTry")}>
                  {#each TRY as sentence (sentence)}<Chip onclick={() => (draft = sentence)}>{sentence}</Chip>{/each}
                </div>
              {/snippet}
            </EmptyState>
          </div>
        {/if}

        {#each items as item (item.id)}
          {#if item.kind === "user"}
            <ChatBubble role="user" time={ago(item.at)}><p class="selectable break-words whitespace-pre-wrap">{item.text}</p></ChatBubble>
          {:else if item.kind === "answer"}
            <ChatBubble role="assistant" name={t("assistant.name")} time={item.streaming ? t("assistant.writing") : ago(item.at)} streaming={item.streaming}>
              {#snippet avatar()}<span class="grid size-8 place-items-center rounded-xl bg-accent-soft text-accent"><Icon name="sparkles" size={15} /></span>{/snippet}
              {#if item.reasoning}<ReasoningBlock class="mb-2" text={item.reasoning} live={item.streaming && !item.text} />{/if}
              {#if item.text}<Markdown text={item.text} onlink={open} />{:else}<span class="text-muted">{t("assistant.thinking")}</span>{/if}
            </ChatBubble>
          {:else if item.kind === "reads"}
            <div class="pl-11">
              <div class="rounded-xl border border-line bg-panel shadow-1">
                <button
                  type="button"
                  class="flex w-full items-center gap-2 px-3.5 py-2 text-left text-sm"
                  aria-expanded={openReads[item.id] === true}
                  onclick={() => (openReads[item.id] = openReads[item.id] !== true)}
                >
                  <Icon name="search" size={14} class="text-muted" />
                  <span class="font-medium">{t("assistant.looked")}</span>
                  <span class="flex-1"></span>
                  <span class="text-xs text-muted tabular-nums">{t("assistant.readCount", { count: item.calls.length })}</span>
                  <Icon name={openReads[item.id] ? "chevron-down" : "chevron-right"} size={13} class="text-faint" />
                </button>
                {#if openReads[item.id]}
                  <div class="space-y-1.5 border-t border-line-soft p-2.5">
                    {#each item.calls as call (call.call_id)}
                      <ToolCallCard tool={call.tool} status={toolStatus(call.status)} args={call.arguments} error={call.error} />
                    {/each}
                  </div>
                {/if}
              </div>
            </div>
          {:else if item.kind === "plans"}
            <div class="space-y-4 pl-11">
              {#each item.plans as id (id)}
                {@const view = planOf(id)}
                {#if view}
                  <PlanCard
                    {view}
                    busy={assistant.answering !== null}
                    onapprove={(hash) => void assistant.decide(id, hash, true)}
                    onreject={(hash) => void assistant.decide(id, hash, false)}
                    onstop={() => void assistant.stopPlan(id)}
                    onstepapprove={(step, hash) => void assistant.decideStep(id, step, hash, true)}
                    onsteprefuse={(step, hash) => void assistant.decideStep(id, step, hash, false)}
                    onopen={where}
                  />
                {/if}
              {/each}
            </div>
          {:else if item.kind === "problem"}
            <div class="pl-11"><div class="rounded-xl border px-3.5 py-2.5 text-sm {item.tone === 'err' ? 'border-err/35 bg-err/8 text-err' : 'border-line bg-panel-2 text-muted'}" role={item.tone === "err" ? "alert" : undefined}><strong class="font-semibold">{item.title}.</strong> {said(item.text)}</div></div>
          {:else}
            <p class="pl-11 text-sm text-muted"><Badge tone="warn" dot>{t("agents.agentChat.waiting")}</Badge> <span class="ml-1.5">{item.text}</span></p>
          {/if}
        {/each}
      </div>
    </div>

    <div class="shrink-0 border-t border-line-soft bg-bg/70 px-6 pt-3 pb-4 backdrop-blur">
      <div class="mx-auto max-w-3xl">
        {#if problem && !assistant.loading}
          <Callout tone="warn" title={t("assistant.noModelTitle")}>
            <p>{said(problem)}</p>
            {#snippet actions()}<Button size="sm" variant="primary" onclick={() => store.showProviders()}>{t("assistant.openProviders")}</Button>{/snippet}
          </Callout>
        {:else}
          <Composer
            bind:value={draft}
            onsend={send}
            onstop={assistant.working ? () => void assistant.stopAnswer() : undefined}
            busy={assistant.sending || !assistant.ready}
            placeholder={assistant.ready ? t("assistant.placeholder") : t("assistant.waitingForThisAnswer")}
            label={t("assistant.message")}
          >
            {#snippet tools()}
              {#if assistant.model}<Badge tone="muted">{assistant.model}</Badge>{/if}
            {/snippet}
          </Composer>
        {/if}
      </div>
    </div>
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
          { key: t("assistant.key.model"), value: assistant.model ?? "–", mono: true },
          { key: t("assistant.key.spent"), value: usd(assistant.spent), mono: true },
          { key: t("assistant.key.reads"), value: assistant.reads, mono: true },
        ]}
      />
    </Card>
  </aside>
</div>
