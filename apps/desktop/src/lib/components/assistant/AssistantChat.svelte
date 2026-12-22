<script lang="ts">
  import { tick, untrack } from "svelte";

  import { errorText, openExternal } from "../../api.ts";
  import { ago } from "../../format.ts";
  import { said, t } from "../../i18n/index.ts";
  import { assistant, type Where } from "../../stores/assistant.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { AttachedFiles } from "../../stores/attachments.svelte.ts";
  import AttachedList from "../attachments/AttachedList.svelte";
  import HomePick from "../HomePick.svelte";
  import AssistantModelOptions from "./AssistantModelOptions.svelte";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { Badge, Button, Callout, ChatBubble, Chip, Composer, EmptyState, Icon, Markdown, PlanCard, ReasoningBlock, ToolCallCard, WorkCard } from "../../ui/index.ts";
  import type { ToolStatus } from "../../ui/ToolCallCard.svelte";

  /** The conversation itself: what was said, the plans and the box to say more. The Assistant screen and the panel of ⌘J both show it,
   * so there is one conversation wherever the person is. `where` tells the assistant what they are looking at, and nothing more. */
  let { where = null, compact = false }: { where?: Where | null; compact?: boolean } = $props();

  let scroller: HTMLDivElement | undefined = $state();
  let stick = true;
  let openReads = $state<Record<string, boolean>>({});

  const items = $derived(assistant.items);
  const problem = $derived(assistant.readiness?.problem ?? null);
  const chosen = $derived(settingsStore.value?.assistant.model ?? "");
  const connected = $derived((store.models?.models ?? []).some((m) => m.usable));
  $effect(() => {
    untrack(() => {
      void store.refreshProviders();
      if (!settingsStore.value) void settingsStore.load();
    });
  });

  /** Who answers from now on, the same choice Settings has: it is kept. */
  async function answerWith(model: string) {
    try {
      await settingsStore.save((s) => ({ ...s, assistant: { ...s.assistant, model: model || null } }));
      await assistant.checkReady();
    } catch (error) {
      toast.err(errorText(error));
      await settingsStore.load();
    }
  }

  const TRY = [t("assistant.try.waiting"), t("assistant.try.failed"), t("assistant.try.tasks"), t("assistant.try.team")];

  // Files the assistant may read with the next message: a summary of a system to build, a spreadsheet of its data (ADR-0105). Chosen
  // by the person only, and checked again by the program when the message is sent.
  const attached = new AttachedFiles(() => undefined);

  async function send(text: string) {
    stick = true;
    const files = attached.paths;
    // The box was emptied when it sent. A question that was not sent comes back, unless the person already wrote something else; the
    // files stay until it is sent. Only the files that went with it are taken off: one added while it was sending stays.
    if (await assistant.send(text, where, files)) for (const path of files) attached.remove(path);
    else if (assistant.draft.trim() === "") assistant.draft = text;
  }

  // Files chosen for one conversation are not sent with another. A new conversation that gets its id as its first question is sent
  // is the same one.
  let shownConversation: string | null | undefined = undefined;
  $effect(() => {
    const id = assistant.active;
    untrack(() => {
      const named = shownConversation === null && assistant.sending;
      if (shownConversation !== undefined && id !== shownConversation && !named) attached.clear();
    });
    shownConversation = id;
  });

  // Another conversation starts at its latest message, wherever the last one was scrolled to.
  $effect(() => {
    void assistant.active;
    stick = true;
  });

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
  // The work this conversation started: its cards sit under the thread, where the plan that started it was approved.
  const started = $derived(assistant.active ? work.rows.filter((r) => r.conversation === assistant.active) : []);
  const planOf = (id: string) => assistant.views.find((v) => v.plan.id === id);
  // Going somewhere else from the panel leaves the panel, which would otherwise stay over the screen the person was sent to.
  const goTo = (place: string) => {
    store.assistantPanel = false;
    if (place === "providers") store.showProviders();
    else if (place === "integrations") store.showIntegrations();
    else store.showSettings();
  };
</script>

<div class="flex h-full min-h-0 flex-col">
  <div bind:this={scroller} {onscroll} class="min-h-0 flex-1 overflow-y-auto" role="log" aria-label={t("assistant.thread")}>
    <div class="mx-auto flex max-w-3xl flex-col gap-5 {compact ? 'px-4 py-4' : 'px-6 py-6'}">
      {#if assistant.loading}
        <p class="py-16 text-center text-sm text-muted">{t("common.loading")}</p>
      {:else if items.length === 0}
        <div class="py-10">
          <EmptyState icon="sparkles" title={t("assistant.emptyTitle")} text={t("assistant.emptyText")}>
            {#snippet actions()}
              <div class="flex flex-wrap justify-center gap-2" aria-label={t("assistant.thingsToTry")}>
                {#each TRY as sentence (sentence)}<Chip onclick={() => (assistant.draft = sentence)}>{sentence}</Chip>{/each}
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
            {#snippet avatar()}<span class="grid size-8 place-items-center rounded-xl bg-accent-soft text-accent-ink"><Icon name="sparkles" size={15} /></span>{/snippet}
            {#if item.reasoning}<ReasoningBlock class="mb-2" text={item.reasoning} live={item.streaming && !item.text} />{/if}
            {#if item.text}<Markdown text={item.text} onlink={open} />{:else}<span class="text-muted">{t("assistant.thinking")}</span>{/if}
          </ChatBubble>
        {:else if item.kind === "reads"}
          <div class={compact ? "pl-0" : "pl-11"}>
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
          <div class="space-y-4 {compact ? 'pl-0' : 'pl-11'}">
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
                  onopen={goTo}
                />
              {/if}
            {/each}
          </div>
        {:else if item.kind === "problem"}
          <div class={compact ? "pl-0" : "pl-11"}><div class="rounded-xl border px-3.5 py-2.5 text-sm {item.tone === 'err' ? 'border-err/35 bg-err/8 text-err' : 'border-line bg-panel-2 text-muted'}" role={item.tone === "err" ? "alert" : undefined}><strong class="font-semibold">{item.title}.</strong> {said(item.text)}</div></div>
        {:else}
          <p class="text-sm text-muted {compact ? 'pl-0' : 'pl-11'}"><Badge tone="warn" dot>{t("agents.agentChat.waiting")}</Badge> <span class="ml-1.5">{item.text}</span></p>
        {/if}
      {/each}

      {#if started.length > 0}
        <div class="space-y-3 {compact ? 'pl-0' : 'pl-11'}" aria-label={t("assistant.workStarted")}>
          {#each started as row (row.id)}
            <WorkCard {row} busy={work.busy} onopen={() => { store.assistantPanel = false; store.showWork(row.id); }} onpause={() => void work.pause(row.id, t("work.paused"))} oncontinue={() => void work.resume(row.id, t("work.continued"))} />
          {/each}
        </div>
      {/if}
    </div>
  </div>

  <div class="shrink-0 border-t border-line-soft bg-bg/70 pt-3 pb-4 backdrop-blur {compact ? 'px-4' : 'px-6'}">
    <div class="mx-auto max-w-3xl">
      {#if problem && !assistant.loading}
        <Callout tone="warn" class="mb-3" title={connected ? t("assistant.chooseAi") : t("assistant.connectFirst")}>
          <p>{chosen ? said(problem) : connected ? t("assistant.chooseAiHint") : t("assistant.connectFirstHint")}</p>
          {#snippet actions()}
            {#if !connected}<Button size="sm" variant="primary" onclick={() => goTo("providers")}>{t("home.setup.connect")}</Button>{/if}
          {/snippet}
        </Callout>
      {/if}
        {#if attached.files.length > 0}
          <div class="mb-2">
            <AttachedList files={attached.files} onremove={(path) => attached.remove(path)} onattach={() => void attached.choose()} disabled={assistant.sending} compact />
          </div>
        {/if}
        <Composer
          bind:value={assistant.draft}
          onsend={send}
          onstop={assistant.working ? () => void assistant.stopAnswer() : undefined}
          busy={assistant.sending || !assistant.ready || problem !== null}
          placeholder={assistant.ready ? t("assistant.placeholder") : t("assistant.waitingForThisAnswer")}
          label={t("assistant.message")}
        >
          {#snippet tools()}
            <!-- With files chosen, the list above has its own Attach. -->
            {#if attached.files.length === 0}
              <Button variant="ghost" size="sm" icon="paperclip" disabled={assistant.sending} onclick={() => void attached.choose()}>{t("attach.attach")}</Button>
            {/if}
            {#if connected}
              <HomePick label={t("assistant.answeredBy")} value={chosen} onchange={(v) => void answerWith(v)}>
                <AssistantModelOptions current={chosen} unset={problem && !chosen ? t("assistant.pickOne") : undefined} />
              </HomePick>
            {/if}
          {/snippet}
        </Composer>
    </div>
  </div>
</div>
