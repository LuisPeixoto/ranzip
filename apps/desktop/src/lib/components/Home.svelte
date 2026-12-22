<script lang="ts">
  import { listRuns, spendSince } from "../api.ts";
  import type { Execution } from "../api.ts";
  import { ago, runTitle, shorten } from "../format.ts";
  import { type PartOfDay, dayStart, partOfDay, perDay } from "../home.ts";
  import { type Key, fmt, t } from "../i18n/index.ts";
  import type { InboxItem } from "../inbox.ts";
  import { DEFAULT_BUDGET, canLimit, onByDefault } from "../newRun.ts";
  import { inFilter, type RunFilter, usd } from "../shell.ts";
  import { agents } from "../stores/agents.svelte.ts";
  import { inbox } from "../stores/inbox.svelte.ts";
  import { integrations } from "../stores/integrations.svelte.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { Avatar, Button, Card, EmptyState, Icon, MetricTile, Page, PageHeader, Segmented, Select, Textarea } from "../ui/index.ts";
  import StatusBadge from "./StatusBadge.svelte";

  // The composer. It starts a task with the same defaults as New task; anything finer is chosen there.
  let prompt = $state("");
  let agent = $state("");
  let model = $state("");
  let chosenBudget = $state<string | null>(null);
  const defaultRef = $derived(store.models && "Ok" in store.models.default ? store.models.default.Ok : null);
  const agentModel = $derived(agents.cards.find((c) => c.slug === agent)?.default_model ?? "");
  const budget = $derived(chosenBudget ?? (canLimit(model || agentModel, defaultRef, store.models?.models ?? []) ? DEFAULT_BUDGET : ""));
  const BUDGETS = [0.1, 0.5, 1, 5];
  // The values of the options are written as `String(n)`, so the default is one of them.
  const limits = $derived(budget ? { max_cost_micros: Math.round(Number(budget) * 1_000_000) } : {});

  function start(event: Event) {
    event.preventDefault();
    const text = prompt.trim();
    if (!text || store.busy) return;
    const memory = { conversation: true, long_term: true, knowledge: true, operations: true };
    store.continuing = null;
    if (agent) void store.startAgent({ slug: agent, prompt: text, model: model || undefined, memory, attachments: [], ...limits });
    else
      void store.start({
        prompt: text,
        allow_tools: store.tools.filter((tool) => (!tool.source || tool.source.kind === "builtin" || tool.source.kind === "memory") && onByDefault(tool.id)).map((tool) => tool.id),
        model: model || undefined,
        // Nothing beyond the built-in tools: no server, database, host or folder.
        integrations: { mcp: [], db: [], code: [], http: [], repo: [], jira: [], chat: [], git: [], git_push: [] },
        allow_read: [],
        allow_write: [],
        memory,
        attachments: [],
        ...limits,
      });
  }
  function onkey(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") start(event);
  }
  function more() {
    store.draft = prompt;
    store.continuing = null;
    store.showForm();
  }

  const GREETING: Record<PartOfDay, Key> = { morning: "home.greeting.morning", afternoon: "home.greeting.afternoon", evening: "home.greeting.evening" };

  const QUICK: { label: Key; text: Key; icon: string }[] = [
    { label: "home.quick.text", text: "home.quick.textPrompt", icon: "edit" },
    { label: "home.quick.documents", text: "home.quick.documentsPrompt", icon: "book" },
    { label: "home.quick.code", text: "home.quick.codePrompt", icon: "code" },
    { label: "home.quick.plan", text: "home.quick.planPrompt", icon: "kanban" },
  ];

  // The figures: more runs than the list keeps, and the spend of the whole record.
  let period = $state<"1" | "7" | "30">("7");
  let runs = $state<Execution[]>([]);
  let spent = $state(0);
  const since = $derived(dayStart(store.now, Number(period) - 1));
  $effect(() => {
    void store.runs;
    void listRuns(500).then((r) => (runs = r)).catch(() => (runs = store.runs));
  });
  $effect(() => {
    void store.runs;
    void spendSince(since).then((s) => (spent = s)).catch(() => (spent = 0));
  });
  const inPeriod = $derived(runs.filter((r) => r.created_at >= since));
  const DAYS = 14;
  const startedPerDay = $derived(perDay(runs, store.now, DAYS, () => 1));
  const finishedPerDay = $derived(perDay(runs, store.now, DAYS, (r) => (r.state === "completed" ? 1 : 0)));
  const costPerDay = $derived(perDay(runs, store.now, DAYS, (r) => r.usage.cost_micros));
  const highest = $derived(Math.max(1, ...costPerDay));

  let filter = $state<RunFilter>("all");
  const recent = $derived(store.runs.filter((r) => inFilter(r, filter)).slice(0, 6));

  const waiting = $derived(inbox.all);
  const waitingName = (item: InboxItem): string => (item.kind === "approval" ? item.tool : "title" in item ? item.title : item.server);
  const waitingDetail = (item: InboxItem): string => (item.kind === "approval" ? (item.target ?? "") : "");

  $effect(() => {
    if (!agents.loaded) void agents.refresh();
  });
  const team = $derived(agents.cards.filter((c) => !c.archived).slice(0, 4));
  const ready = $derived(integrations.servers.filter((s) => s.enabled && s.tools_ready > 0).length);
</script>

<Page>
  <PageHeader title={t("shell.sidebar.home")} subtitle={t(GREETING[partOfDay(store.now)])} glow>
    {#snippet actions()}
      <Segmented
        label={t("home.period")}
        bind:value={period}
        options={[
          { value: "1", label: t("home.today") },
          { value: "7", label: t("home.days", { count: 7 }) },
          { value: "30", label: t("home.days", { count: 30 }) },
        ]}
      />
    {/snippet}
  </PageHeader>

  <div class="space-y-5">
    <Card title={t("home.whatDoYouWant")} icon="sparkles">
      <form onsubmit={start}>
        <Textarea id="home-prompt" rows={3} bind:value={prompt} onkeydown={onkey} maxlength={20000} placeholder={t("newRun.forExampleWhatIs")} aria-label={t("home.whatDoYouWant")} />
        <div class="mt-3 flex flex-wrap items-center gap-2">
          {#if team.length}
            <Select class="w-auto max-w-56" aria-label={t("common.agent")} bind:value={agent}>
              <option value="">{t("newRun.mode.plain")}</option>
              {#each agents.cards.filter((c) => !c.archived) as c (c.slug)}<option value={c.slug}>{c.name}</option>{/each}
            </Select>
          {/if}
          <Select class="w-auto max-w-64" aria-label={t("newRun.whichModelAnswers")} bind:value={model}>
            <option value="">{t("home.defaultModel")}</option>
            <option value="demo">{t("newRun.demoBuiltInNo")}</option>
            {#each store.models?.models ?? [] as m (m.reference)}<option value={m.reference}>{m.name}</option>{/each}
          </Select>
          <Select class="w-auto" aria-label={t("newRun.budget")} value={budget} onchange={(e) => (chosenBudget = e.currentTarget.value)}>
            <option value="">{t("pickers.noLimit")}</option>
            {#each BUDGETS as n (n)}<option value={String(n)}>{fmt.usd2(n * 1_000_000)}</option>{/each}
          </Select>
          <span class="flex-1"></span>
          <Button type="button" variant="ghost" icon="wrench" onclick={more}>{t("home.moreOptions")}</Button>
          <Button type="submit" variant="primary" icon="play" loading={store.busy} disabled={!prompt.trim()}>{t("home.start")}</Button>
        </div>
      </form>
    </Card>

    <ul class="grid gap-3 sm:grid-cols-2 @page-wide:grid-cols-4" aria-label={t("home.suggestions")}>
      {#each QUICK as q (q.label)}
        <li>
          <button type="button" class="flex w-full items-center gap-3 rounded-2xl border border-line bg-panel px-4 py-3 text-left shadow-card transition duration-150 hover:border-line-strong" onclick={() => (prompt = t(q.text))}>
            <span class="grid size-9 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-ink"><Icon name={q.icon} size={16} /></span>
            <span class="text-base font-semibold">{t(q.label)}</span>
          </button>
        </li>
      {/each}
    </ul>

    <div class="tile-grid">
      <MetricTile label={t("home.tasks")} icon="play" value={fmt.number(inPeriod.length)} series={startedPerDay.some(Boolean) ? startedPerDay : null} color={1} />
      <MetricTile label={t("home.finished")} icon="check" value={fmt.number(inPeriod.filter((r) => r.state === "completed").length)} series={finishedPerDay.some(Boolean) ? finishedPerDay : null} color={3} />
      <MetricTile label={t("common.waitingForYou")} icon="shield" value={fmt.number(inbox.count)} color={4} />
      <MetricTile label={t("home.spend")} icon="dollar" value={usd(spent)} series={costPerDay.some(Boolean) ? costPerDay : null} color={2} />
    </div>

    <div class="grid items-start gap-5 @page-wide:grid-cols-[minmax(0,1fr)_minmax(320px,26rem)]">
      <div class="min-w-0 space-y-5">
        <Card title={t("home.recent")} icon="history" padding="none">
          <div class="border-b border-line-soft px-4 py-2.5">
            <Segmented
              label={t("common.show")}
              bind:value={filter}
              options={[
                { value: "all", label: t("home.filter.all") },
                { value: "running", label: t("home.filter.running") },
                { value: "waiting", label: t("home.filter.waiting") },
                { value: "finished", label: t("home.filter.finished") },
              ]}
            />
          </div>
          {#if recent.length}
            <ul class="divide-y divide-line-soft">
              {#each recent as run (run.id)}
                <li>
                  <button type="button" class="flex w-full items-center gap-3 px-4 py-2.5 text-left transition duration-150 hover:bg-hover" onclick={() => void store.select(run.id)}>
                    <span class="min-w-0 flex-1">
                      <span class="block truncate text-base font-medium">{shorten(runTitle(run.request.prompt), 90)}</span>
                      <span class="tnum text-xs text-muted">{ago(run.created_at, store.now)} · {usd(run.usage.cost_micros)}</span>
                    </span>
                    <StatusBadge state={run.state} />
                  </button>
                </li>
              {/each}
            </ul>
          {:else}
            <EmptyState icon="history" title={t("common.noRunsYet")} text={t("home.startOneAbove")} />
          {/if}
        </Card>

        <Card title={t("home.spendPerDay")} icon="activity">
          <div class="flex h-28 items-end gap-1.5" role="img" aria-label="{t('home.spendPerDay')}: {costPerDay.map((c) => usd(c)).join(', ')}">
            {#each costPerDay as cost, i (i)}
              <span class="flex h-full min-w-0 flex-1 items-end" title="{fmt.date(dayStart(store.now, DAYS - 1 - i))}: {usd(cost)}">
                <span class="block w-full rounded-t-sm bg-accent" style:height="{Math.max(2, (cost / highest) * 100)}%"></span>
              </span>
            {/each}
          </div>
          <p class="mt-2 text-xs text-muted">{t("home.lastDays", { count: DAYS })}</p>
        </Card>
      </div>

      <aside class="min-w-0 space-y-5">
        <Card title={t("common.waitingForYou")} icon="shield" padding="none">
          {#if waiting.length}
            <ul class="divide-y divide-line-soft">
              {#each waiting.slice(0, 4) as item (item.id)}
                <li class="flex items-center gap-3 px-4 py-2.5">
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-base font-medium">{runTitle(waitingName(item))}</span>
                    {#if waitingDetail(item)}<span class="mono block truncate text-xs text-muted">{waitingDetail(item)}</span>{/if}
                  </span>
                  <Button size="sm" onclick={() => store.showInbox()}>{t("common.review")}</Button>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="px-4 py-3 text-sm text-muted">{t("home.nothingWaits")}</p>
          {/if}
        </Card>

        {#if team.length}
          <Card title={t("home.yourTeam")} icon="bot" padding="none">
            <ul class="divide-y divide-line-soft">
              {#each team as c (c.slug)}
                <li>
                  <button type="button" class="flex w-full items-center gap-3 px-4 py-2.5 text-left transition duration-150 hover:bg-hover" onclick={() => store.showAgents(c.slug, "chat")}>
                    <Avatar emoji={c.emoji} color={c.color} image={c.image} size="md" />
                    <span class="min-w-0 flex-1"><span class="block truncate text-base font-medium">{c.name}</span><span class="block truncate text-xs text-muted">{c.description}</span></span>
                  </button>
                </li>
              {/each}
            </ul>
          </Card>
        {/if}

        <Card title={t("home.connections")} icon="plug">
          <div class="flex flex-wrap gap-2">
            <Button size="sm" icon="cpu" onclick={() => store.showProviders()}>{t("home.models", { count: store.models?.models.length ?? 0 })}</Button>
            <Button size="sm" icon="plug" onclick={() => store.showIntegrations("connected")}>{t("home.servers", { count: ready })}</Button>
          </div>
        </Card>
      </aside>
    </div>
  </div>
</Page>
