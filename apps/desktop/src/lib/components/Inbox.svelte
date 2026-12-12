<script lang="ts">
  import { t } from "../i18n/index.ts";
  import Rich from "../i18n/Rich.svelte";
  import { ago, elapsed, shorten } from "../format.ts";
  import { integrations } from "../stores/integrations.svelte.ts";
  import { inbox } from "../stores/inbox.svelte.ts";
  import { learning } from "../stores/learning.svelte.ts";
  import LearnedWaiting from "./LearnedWaiting.svelte";
  import { store } from "../stores/runs.svelte.ts";
  import { workforce } from "../stores/workforce.svelte.ts";
  import { NOTICE_ICON } from "../workforce.ts";
  import { Badge, Button, EmptyState, Icon, Page, PageHeader } from "../ui/index.ts";

  const items = $derived(inbox.all);

  // What the workers did that is worth a look, kept apart from what waits for a decision.
  $effect(() => {
    void workforce.refreshNotices();
    const timer = setInterval(() => void workforce.refreshNotices(), 6000);
    return () => clearInterval(timer);
  });
  const notices = $derived(workforce.notices);

  function openNotice(n: (typeof notices)[number]) {
    if (n.run) void store.select(n.run);
    else if (n.worker) store.showWorkforce("chart", n.worker, true);
    else store.showWorkforce("activity");
  }

  function review(item: (typeof items)[number]) {
    if (item.kind === "approval") void store.select(item.root);
    else if (item.kind === "ask") void store.select(item.execution);
    else if (item.kind === "workflow") store.showWorkflows("run", null, item.run);
    else if (item.kind === "plan") store.showAssistant(item.conversation);
    else if (item.kind === "work") store.showWork(item.work, item.what === "outbox" || item.what === "doubt");
    else if (item.kind === "task") store.showProjects(item.key.slice(0, item.key.lastIndexOf("-")), "board", item.key);
    else {
      store.showIntegrations("connected");
      void integrations.open(item.server);
    }
  }
</script>

<Page fill>
  <PageHeader title={t("common.inbox")} subtitle={t("inbox.everythingThatIsWaiting")} glow />

  {#if items.length === 0 && notices.length === 0 && learning.waiting.length === 0}
    <EmptyState class="flex-1" icon="shield-check" title={t("inbox.nothingIsWaitingFor")} text={t("inbox.whenARunWants")} />
  {:else}
    {#if items.length === 0}
      {#if learning.waiting.length === 0}<p class="mb-4 text-sm text-muted">{t("inbox.nothingIsWaitingFor2")}</p>{/if}
    {:else}
    <section aria-label={t("common.waitingForYou")} class="overflow-hidden rounded-2xl border border-line bg-panel shadow-card">
      <header class="flex items-center gap-2 border-b border-line-soft bg-panel-2 px-4 py-3">
        <Icon name="shield" size={15} class="text-accent-ink" />
        <h2 class="flex-1 text-base font-semibold">{t("common.waitingForYou")}</h2>
        <Badge tone="warn">{items.length}</Badge>
      </header>
      <ul class="divide-y divide-line-soft">
        {#each items as item (item.id)}
          <li class="flex items-center gap-3 px-4 py-3">
            <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-warn/40 bg-warn/8 text-warn"><Icon name={item.kind === "approval" || item.kind === "ask" ? "shield" : item.kind === "workflow" ? "workflow" : item.kind === "task" ? "kanban" : item.kind === "plan" ? "sparkles" : item.kind === "work" ? "target" : "plug"} size={15} /></span>
            {#if item.kind === "approval"}
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline gap-2 truncate"><span class="mono text-base font-semibold">{item.tool}</span>{#if item.target}<span class="mono truncate text-sm text-muted">{item.target}</span>{/if}</span>
                <span class="mt-0.5 block truncate text-xs text-muted">
                  <Rich id="inbox.waiting" args={{ what: [item.agent, shorten(item.rootPrompt, 60)].filter(Boolean).join(" · ") }}>{#snippet time()}<span class="tnum">{elapsed(item.at, store.now)}</span>{/snippet}</Rich>
                </span>
              </span>
              {#if item.depth > 0}<Badge tone="muted">{t("inbox.level", { depth: item.depth })}</Badge>{/if}
            {:else if item.kind === "ask"}
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline gap-2 truncate"><span class="text-base font-semibold">{item.server}</span><span class="truncate text-sm text-muted">{item.what === "model" ? t("inbox.asksForYourModel") : item.what === "form" ? t("inbox.asksAQuestion") : t("inbox.asksToOpenAPage")}</span></span>
                <span class="mt-0.5 block truncate text-xs text-muted"><span class="mono">{item.tool}</span> · <span class="tnum">{elapsed(item.at, store.now)}</span></span>
              </span>
            {:else if item.kind === "workflow"}
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline gap-2 truncate"><span class="text-base font-semibold">{item.title}</span><span class="truncate text-sm text-muted">{item.what === "question" ? t("inbox.asksAQuestion") : item.what === "action" ? t("inbox.wantsToAct") : t("inbox.needsApproval")}</span></span>
                <span class="mt-0.5 block truncate text-xs text-muted">
                  <Rich id="inbox.waiting" args={{ what: [item.workflow, shorten(item.message, 70)].filter(Boolean).join(" · ") }}>{#snippet time()}<span class="tnum">{elapsed(item.at, store.now)}</span>{/snippet}</Rich>
                </span>
              </span>
            {:else if item.kind === "plan"}
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline gap-2 truncate"><span class="truncate text-base font-semibold">{item.title}</span><span class="shrink-0 text-sm text-muted">{item.what === "step" && item.step !== null ? t("inbox.stepAsksAgain", { step: item.step + 1 }) : t("inbox.planWaits")}</span></span>
                <span class="mt-0.5 block truncate text-xs text-muted">{#if item.what === "step" && item.stepTitle}{item.stepTitle} · {/if}<span class="tnum">{ago(item.at, store.now)}</span></span>
              </span>
            {:else if item.kind === "work"}
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline gap-2 truncate"><span class="truncate text-base font-semibold">{item.title}</span><span class="shrink-0 text-sm text-muted">{item.what === "question" ? t("inbox.workAsks", { count: item.questions }) : item.what === "outbox" ? t("inbox.workOutbox", { count: item.sends }) : item.what === "doubt" ? t("inbox.workDoubt", { count: item.sends }) : t("inbox.workLimit")}</span></span>
                <span class="mt-0.5 block truncate text-xs text-muted"><span class="tnum">{ago(item.at, store.now)}</span></span>
              </span>
            {:else if item.kind === "task"}
              <span class="min-w-0 flex-1">
                <span class="flex items-baseline gap-2 truncate"><span class="mono text-sm font-semibold text-faint">{item.key}</span><span class="truncate text-base font-semibold">{item.title}</span></span>
                <span class="mt-0.5 block truncate text-xs text-muted">
                  {item.project} · {item.why === "review" ? t("inbox.readyForYourReview") : item.why === "run_failed" ? t("inbox.itsRunFailed") : t("inbox.itsRunWaitsFor")} · <span class="tnum">{ago(item.at, store.now)}</span>
                </span>
              </span>
            {:else}
              <span class="min-w-0 flex-1">
                <span class="block truncate text-base font-semibold">{item.server}</span>
                <span class="mt-0.5 block truncate text-xs text-muted">
                  {item.why === "login" ? t("inbox.needsYouToSign") : t("inbox.toolsToReviewBefore", { count: item.tools })}
                </span>
              </span>
            {/if}
            <Button size="sm" aria-label={item.kind === "ask" ? t("inbox.review3", { server: item.server }) : item.kind === "approval" ? (item.target ? t("inbox.reviewTarget", { tool: item.tool, target: item.target }) : t("inbox.review", { tool: item.tool })) : item.kind === "workflow" ? t("inbox.review2", { title: item.title }) : item.kind === "plan" ? t("inbox.reviewPlan", { title: item.title }) : item.kind === "work" ? (item.what === "outbox" || item.what === "doubt" ? t("inbox.reviewSends", { title: item.title }) : t("inbox.reviewWork", { title: item.title })) : item.kind === "task" ? t("inbox.open", { key: item.key }) : t("inbox.review3", { server: item.server })} onclick={() => review(item)}>{t("common.review")}</Button>
          </li>
        {/each}
      </ul>
      <footer class="border-t border-line-soft bg-panel-2 px-4 py-2.5 text-xs text-muted">{t("inbox.oldestAsksFirstAnswers")}</footer>
    </section>
    {/if}

    {#if learning.waiting.length > 0}
      <div class="mt-6"><LearnedWaiting items={learning.waiting} title={t("learning.waiting.section")} named /></div>
    {/if}

    {#if notices.length > 0}
      <section aria-label={t("inbox.forYourInformation")} class="mt-6 overflow-hidden rounded-2xl border border-line bg-panel shadow-card">
        <header class="flex items-center gap-2 border-b border-line-soft bg-panel-2 px-4 py-3">
          <Icon name="building" size={15} class="text-accent-ink" />
          <h2 class="flex-1 text-base font-semibold">{t("inbox.fromYourWorkforce")}</h2>
          <Badge tone="muted">{notices.length}</Badge>
          <Button size="sm" variant="ghost" icon="check" onclick={() => void workforce.markSeen()}>{t("inbox.markAllRead")}</Button>
        </header>
        <ul class="divide-y divide-line-soft">
          {#each notices as n (n.id)}
            <li class="flex items-center gap-3 px-4 py-3">
              <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-line bg-hover text-muted"><Icon name={NOTICE_ICON[n.kind]} size={15} /></span>
              <span class="min-w-0 flex-1">
                <span class="block truncate text-base font-semibold">{n.title}</span>
                <span class="mt-0.5 block truncate text-xs text-muted">{shorten(n.text, 90)} · <span class="tnum">{ago(n.at, store.now)}</span></span>
              </span>
              <Button size="sm" aria-label={t("inbox.open2", { title: n.title })} onclick={() => openNotice(n)}>{t("common.open")}</Button>
            </li>
          {/each}
        </ul>
        <footer class="border-t border-line-soft bg-panel-2 px-4 py-2.5 text-xs text-muted">{t("inbox.nothingHereWaitsFor")}</footer>
      </section>
    {/if}
  {/if}
</Page>
