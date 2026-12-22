<script lang="ts">
  import { agentTemplates, listRuns, spendSince } from "../api.ts";
  import type { Execution, Template } from "../api.ts";
  import { ago, elapsed, runTitle, shorten } from "../format.ts";
  import { type PartOfDay, averageTime, dayStart, finishedYesterday, overPrevious, partOfDay, perDay } from "../home.ts";
  import { type Key, fmt, t } from "../i18n/index.ts";
  import { DEFAULT_BUDGET, canLimit, noAi, onByDefault } from "../newRun.ts";
  import { usd } from "../shell.ts";
  import { AttachedFiles } from "../stores/attachments.svelte.ts";
  import { agents } from "../stores/agents.svelte.ts";
  import { inbox } from "../stores/inbox.svelte.ts";
  import { integrations } from "../stores/integrations.svelte.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { Avatar, Button, Icon, IconButton, MetricTile, Page, PageHeader, Segmented } from "../ui/index.ts";
  import AttachedList from "./attachments/AttachedList.svelte";
  import HomePick from "./HomePick.svelte";
  import { inboxRow, openInboxItem } from "./shell/inboxRow.ts";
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

  const attached = new AttachedFiles(() => undefined);
  $effect(() => {
    let stop: (() => void) | undefined;
    let gone = false;
    void attached.listen().then((s) => (gone ? s() : (stop = s)));
    return () => {
      gone = true;
      stop?.();
    };
  });

  function start(event: Event) {
    event.preventDefault();
    const text = prompt.trim();
    if (!text || store.busy) return;
    const memory = { conversation: true, long_term: true, knowledge: true, operations: true };
    store.continuing = null;
    if (agent) void store.startAgent({ slug: agent, prompt: text, model: model || undefined, memory, attachments: attached.paths, ...limits });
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
        attachments: attached.paths,
        ...limits,
      });
  }
  function onkey(event: KeyboardEvent) {
    if ((event.metaKey || event.ctrlKey) && event.key === "Enter") start(event);
  }
  function more() {
    store.draft = prompt;
    store.draftFiles = attached.paths;
    store.continuing = null;
    store.showForm();
  }

  const GREETING: Record<PartOfDay, Key> = { morning: "home.greeting.morning", afternoon: "home.greeting.afternoon", evening: "home.greeting.evening" };

  const QUICK: { label: Key; text: Key; icon: string; tint: string }[] = [
    { label: "home.quick.text", text: "home.quick.textPrompt", icon: "edit", tint: "bg-series-2/12 text-series-2" },
    { label: "home.quick.documents", text: "home.quick.documentsPrompt", icon: "book", tint: "bg-series-5/12 text-series-5" },
    { label: "home.quick.code", text: "home.quick.codePrompt", icon: "code", tint: "bg-series-4/12 text-series-4" },
    { label: "home.quick.plan", text: "home.quick.planPrompt", icon: "kanban", tint: "bg-series-3/12 text-series-3" },
  ];
  const STARTERS = ["writer", "researcher", "translator", "meeting-notes"];

  // The figures: more runs than the list keeps, and the spend of the whole record.
  let period = $state<"1" | "7" | "30">("7");
  let runs = $state<Execution[]>([]);
  // Until the record has been read it is not known whether this is the first use.
  let read = $state(false);
  let spent = $state(0);
  const since = $derived(dayStart(store.now, Number(period) - 1));
  $effect(() => {
    void store.runs;
    void listRuns(500).then((r) => (runs = r)).catch(() => (runs = store.runs)).finally(() => (read = true));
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

  const firstUse = $derived(read && runs.length === 0);
  const completed = $derived(inPeriod.filter((r) => r.state === "completed").length);
  const open = $derived(inPeriod.filter((r) => !["completed", "failed", "cancelled"].includes(r.state)).length);
  const average = $derived(averageTime(inPeriod));
  const difference = $derived(overPrevious(runs, store.now, Number(period)));
  const yesterday = $derived(finishedYesterday(runs, store.now));
  const recent = $derived(store.runs.slice(0, 5));
  const waiting = $derived(inbox.all);
  const cardOf = (run: Execution) => agents.cards.find((c) => c.slug === run.agent?.slug);

  $effect(() => {
    if (!agents.loaded) void agents.refresh();
  });
  let templates = $state<Template[]>([]);
  const loadTemplates = () => agentTemplates().then((list) => (templates = list), () => (templates = []));
  $effect(() => {
    if (firstUse) void loadTemplates();
  });
  const starters = $derived(STARTERS.flatMap((id) => templates.filter((template) => template.id === id)));
  async function addStarter(id: string) {
    if (await agents.addTemplate(id)) await loadTemplates();
  }

  const demoOnly = $derived(store.models ? noAi(defaultRef, store.models.models) : false);
  const ready = $derived(integrations.servers.filter((s) => s.enabled && s.tools_ready > 0).length);
  const steps = $derived([
    { title: "home.setup.ai", text: "home.setup.aiText", action: "home.setup.connect", done: !demoOnly, go: () => store.showProviders() },
    { title: "home.setup.agent", text: "home.setup.agentText", action: "home.setup.chooseAgent", done: agents.cards.some((c) => !c.archived), go: () => store.showAgents() },
    { title: "home.setup.tools", text: "home.setup.toolsText", action: "home.setup.seeIntegrations", done: ready > 0, go: () => store.showIntegrations() },
  ] as const);
  const done = $derived(steps.filter((step) => step.done).length);

  const greeting = $derived(t(GREETING[partOfDay(store.now)]));
  const title = $derived(
    t("home.title", { greeting, rest: inbox.count > 0 && !firstUse ? t("home.waits", { count: inbox.count }) : t("home.ask") }),
  );
  const subtitle = $derived(!firstUse && yesterday > 0 ? t("home.finishedYesterday", { count: yesterday }) : t("home.lead"));
</script>

<Page>
  <PageHeader {title} {subtitle}>
    {#snippet actions()}
      {#if read && !firstUse}
        <Segmented
          label={t("home.period")}
          bind:value={period}
          options={[
            { value: "1", label: t("home.today") },
            { value: "7", label: t("home.days", { count: 7 }) },
            { value: "30", label: t("home.days", { count: 30 }) },
          ]}
        />
      {/if}
    {/snippet}
  </PageHeader>

  <div class="grid items-start gap-6 {firstUse && done < steps.length ? '@page-wide:grid-cols-[minmax(0,1fr)_minmax(320px,26rem)]' : ''}">
    <div class="min-w-0 space-y-6">
      <form onsubmit={start} class="rounded-2xl border border-line-strong bg-panel p-5 shadow-card focus-within:border-accent-ink">
        <label for="home-prompt" class="text-sm text-muted">{t("home.request")}</label>
        <textarea
          id="home-prompt"
          rows={firstUse ? 3 : 2}
          bind:value={prompt}
          onkeydown={onkey}
          maxlength={20000}
          placeholder={t("home.placeholder")}
          class="mt-1 block w-full resize-none bg-transparent text-xl outline-none placeholder:text-faint"
        ></textarea>
        {#if attached.files.length}
          <div class="mb-2"><AttachedList files={attached.files} onremove={(path) => attached.remove(path)} onattach={() => void attached.choose()} /></div>
        {/if}
        <div class="mt-3 flex flex-wrap items-center gap-2">
          {#if agents.cards.some((c) => !c.archived)}
            <HomePick label={t("home.who")} value={agent} onchange={(v) => (agent = v)}>
              <option value="">{t("newRun.mode.plain")}</option>
              {#each agents.cards.filter((c) => !c.archived) as c (c.slug)}<option value={c.slug}>{c.name}</option>{/each}
            </HomePick>
          {/if}
          <HomePick label={t("home.ai")} value={model} onchange={(v) => (model = v)}>
            <option value="">{demoOnly ? t("home.demo") : t("home.defaultModel")}</option>
            {#if !demoOnly}<option value="demo">{t("newRun.demoBuiltInNo")}</option>{/if}
            {#each (store.models?.models ?? []).filter((m) => m.usable) as m (m.reference)}<option value={m.reference}>{m.name}</option>{/each}
          </HomePick>
          <HomePick label={t("home.upTo")} value={budget} onchange={(v) => (chosenBudget = v)}>
            <option value="">{t("pickers.noLimit")}</option>
            {#each BUDGETS as n (n)}<option value={String(n)}>{fmt.usd2(n * 1_000_000)}</option>{/each}
          </HomePick>
          <Button type="button" variant="ghost" icon="paperclip" onclick={() => void attached.choose()}>{t("home.attach")}</Button>
          <Button type="button" variant="ghost" icon="shield" onclick={more}>{t("home.permissions")}</Button>
          <span class="flex-1"></span>
          <Button type="submit" variant="primary" icon="play" loading={store.busy} disabled={!prompt.trim()}>{t("home.start")}</Button>
        </div>
      </form>

      {#if firstUse}
        <section aria-labelledby="home-ideas">
          <h2 id="home-ideas" class="mb-3 text-xl font-semibold">{t("home.suggestions")}</h2>
          <ul class="grid gap-3 sm:grid-cols-2 2xl:grid-cols-4">
            {#each QUICK as q (q.label)}
              <li class="flex">
                <button type="button" class="flex w-full flex-col items-start gap-2 rounded-2xl border border-line bg-panel p-5 text-left transition duration-150 hover:border-line-strong" onclick={() => (prompt = t(q.text))}>
                  <span class="mb-2 grid size-10 place-items-center rounded-xl {q.tint}"><Icon name={q.icon} size={18} /></span>
                  <span class="text-lg font-semibold">{t(q.label)}</span>
                  <span class="text-base text-muted">“{t(q.text).trim().replace(/[:：]$/, ".")}”</span>
                </button>
              </li>
            {/each}
          </ul>
        </section>

        {#if starters.length}
          <section aria-labelledby="home-agents">
            <div class="mb-3 flex items-baseline justify-between gap-3">
              <h2 id="home-agents" class="text-xl font-semibold">{t("home.readyAgents")}</h2>
              <button type="button" class="text-base font-semibold text-accent-ink hover:underline" onclick={() => store.showAgents()}>{t("home.seeTemplates", { count: templates.length })}</button>
            </div>
            <ul class="grid gap-3 sm:grid-cols-2">
              {#each starters as s (s.id)}
                <li class="flex items-center gap-3 rounded-2xl border border-line bg-panel p-4">
                  <Avatar emoji={s.emoji} color={s.color} size="md" />
                  <span class="min-w-0 flex-1"><span class="block text-md font-semibold">{s.name}</span><span class="block text-base text-muted">{s.description}</span></span>
                  {#if s.installed}
                    <Icon name="check" size={16} class="text-ok" />
                  {:else}
                    <IconButton icon="plus" variant="secondary" label={t("home.addAgent", { name: s.name })} onclick={() => void addStarter(s.id)} />
                  {/if}
                </li>
              {/each}
            </ul>
          </section>
        {/if}
      {:else if read}
        {#if waiting.length}
          {@const item = waiting[0]}
          {@const row = inboxRow(item)}
          <div class="flex flex-wrap items-center gap-4 rounded-2xl border border-warn/40 bg-warn/8 p-5">
            <span class="grid size-11 shrink-0 place-items-center rounded-xl bg-warn/12 text-warn"><Icon name="shield" size={20} /></span>
            <span class="min-w-0 flex-1">
              <span class="block truncate text-lg font-semibold">{row.title}</span>
              {#if row.detail}<span class="block truncate text-base text-muted" class:mono={row.mono}>{row.detail}</span>{/if}
            </span>
            {#if waiting.length > 1}<Button variant="ghost" onclick={() => store.showInbox()}>{t("home.moreWaiting", { count: waiting.length - 1 })}</Button>{/if}
            <Button variant="primary" onclick={() => openInboxItem(item)}>{t("shell.bell.review")}</Button>
          </div>
        {/if}

        <div class="grid divide-line-soft rounded-2xl border border-line bg-panel shadow-card sm:grid-cols-2 @page-wide:grid-cols-4 @page-wide:divide-x">
          <MetricTile bare label={t("home.tasks")} icon="play" value={fmt.number(inPeriod.length)} detail={difference > 0 ? t("home.more", { count: difference }) : difference < 0 ? t("home.fewer", { count: -difference }) : t("home.same")} series={startedPerDay.some(Boolean) ? startedPerDay : null} color={1} />
          <MetricTile bare label={t("home.finished")} icon="check" value={fmt.number(completed)} detail={t("home.stillOpen", { count: open })} series={finishedPerDay.some(Boolean) ? finishedPerDay : null} color={4} />
          <MetricTile bare label={t("home.averageTime")} icon="clock" value={average === null ? "–" : elapsed(0, average)} detail={t("home.perTask")} color={5} />
          <MetricTile bare label={t("home.spend")} icon="dollar" value={usd(spent)} detail={inPeriod.length ? t("home.aboutPerTask", { cost: usd(Math.round(spent / inPeriod.length)) }) : t("home.perTask")} series={costPerDay.some(Boolean) ? costPerDay : null} color={2} />
        </div>

        <div class="grid items-start gap-5 @page-wide:grid-cols-[minmax(0,1fr)_minmax(16rem,20rem)]">
          <section class="min-w-0 rounded-2xl border border-line bg-panel shadow-card" aria-labelledby="home-recent">
            <div class="flex items-baseline justify-between gap-3 px-5 py-4">
              <h2 id="home-recent" class="text-xl font-semibold">{t("home.recent")}</h2>
              <button type="button" class="text-base font-semibold text-accent-ink hover:underline" onclick={() => store.showRuns()}>{t("home.seeAll")}</button>
            </div>
            <ul class="divide-y divide-line-soft border-t border-line-soft">
              {#each recent as run (run.id)}
                {@const card = cardOf(run)}
                <li>
                  <button type="button" class="flex w-full items-center gap-3 px-5 py-3 text-left transition duration-150 hover:bg-hover" onclick={() => void store.select(run.id)}>
                    {#if card}
                      <Avatar emoji={card.emoji} color={card.color} image={card.image} size="md" />
                    {:else}
                      <span class="grid size-8 shrink-0 place-items-center rounded-lg bg-accent-soft text-accent-ink"><Icon name="sparkles" size={15} /></span>
                    {/if}
                    <span class="min-w-0 flex-1">
                      <span class="block truncate text-md font-semibold">{shorten(runTitle(run.request.prompt), 90)}</span>
                      <span class="block truncate text-sm text-muted">{card?.name ?? run.agent?.slug ?? t("newRun.mode.plain")}</span>
                    </span>
                    <StatusBadge state={run.state} />
                    <span class="tnum w-20 shrink-0 text-right text-base">{usd(run.usage.cost_micros)}</span>
                    <span class="tnum w-20 shrink-0 text-right text-base text-muted">{ago(run.created_at, store.now)}</span>
                  </button>
                </li>
              {/each}
            </ul>
          </section>

          <section class="min-w-0 rounded-2xl border border-line bg-panel p-5 shadow-card" aria-labelledby="home-spend">
            <h2 id="home-spend" class="mb-4 text-xl font-semibold">{t("home.spendPerDay")}</h2>
            <div class="flex h-40 items-end gap-1.5" role="img" aria-label="{t('home.spendPerDay')}: {costPerDay.map((c) => usd(c)).join(', ')}">
              {#each costPerDay as cost, i (i)}
                <span class="flex h-full min-w-0 flex-1 items-end" title="{fmt.date(dayStart(store.now, DAYS - 1 - i))}: {usd(cost)}">
                  <span class="block w-full rounded-t-sm {i === DAYS - 1 ? 'bg-accent' : 'bg-accent-soft'}" style:height="{Math.max(2, (cost / highest) * 100)}%"></span>
                </span>
              {/each}
            </div>
            <p class="mt-2 flex justify-between gap-2 text-xs text-muted">
              <span>{t("home.daysAgo", { count: DAYS })}</span><span>{t("home.todaySpend", { cost: usd(costPerDay[DAYS - 1]) })}</span>
            </p>
          </section>
        </div>
      {/if}
    </div>

    {#if firstUse && done < steps.length}
      <aside class="min-w-0 rounded-2xl border border-line bg-panel p-6" aria-labelledby="home-setup">
        <h2 id="home-setup" class="text-xl font-semibold">{t("home.setup.title")}</h2>
        <div class="mt-4 flex items-center gap-3">
          <span class="h-1.5 flex-1 overflow-hidden rounded-full bg-hover"><span class="block h-full rounded-full bg-accent" style:width="{(done / steps.length) * 100}%"></span></span>
          <span class="tnum text-sm text-muted">{t("home.setup.progress", { done, total: steps.length })}</span>
        </div>
        <ol class="mt-4 divide-y divide-line-soft">
          {#each steps as step, i (step.title)}
            <li class="flex gap-3 py-4">
              <span class="grid size-7 shrink-0 place-items-center rounded-full text-sm font-semibold {step.done ? 'bg-ok/12 text-ok' : i === done ? 'bg-accent text-accent-fg' : 'bg-hover text-muted'}">
                {#if step.done}<Icon name="check" size={14} />{:else}{i + 1}{/if}
              </span>
              <span class="min-w-0 flex-1">
                <span class="block text-md font-semibold">{t(step.title)}</span>
                <span class="block text-base text-muted">{t(step.text)}</span>
                {#if !step.done}<Button size="sm" variant={i === done ? "primary" : "secondary"} class="mt-2" onclick={step.go}>{t(step.action)}</Button>{/if}
              </span>
            </li>
          {/each}
        </ol>
      </aside>
    {/if}
  </div>
</Page>
