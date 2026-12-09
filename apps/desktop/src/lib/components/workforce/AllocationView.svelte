<script lang="ts">
  import { type QualityRow, type SavingsReport, USAGE_BY, type UsageBy, type UsageReport, errorText, usageQuality, usageReport, usageSavings, workforceAllocationSave } from "../../api.ts";
  import { CLASSES, MAX_ESCALATIONS, MIN_SAMPLES, type PolicyDraft, byName, classLabel, classTone, degreeName, draftOf, kindName, percent, policyOf, rateTone } from "../../allocation.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { workforce } from "../../stores/workforce.svelte.ts";
  import { tick } from "svelte";
  import { Badge, Button, Callout, Card, Field, Input, Segmented, Select, Stat, Switch } from "../../ui/index.ts";

  /**
   * How models are chosen, and what that cost (ADR-0098, ADR-0099): the policy on the right, and on the left where the money went, how
   * each model did on each kind of work, and where a cheaper class has done as well. It reads the ledger and changes nothing but the
   * policy, which a person saves.
   */
  const policy = $derived(workforce.overview?.settings.allocation);

  let days = $state("7");
  let by = $state<UsageBy>("model");
  let spend = $state<UsageReport | null>(null);
  let quality = $state<QualityRow[]>([]);
  let savings = $state<SavingsReport | null>(null);
  let error = $state("");

  const period = $derived(Number(days));
  const periods = $derived([
    { value: "1", label: t("allocation.period.day") },
    { value: "7", label: t("allocation.period.week") },
    { value: "30", label: t("allocation.period.month") },
  ]);

  // The reports are read again when the period or the grouping changes, and now and then while the screen is open.
  $effect(() => {
    const wanted = { by, period };
    let alive = true;
    let reading = false;
    // Figures of another period are not shown under this period's name while these are read.
    spend = null;
    quality = [];
    savings = null;
    const read = async () => {
      if (reading) return;
      reading = true;
      try {
        const [s, q, v] = await Promise.all([usageReport(wanted.by, wanted.period), usageQuality(wanted.period), usageSavings(wanted.period)]);
        if (!alive) return;
        spend = s;
        quality = q;
        savings = v;
        error = "";
      } catch (e) {
        if (alive) error = errorText(e);
      } finally {
        reading = false;
      }
    };
    void read();
    const timer = setInterval(read, 15000);
    return () => {
      alive = false;
      clearInterval(timer);
    };
  });

  let draft = $state<PolicyDraft>(draftOf(undefined));
  let busy = $state(false);
  // What is saved is what the form shows, until a person edits it.
  let edited = $state(false);
  // The policy as it was when the form was filled, to tell when it changes under a person who is typing.
  let base = $state("");
  const stamp = (p: typeof policy) => JSON.stringify(p ?? null);
  $effect(() => {
    const now = policy;
    if (!edited) {
      draft = draftOf(now);
      base = stamp(now);
    }
  });
  const movedOn = $derived(edited && base !== stamp(policy));
  let form = $state<HTMLElement>();
  const result = $derived(policyOf(draft, policy));
  const problem = $derived("problem" in result ? t(result.problem) : null);
  const classOptions = $derived(CLASSES.map((c) => ({ value: c, label: classLabel(c) })));

  async function save(next = result) {
    if (!("policy" in next) || busy) return;
    busy = true;
    try {
      // Only the policy is written, so a budget or a department changed meanwhile is not put back.
      const saved = await workforceAllocationSave(next.policy);
      toast.ok(t("common.saved"));
      draft = draftOf(saved.allocation);
      base = stamp(saved.allocation);
      edited = false;
      await workforce.refresh();
      // The button that was pressed is off now; the focus goes to the form rather than to the page.
      await tick();
      if (!document.activeElement || document.activeElement === document.body) form?.focus();
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = false;
    }
  }

  function discard() {
    edited = false;
    draft = draftOf(policy);
    base = stamp(policy);
  }

  async function automatic() {
    if (busy) return;
    draft = draftOf(undefined);
    edited = true;
    await save();
  }

  const key = (k: string) => (k === "" ? t("allocation.none") : k);
  const tooFew = (tasks: number) => tasks < MIN_SAMPLES;
  const asked = $derived(spend?.total.calls ?? 0);
  const escalated = $derived(quality.reduce((n, r) => n + r.escalated, 0));
  const tasks = $derived(quality.reduce((n, r) => n + r.tasks, 0));
  const byOptions = $derived(USAGE_BY.map((b) => ({ value: b, label: byName(b) })));
</script>

<div class="grid min-h-0 items-start gap-4 @min-[1100px]:grid-cols-[minmax(0,1fr)_21rem]">
  <div class="flex min-w-0 flex-col gap-4">
    {#if error}
      <Callout tone="err" title={t("allocation.couldNotRead")}>{error}</Callout>
    {/if}
    <div class="tile-grid">
      <Stat icon="dollar" label={t("allocation.stat.spent", { days: period })} value={spend ? fmt.usd2(spend.total.cost_micros) : "—"} detail={t("allocation.stat.calls", { count: asked })} />
      <Stat icon="refresh" label={t("allocation.stat.triedAgain")} value={escalated} detail={t("allocation.stat.ofTasks", { count: tasks })} />
      <Stat icon="target" label={t("allocation.stat.couldSave")} value={savings ? fmt.usd2(savings.saved_micros) : "—"} detail={t("allocation.stat.byEstimate")} />
    </div>

    <Card title={t("allocation.spend")} icon="dollar" padding="none">
      {#snippet actions()}
        <Segmented options={periods} bind:value={days} label={t("allocation.period.label")} />
        <Select bind:value={by} aria-label={t("allocation.group")} class="w-36">
          {#each byOptions as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
        </Select>
      {/snippet}
      {#if !spend}
        <p class="px-4 py-3 text-sm text-muted" role="status">{t("allocation.reading")}</p>
      {:else if spend.rows.length === 0}
        <p class="px-4 py-6 text-sm text-muted">{t("allocation.emptySpend")}</p>
      {:else}
        <table class="w-full text-sm">
          <caption class="sr-only">{t("allocation.spend")}</caption>
          <thead>
            <tr class="border-b border-line-soft text-left text-2xs tracking-wider text-muted uppercase">
              <th scope="col" class="px-4 py-2 font-semibold">{byName(spend.by)}</th>
              <th scope="col" class="px-2 py-2 text-right font-semibold">{t("allocation.col.calls")}</th>
              <th scope="col" class="px-2 py-2 text-right font-semibold">{t("allocation.col.tokens")}</th>
              <th scope="col" class="px-2 py-2 text-right font-semibold">{t("allocation.col.cost")}</th>
              <th scope="col" class="px-4 py-2 text-right font-semibold">{t("allocation.col.share")}</th>
            </tr>
          </thead>
          <tbody>
            {#each spend.rows as row (row.key)}
              <tr class="border-b border-line-soft last:border-b-0">
                <th scope="row" class="px-4 py-2 text-left font-normal break-all {spend.by === 'model' ? 'font-mono text-xs' : ''}">{key(row.key)}{#if row.approximate}<span class="ml-1 text-muted" aria-hidden="true">~</span><span class="sr-only"> ({t("allocation.approximate")})</span>{/if}</th>
                <td class="px-2 py-2 text-right tabular-nums">{fmt.number(row.calls)}</td>
                <td class="px-2 py-2 text-right text-muted tabular-nums">{fmt.number(row.input_tokens + row.output_tokens)}</td>
                <td class="px-2 py-2 text-right tabular-nums">{fmt.usd(row.cost_micros)}</td>
                <td class="px-4 py-2 text-right text-muted tabular-nums">{percent(row.share)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
        {#if spend.total.approximate}<p class="border-t border-line-soft px-4 py-2 text-xs text-muted">{t("allocation.totalLowerBound")}</p>{/if}
      {/if}
    </Card>

    <Card title={t("allocation.quality")} icon="check-circle" padding="none">
      {#snippet actions()}<span class="text-xs text-muted">{t("allocation.qualityNote")}</span>{/snippet}
      {#if quality.length === 0}
        <p class="px-4 py-6 text-sm text-muted">{t("allocation.emptyQuality")}</p>
      {:else}
        <table class="w-full text-sm">
          <caption class="sr-only">{t("allocation.quality")}</caption>
          <thead>
            <tr class="border-b border-line-soft text-left text-2xs tracking-wider text-muted uppercase">
              <th scope="col" class="px-4 py-2 font-semibold">{t("allocation.col.model")}</th>
              <th scope="col" class="px-2 py-2 font-semibold">{t("allocation.col.kind")}</th>
              <th scope="col" class="px-2 py-2 text-right font-semibold">{t("allocation.col.tasks")}</th>
              <th scope="col" class="px-2 py-2 text-right font-semibold">{t("allocation.col.firstTry")}</th>
              <th scope="col" class="px-2 py-2 text-right font-semibold">{t("allocation.col.steppedUp")}</th>
              <th scope="col" class="px-4 py-2 text-right font-semibold">{t("allocation.col.costATask")}</th>
            </tr>
          </thead>
          <tbody>
            {#each quality as row (row.model + row.kind)}
              <tr class="border-b border-line-soft last:border-b-0">
                <th scope="row" class="px-4 py-2 text-left font-mono text-xs font-normal break-all">{row.model}</th>
                <td class="px-2 py-2">{kindName(row.kind)}</td>
                <td class="px-2 py-2 text-right tabular-nums">{row.tasks}</td>
                <td class="px-2 py-2 text-right">
                  {#if tooFew(row.tasks)}<span class="text-xs text-muted">{t("allocation.tooFew")}</span>{:else}<Badge tone={rateTone(row.rate)}>{percent(row.rate)}</Badge>{/if}
                </td>
                <td class="px-2 py-2 text-right tabular-nums">{row.escalated}</td>
                <td class="px-4 py-2 text-right tabular-nums">{fmt.usd(row.avg_cost_micros)}</td>
              </tr>
            {/each}
          </tbody>
        </table>
      {/if}
    </Card>

    {#if savings && savings.savings.length > 0}
      <Callout tone="info" icon="sparkles" quiet title={t("allocation.savings.title", { amount: fmt.usd2(savings.saved_micros) })}>
        <ul class="flex flex-col gap-1">
          {#each savings.savings.slice(0, 4) as s (s.kind + s.complexity + s.from)}
            <li>{t("allocation.savings.line", { kind: kindName(s.kind), difficulty: degreeName(s.complexity), to: classLabel(s.to), from: classLabel(s.from), rate: percent(s.rate), measured: s.measured })}</li>
          {/each}
        </ul>
        <p class="mt-2 text-sm text-muted">{t("allocation.savings.note")}</p>
      </Callout>
    {/if}
  </div>

  <Card title={t("allocation.policy.title")} icon="sliders">
    {#snippet actions()}<Switch bind:checked={draft.enabled} onchange={() => (edited = true)} aria-label={t("allocation.policy.enabled")} />{/snippet}
    <div class="flex flex-col gap-4 outline-none" bind:this={form} tabindex="-1">
      <p class="text-sm text-muted">{t("allocation.policy.intro")}</p>
      <Field label={t("allocation.policy.maxClass")} hint={t("allocation.policy.maxClassHint")}>
        {#snippet children({ id, describedby })}
          <Select {id} aria-describedby={describedby} bind:value={draft.maxClass} onchange={() => (edited = true)} disabled={!draft.enabled}>
            {#each classOptions as option (option.value)}<option value={option.value}>{option.label}</option>{/each}
          </Select>
        {/snippet}
      </Field>
      <Field label={t("allocation.policy.cap")} hint={t("allocation.policy.capHint")}>
        {#snippet children({ id, describedby })}<Input {id} aria-describedby={describedby} aria-invalid={problem === t("allocation.problem.cap") || undefined} bind:value={draft.cap} oninput={() => (edited = true)} placeholder={t("allocation.policy.noCap")} disabled={!draft.enabled} />{/snippet}
      </Field>
      <div class="flex items-start justify-between gap-3">
        <span><span class="block text-sm font-medium">{t("allocation.policy.escalation")}</span><span id="allocation-escalation-hint" class="block text-xs text-muted">{t("allocation.policy.escalationHint")}</span></span>
        <Switch bind:checked={draft.escalation} onchange={() => (edited = true)} disabled={!draft.enabled} aria-label={t("allocation.policy.escalation")} aria-describedby="allocation-escalation-hint" />
      </div>
      <Field label={t("allocation.policy.tries", { max: MAX_ESCALATIONS })}>
        {#snippet children({ id })}<Input {id} aria-invalid={problem === t("allocation.problem.tries") || undefined} bind:value={draft.maxEscalations} oninput={() => (edited = true)} inputmode="numeric" disabled={!draft.enabled || !draft.escalation} />{/snippet}
      </Field>
      <fieldset class="flex flex-col gap-2" disabled={!draft.enabled}>
        <legend class="mb-1 text-2xs font-semibold tracking-wider text-muted uppercase">{t("allocation.policy.models")}</legend>
        {#each CLASSES as c (c)}
          <Field label={classLabel(c)}>
            {#snippet children({ id })}<Input {id} mono aria-invalid={problem === t("allocation.problem.twoClasses") || undefined} bind:value={draft.models[c]} oninput={() => (edited = true)} placeholder={t("allocation.policy.automatic")} />{/snippet}
          </Field>
        {/each}
        <p class="text-xs text-muted">{t("allocation.policy.modelsHint")}</p>
      </fieldset>
      {#if problem}<p class="text-xs text-err" role="alert">{problem}</p>{/if}
      {#if movedOn}
        <Callout tone="warn" quiet>
          {t("allocation.policy.changedElsewhere")}
          {#snippet actions()}<Button variant="secondary" size="sm" onclick={discard}>{t("allocation.policy.discard")}</Button>{/snippet}
        </Callout>
      {/if}
      <div class="flex flex-wrap gap-2">
        <Button variant="primary" size="sm" disabled={!edited || !!problem} onclick={() => save()}>{t("common.save")}</Button>
        <Button variant="ghost" size="sm" onclick={automatic}>{t("allocation.policy.backToAutomatic")}</Button>
      </div>
      <Badge tone={classTone(draft.maxClass)} class="self-start">{t("allocation.policy.reach", { class: classLabel(draft.maxClass) })}</Badge>
    </div>
  </Card>
</div>
