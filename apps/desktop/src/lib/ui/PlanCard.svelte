<script lang="ts">
  import { t } from "../i18n/index.ts";
  import type { PlanView } from "../api.ts";
  import { type NeedsPlace, type PlanRow, planActions, planLook, planSections, shortHash, visibleText } from "../plan.ts";

  import Badge from "./Badge.svelte";
  import Button from "./Button.svelte";
  import AllowanceCard from "./AllowanceCard.svelte";
  import EnvelopeCard from "./EnvelopeCard.svelte";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";
  import { toneClass } from "./tone.ts";

  /** A change the assistant proposes and a person answers (ADR-0090). Every row is written from the plan's data, so it is translated
   * and no model can phrase it; only the summary under the head is the assistant's own words, written out first. */
  let {
    view,
    busy = false,
    onapprove,
    onreject,
    onstop,
    onstepapprove,
    onsteprefuse,
    onopen,
    class: klass = "",
  }: {
    view: PlanView;
    /** An answer is on its way: nothing can be answered twice. */
    busy?: boolean;
    /** The fingerprint of the plan this card shows: an answer is for exactly that plan. */
    onapprove?: (hash: string) => void;
    onreject?: (hash: string) => void;
    onstop?: () => void;
    /** The plan's own number for the step (from 0) and the fingerprint of the step that was shown. */
    onstepapprove?: (step: number, hash: string) => void;
    onsteprefuse?: (step: number, hash: string) => void;
    /** Go where a person does what only they can. */
    onopen?: (place: NeedsPlace) => void;
    class?: string;
  } = $props();

  const plan = $derived(view.plan);
  const sections = $derived(planSections(view));
  const look = $derived(planLook(plan.status));
  const actions = $derived(planActions(plan));
  const OPEN: Record<NeedsPlace, string> = $derived({
    integrations: t("ui.planCard.openIntegrations"),
    providers: t("ui.planCard.openProviders"),
    settings: t("ui.planCard.openSettings"),
  });

  // Kept by plan as well as by row, so that a card reused for another plan starts with everything closed.
  let opened = $state<Record<string, boolean>>({});
  const slot = (row: PlanRow) => `${plan.id}:${row.key}`;
  const showing = (row: PlanRow) => opened[slot(row)] === true;
  const panel = $props.id();
</script>

<section
  class={cn(
    "overflow-hidden rounded-2xl border bg-panel shadow-card",
    plan.status === "proposed" && "border-accent-ink/40 shadow-2 ring-4 ring-accent-ink/10",
    plan.status === "waiting" && "border-warn/45 shadow-2 ring-4 ring-warn/10",
    plan.status !== "proposed" && plan.status !== "waiting" && "border-line",
    klass,
  )}
  aria-label={t("ui.planCard.label")}
>
  <header class="flex items-center gap-2.5 border-b border-line-soft bg-panel-2 px-4 py-3 font-semibold">
    <Icon name="list" size={15} class="text-accent-ink" />
    <span class="min-w-0 flex-1 break-words">{visibleText(plan.title)}</span>
    <span role="status"><Badge tone={look.tone} live={look.live}>{look.text}</Badge></span>
    <span class="text-xs font-normal text-muted tabular-nums">{t("format.stepCount", { count: plan.steps.length })}</span>
  </header>

  {#if plan.summary}
    <p class="px-4 pt-3 leading-relaxed break-words whitespace-pre-line text-muted">{visibleText(plan.summary)}</p>
  {/if}

  {#each sections as section (section.id)}
    <div class="flex flex-col px-4 pt-3 pb-0.5">
      <span class="mb-1 text-xs font-medium tracking-wide text-faint uppercase">{section.label}</span>
      {#each section.rows as row (row.key)}
        <div class="border-b border-line-soft py-2 last:border-b-0">
          <div class="flex items-start gap-2.5">
            <span class={cn("mt-0.5 grid size-6 shrink-0 place-items-center rounded-full", toneClass(row.tone, "soft"))}><Icon name={row.icon} size={12} /></span>
            <div class="min-w-0 flex-1">
              <div class="font-medium break-words">
                {#if row.number !== null}<span class="mono mr-1.5 text-xs font-normal text-faint tabular-nums">{row.number}.</span>{/if}
                {#if row.verb}<span class="mr-1.5 text-xs font-normal tracking-wide text-muted uppercase">{row.verb}</span>{/if}
                {row.title}
              </div>
              {#if row.detail}<div class="mt-0.5 text-xs break-words text-muted">{row.detail}</div>{/if}
              {#if row.fields.length > 0 || row.behind}
                <button
                  type="button"
                  class="mt-1 inline-flex items-center gap-1 rounded text-xs text-faint transition hover:text-fg"
                  aria-expanded={showing(row)}
                  aria-controls={showing(row) ? `${panel}-${row.key}` : undefined}
                  aria-label={t("ui.planCard.detailsOf", { title: row.title })}
                  onclick={() => (opened[slot(row)] = !showing(row))}
                >
                  <Icon name={showing(row) ? "chevron-down" : "chevron-right"} size={12} />
                  {showing(row) ? t("ui.planCard.hideDetails") : t("ui.planCard.detailsFields", { count: row.fields.length })}
                </button>
              {/if}
            </div>
            <div class="flex shrink-0 items-center gap-1.5">
              {#if row.state}
                <Badge tone={row.state.tone} live={row.state.live} dot={!row.state.icon && !row.state.live}>
                  {#if row.state.icon}<Icon name={row.state.icon} size={12} />{/if}{row.state.text}
                </Badge>
              {/if}
              {#if row.place && onopen}
                {@const place = row.place}
                <Button size="sm" onclick={() => onopen(place)}>{OPEN[place] ?? OPEN.settings}</Button>
              {/if}
              {#if row.waiting && row.step !== null && row.stepHash}
                {@const step = row.step}
                {@const hash = row.stepHash}
                <Button size="sm" disabled={busy} onclick={() => onsteprefuse?.(step, hash)}>{t("common.refuse")}</Button>
                <Button size="sm" variant="primary" icon="check" disabled={busy} onclick={() => onstepapprove?.(step, hash)}>{t("common.approve")}</Button>
              {/if}
            </div>
          </div>
          {#if row.envelope}
            <!-- Approving the step is approving this envelope, whole: it is always shown, never behind a button. -->
            <EnvelopeCard class="mt-2 ml-8" envelope={row.envelope} state="proposed" />
          {/if}
          {#if row.allowance}
            <!-- The ceiling that goes with the plan when none is saved: approving the plan saves it, so it is shown, never behind a button. -->
            <AllowanceCard class="mt-2 ml-8" allowance={row.allowance} proposed />
          {/if}
          {#if showing(row)}
            <div id="{panel}-{row.key}" class="mt-2 ml-8 space-y-2 rounded-xl border border-line-soft bg-panel-2 p-3 text-xs">
              {#if row.fields.length > 0}
                <dl class="grid grid-cols-[auto_1fr] gap-x-3 gap-y-1">
                  {#each row.fields as [name, value] (name)}
                    <dt class="mono text-faint">{name}</dt>
                    <dd class="min-w-0 break-words whitespace-pre-wrap">{value}</dd>
                  {/each}
                </dl>
              {/if}
              {#if row.behind}
                <div>
                  <div class="mb-1 font-medium text-muted">{row.behind.label === "brings" ? t("ui.planCard.brings") : t("ui.planCard.definition")}</div>
                  <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrollable region must be reachable by keyboard) -->
                  <pre class="mono max-h-64 overflow-auto break-words whitespace-pre-wrap" role="region" aria-label={t("ui.planCard.detailsOf", { title: row.title })} tabindex="0">{row.behind.text}</pre>
                </div>
              {/if}
            </div>
          {/if}
        </div>
      {/each}
    </div>
  {/each}

  {#if plan.status === "replaced"}
    <p class="px-4 pt-3 text-sm text-muted">{t("ui.planCard.replacedLine")}</p>
  {/if}

  <footer class="mt-2 flex items-center gap-2 border-t border-line-soft bg-panel-2 px-4 py-2.5">
    <!-- The fingerprint gives way, so that the answers stay on one line beside each other. -->
    <span class="mono min-w-0 flex-1 truncate text-xs text-faint" title={plan.hash}>{t("ui.planCard.fingerprint", { hash: shortHash(plan.hash) })}</span>
    {#if actions.stop}
      <Button size="sm" class="shrink-0" disabled={busy} onclick={() => onstop?.()}>{t("common.stop")}</Button>
    {/if}
    {#if actions.reject}
      <Button size="sm" class="shrink-0" disabled={busy} onclick={() => onreject?.(plan.hash)}>{t("ui.planCard.reject")}</Button>
    {/if}
    {#if actions.approve}
      <Button size="sm" class="shrink-0" variant="primary" icon="check" disabled={busy} onclick={() => onapprove?.(plan.hash)}>{t("ui.planCard.approvePlan")}</Button>
    {/if}
  </footer>
  {#if actions.approve}
    <p class="border-t border-line-soft px-4 py-1.5 text-xs text-faint">{t("ui.planCard.answeredOnce")}</p>
  {/if}
</section>
