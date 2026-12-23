<script lang="ts">
  import { untrack } from "svelte";

  import { ago } from "../../format.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { kindLabel, meters, minutes, nowLine, oneLine, roundLook, share, shortId, workActions, workLook, waitingReason } from "../../work.ts";
  import { ActivityList, Badge, Button, Callout, Card, ConfirmDelete, EmptyState, EnvelopeCard, Icon, KeyValue, PageHeader, Sparkbar, Tabs } from "../../ui/index.ts";
  import ChangesDialog from "./ChangesDialog.svelte";
  import ExtendDialog from "./ExtendDialog.svelte";
  import WorkOrganisation from "./WorkOrganisation.svelte";
  import QuestionDialog from "./QuestionDialog.svelte";
  import Review from "./Review.svelte";
  import WorkDesign from "./WorkDesign.svelte";
  import PlanChange from "./PlanChange.svelte";

  // The list is read quickly while this screen is shown.
  $effect(() => work.acquire());

  const item = $derived(work.view?.work ?? null);
  const row = $derived(item ? (work.rows.find((r) => r.id === item.id) ?? null) : null);
  const look = $derived(item ? workLook(item.status) : null);
  const actions = $derived(item ? workActions(item.status, item.stage === "awaiting_approval" ? 1 : item.decisions.filter((d) => d.answer === null).length) : null);
  const bars = $derived(row ? meters(row) : []);
  const openQuestions = $derived(item ? item.decisions.filter((d) => d.answer === null) : []);
  const spentUp = $derived(!!work.view && item?.status === "waiting_you" && openQuestions.length === 0 && (work.view.left_cost_micros === 0 || work.view.left_active_ms === 0 || work.view.left_rounds === 0));
  const used = $derived(item ? { cost_micros: item.rounds.reduce((n, r) => n + r.cost_micros, 0), active_ms: item.rounds.reduce((n, r) => n + r.active_ms, 0), rounds: item.rounds.length } : { cost_micros: 0, active_ms: 0, rounds: 0 });

  let asking = $state(false);
  let widening = $state(false);
  let seeing = $state(false);
  let discarding = $state(false);
  let tab = $state<string>("open");
  $effect(() => {
    work.filter = tab === "all" ? "all" : "open";
  });

  // A link may ask for one piece of work while the screen is showing.
  $effect(() => {
    const wanted = work.asked;
    if (!wanted) return;
    untrack(() => {
      work.asked = null;
      void work.select(wanted);
    });
  });

  const spentReason = $derived.by(() => {
    if (!work.view) return null;
    if (work.view.left_cost_micros === 0) return t("work.spent.money");
    if (work.view.left_active_ms === 0) return t("work.spent.time");
    if (work.view.left_rounds === 0) return t("work.spent.rounds");
    return null;
  });

  async function discard() {
    if (!item) return;
    const ok = await work.discard(item.id, t("work.discard.done"));
    if (ok) discarding = false;
  }
  // The Review is for work that has something for the person to look at: a hand-over, a problem, a decision of an agent above or an outbox.
  // Not before the build: then the review of the requirements and screens is the one decision, and nothing can be delivered (ADR-0105).
  const reviewing = $derived(!!item && (item.stage ?? "building") === "building" && (item.deliverable !== null || item.problems.length > 0 || (item.proofs?.length ?? 0) > 0 || (item.held_back?.length ?? 0) > 0 || (item.reviews?.length ?? 0) > 0 || (item.judgements?.length ?? 0) > 0 || work.outbox.length > 0));

  // A link from the Inbox asks for the Review of the work it opens.
  $effect(() => {
    if (!work.askedReview || !reviewing) return;
    untrack(() => {
      work.askedReview = false;
      const part = document.getElementById("work-review");
      const scroller = part?.closest(".overflow-y-auto");
      if (!part || !scroller) return;
      scroller.scrollTop += part.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 16;
      part.focus({ preventScroll: true });
    });
  });
  const reason = $derived(item ? waitingReason(item) : []);
</script>

<div class="@container flex h-full min-h-0">
  <aside class="flex w-72 shrink-0 flex-col border-r border-line bg-panel-2" aria-label={t("work.list")}>
    <header class="flex items-center justify-between gap-2 border-b border-line-soft px-4 py-2.5">
      <h2 class="text-base font-semibold">{t("work.name")}</h2>
      <Tabs tabs={[{ value: "open", label: t("work.tab.open"), count: work.rows.filter((r) => r.status === "planned" || r.status === "running" || r.status === "waiting_you" || r.status === "paused").length }, { value: "all", label: t("work.tab.all") }]} bind:value={tab} label={t("work.list")} class="border-b-0" />
    </header>
    <ul class="min-h-0 flex-1 overflow-y-auto">
      {#each work.shown as r (r.id)}
        {@const l = workLook(r.status)}
        <li>
          <button type="button" class="w-full border-b border-line-soft px-4 py-3 text-left transition hover:bg-hover {work.selected === r.id ? 'bg-select' : ''}" aria-current={work.selected === r.id ? "true" : undefined} onclick={() => void work.select(r.id)}>
            <span class="block truncate text-base font-medium" title={oneLine(r.title)}>{oneLine(r.title)}</span>
            <span class="mt-1 flex items-center gap-2 text-xs text-muted">
              <Badge tone={l.tone} live={l.live}>{#if l.icon}<Icon name={l.icon} size={12} />{/if}{l.text}</Badge>
              <span class="min-w-0 flex-1 truncate">{nowLine(r)} · <span class="tabular-nums">{fmt.usd(r.cost_micros)}</span></span>
            </span>
          </button>
        </li>
      {:else}
        {#if !work.loading}<li class="px-4 py-6 text-sm text-muted">{t("work.noneListed")}</li>{/if}
      {/each}
    </ul>
  </aside>

  <section class="flex min-w-0 flex-1 flex-col">
    {#if !item}
      <div class="flex min-h-0 flex-1 items-center justify-center overflow-y-auto p-8">
        {#if work.loading}
          <p class="text-sm text-muted">{t("common.loading")}</p>
        {:else if work.rows.length === 0}
          <EmptyState icon="target" title={t("work.empty.title")} text={t("work.empty.text")}>
            {#snippet actions()}<Button variant="primary" icon="sparkles" onclick={() => store.showAssistant()}>{t("work.empty.action")}</Button>{/snippet}
          </EmptyState>
        {:else}
          <p class="text-sm text-muted">{t("work.chooseOne")}</p>
        {/if}
      </div>
    {:else if look && actions}
      <header class="flex flex-wrap items-center gap-3 border-b border-line-soft px-6 py-3">
        <span class="grid size-9 shrink-0 place-items-center rounded-xl bg-accent-soft text-accent-ink"><Icon name="target" size={16} /></span>
        <div class="min-w-0 flex-1 basis-60">
          <h1 class="truncate text-md font-semibold" title={oneLine(item.title)}>{oneLine(item.title)}</h1>
          <p class="truncate text-xs text-muted">
            {kindLabel(item.kind)} · {t("work.startedAgo", { when: ago(item.created_at, store.now) })}
            {#if item.conversation}· <button type="button" class="underline decoration-line-strong underline-offset-2 hover:text-fg" onclick={() => store.showAssistant(item.conversation)}>{t("work.fromConversation")}</button>{/if}
          </p>
        </div>
        <span role="status"><Badge tone={look.tone} live={look.live}>{#if look.icon}<Icon name={look.icon} size={12} />{/if}{look.text}{#if item.status === "running"} · {t("work.roundN", { round: Math.max(1, item.rounds.length) })}{/if}</Badge></span>
        {#if actions.pause}<Button size="sm" icon="pause" disabled={work.busy} onclick={() => work.pause(item.id, t("work.paused"))}>{t("work.pause")}</Button>{/if}
        {#if actions.continue}<Button size="sm" icon="refresh" disabled={work.busy} onclick={() => work.resume(item.id, t("work.continued"))}>{t("work.continue")}</Button>{/if}
        {#if actions.stop}<Button size="sm" variant="ghost" icon="stop" disabled={work.busy} onclick={() => work.stopWork(item.id, t("work.stopped"))}>{t("work.stop")}</Button>{/if}
      </header>

      <div class="min-h-0 flex-1 overflow-y-auto">
        <div class="grid grid-cols-1 gap-4 p-6 @min-[1000px]:grid-cols-[minmax(0,1fr)_22rem]">
          <div class="flex min-w-0 flex-col gap-4">
            {#if openQuestions.length > 0}
              <Callout tone="warn" title={t("work.callout.question", { count: openQuestions.length })}>
                <p class="break-words">{oneLine(openQuestions[0].question)}</p>
                {#snippet actions()}<Button size="sm" variant="primary" icon="message" onclick={() => (asking = true)}>{t("work.answer")}</Button>{/snippet}
              </Callout>
            {:else if spentUp}
              <Callout tone="warn" title={spentReason ?? t("work.callout.limit")}>
                {t("work.callout.limitText")}
                {#snippet actions()}<Button size="sm" variant="primary" icon="sliders" onclick={() => (widening = true)}>{t("work.envelope.widen")}</Button>{/snippet}
              </Callout>
            {:else if item.status === "failed" || (item.status === "planned" && item.note) || (item.status === "waiting_you" && !(item.brief && (item.stage ?? "building") !== "building"))}
              <!-- Before the build the requirements card says why it waits. -->
              <Callout tone={item.status === "failed" ? "err" : "warn"} title={item.status === "failed" ? t("work.callout.failed") : t("work.callout.waiting")}>
                {#each reason as line (line)}<p class="break-words">{oneLine(line)}</p>{/each}
                {#if item.status === "failed" && item.workspace}<p class="mt-1 text-sm text-muted">{t("work.callout.copyKept")}</p>{/if}
              </Callout>
            {/if}

            {#if item.brief && (item.stage ?? "building") !== "building"}{#key item.id}<WorkDesign work={item} />{/key}{/if}
            {#if item.task_plan && (item.stage ?? "building") === "building"}{#key item.id}<PlanChange work={item} />{/key}{/if}

            {#if reviewing}<Review {item} now={store.now} onseechanges={() => (seeing = true)} />{/if}

            <Card padding="md">
              <p class="mb-1 text-xs text-muted">{t("work.goal")}</p>
              <p class="leading-relaxed break-words whitespace-pre-line">{oneLine(item.goal)}</p>
              {#if item.criteria.length > 0}
                <p class="mt-2 text-xs text-muted">{t("work.doneWhen", { criteria: fmt.series(item.criteria.map(oneLine)) })}</p>
              {/if}
            </Card>

            {#if row}
              <div class="grid grid-cols-2 gap-3 @min-[1400px]:grid-cols-4">
                {#each bars as bar (bar.key)}
                  <div class="rounded-2xl border border-line bg-panel p-3.5 shadow-card">
                    <p class="text-xs text-muted">{bar.label}</p>
                    <p class="mt-1 truncate text-xl font-semibold tabular-nums">{bar.used}</p>
                    <p class="text-xs text-faint tabular-nums">{t("work.ofLimit", { limit: bar.limit })}</p>
                    <Sparkbar value={bar.share} label={bar.label} tone={bar.tone} class="mt-2 w-full" />
                  </div>
                {/each}
                <div class="rounded-2xl border border-line bg-panel p-3.5 shadow-card">
                  <p class="text-xs text-muted">{t("work.meter.agents")}</p>
                  <p class="mt-1 text-xl font-semibold tabular-nums">{fmt.number(item.envelope.agents.length)}</p>
                  <p class="text-xs text-faint tabular-nums">{t("work.atOnce", { count: item.envelope.max_agents })}</p>
                  <Sparkbar value={share(item.envelope.agents.length, item.envelope.max_agents)} max={1} label={t("work.meter.agents")} tone="info" class="mt-2 w-full" />
                </div>
              </div>
            {/if}

            <WorkOrganisation work={item} events={work.events} now={store.now} />

            <ActivityList activities={item.activities} />

            <Card title={t("work.rounds")} icon="history" padding="none">
              {#if item.rounds.length === 0}
                <p class="px-4 py-3 text-sm text-muted">{t("work.noRounds")}</p>
              {:else}
                <ul>
                  {#each item.rounds as r (r.number)}
                    {@const rl = roundLook(r.state)}
                    <li class="flex items-start gap-3 border-b border-line-soft px-4 py-2.5 last:border-b-0">
                      <Badge tone={rl.tone} class="mt-0.5 min-w-16 justify-center">{rl.text}</Badge>
                      <div class="min-w-0 flex-1">
                        <p class="font-medium">{t("work.roundN", { round: r.number })}</p>
                        <p class="text-xs break-words text-muted">{oneLine(r.summary ?? r.failure ?? "")}</p>
                      </div>
                      <span class="text-xs text-muted tabular-nums">{fmt.usd(r.cost_micros)}</span>
                    </li>
                  {/each}
                </ul>
              {/if}
            </Card>

            {#if work.events.length > 0}
              <Card title={t("work.journal")} icon="list" padding="none">
                <ul class="max-h-64 overflow-y-auto">
                  {#each [...work.events].reverse() as e (e.seq)}
                    <li class="flex gap-3 border-b border-line-soft px-4 py-2 text-sm last:border-b-0"><span class="shrink-0 text-xs text-faint tabular-nums">{fmt.stamp(e.at)}</span><span class="min-w-0 break-words text-muted">{oneLine(e.text)}</span></li>
                  {/each}
                </ul>
              </Card>
            {/if}
          </div>

          <div class="flex min-w-0 flex-col gap-4">
            <Card title={t("work.made.title")} icon="git-branch">
              {#snippet actions()}
                {#if item.deliverable}<Badge tone={item.deliverable.delivered_at ? "ok" : "info"}>{item.deliverable.delivered_at ? t("work.made.taken") : t("work.made.handedOver")}</Badge>{:else}<Badge tone="muted">{t("work.made.notYet")}</Badge>{/if}
              {/snippet}
              {#if item.workspace}
                <KeyValue
                  items={[
                    { key: t("work.take.branch"), value: oneLine(item.workspace.branch), mono: true },
                    { key: t("work.take.from"), value: shortId(item.workspace.base), mono: true },
                    { key: t("work.made.changed"), value: item.deliverable ? t("work.changes.summary", { count: item.deliverable.files_changed, added: item.deliverable.added, removed: item.deliverable.removed }) : null },
                  ]}
                />
                {#if item.deliverable}
                  <p class="mt-3 text-sm break-words text-muted">{oneLine(item.deliverable.summary)}</p>
                {/if}
                <div class="mt-3 flex flex-wrap gap-2">
                  <Button size="sm" icon="file-text" onclick={() => (seeing = true)}>{t("work.seeChanges")}</Button>
                  <Button size="sm" variant="ghost" icon="trash" disabled={item.status === "running"} onclick={() => (discarding = true)}>{t("work.discard.button")}</Button>
                </div>
              {:else if item.workspace === null && item.rounds.length > 0}
                <p class="text-sm text-muted">{t("work.made.noCopy")}</p>
              {:else}
                <p class="text-sm text-muted">{t("work.made.nothingYet")}</p>
              {/if}
            </Card>

            <EnvelopeCard envelope={item.envelope} state="approved" {used} by={item.approved_by} at={item.approved_at} fingerprint={item.envelope_hash} onwiden={() => (widening = true)} />
          </div>
        </div>
      </div>

      <QuestionDialog bind:open={asking} id={item.id} title={item.title} question={openQuestions[0] ?? null} />
      <ExtendDialog bind:open={widening} id={item.id} title={item.title} envelope={item.envelope} hash={item.envelope_hash} why={spentUp ? spentReason : null} {used} />
      <ChangesDialog bind:open={seeing} id={item.id} title={item.title} />
      <ConfirmDelete
        bind:open={discarding}
        title={t("work.discard.title", { title: oneLine(item.title) })}
        confirmLabel={t("work.discard.confirm")}
        gone={[t("work.discard.goneCopy")]}
        kept={[t("work.discard.keptRecord"), t("work.discard.keptBranch")]}
        busy={work.busy}
        onconfirm={discard}
      />
    {/if}
  </section>
</div>
