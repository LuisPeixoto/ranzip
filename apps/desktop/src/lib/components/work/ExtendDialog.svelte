<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import type { Envelope } from "../../api.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { shortHash } from "../../plan.ts";
  import { changeLabel, envelopeChanges, modeLook, modeOf, oneLine } from "../../work.ts";
  import { Badge, Button, Callout, Field, Icon, Input, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** Widen the envelope of a piece of work: the limits it will have, compared with what it has. Only a person does it, and it counts
   * from the next round. A limit cannot go below what was already used; what no envelope covers still asks. */
  let {
    open = $bindable(false),
    id,
    title,
    envelope,
    hash,
    why,
    used,
  }: {
    open?: boolean;
    id: string;
    title: string;
    envelope: Envelope;
    hash: string;
    /** Why it is asked: what is spent, in the work's own state. */
    why: string | null;
    used: { cost_micros: number; active_ms: number; rounds: number };
  } = $props();

  const asDollars = (micros: number) => String(Math.round(micros / 10_000) / 100);
  let money = $state("");
  let time = $state("");
  let rounds = $state("");
  // Each time it opens, it starts from a little more than what the work has.
  onOpen(() => open, () => {
    money = asDollars(envelope.max_cost_micros + Math.max(1_000_000, Math.round(envelope.max_cost_micros / 2)));
    time = String(envelope.max_active_minutes);
    rounds = String(envelope.max_rounds + Math.max(1, Math.ceil(envelope.max_rounds / 2)));
  });

  const next = $derived.by((): Envelope | null => {
    const m = Number(money);
    const n = Number(time);
    const r = Number(rounds);
    if (![m, n, r].every((x) => Number.isFinite(x)) || m <= 0 || n <= 0 || r <= 0) return null;
    return { ...envelope, max_cost_micros: Math.round(m * 1_000_000), max_active_minutes: Math.round(n), max_rounds: Math.round(r) };
  });
  const lowest = $derived({ money: used.cost_micros, minutes: Math.ceil(used.active_ms / 60_000), rounds: used.rounds });
  const error = $derived.by(() => {
    if (!next) return t("work.extend.notNumbers");
    if (next.max_cost_micros < lowest.money || next.max_active_minutes < lowest.minutes || next.max_rounds < lowest.rounds) return t("work.extend.belowUsed");
    if (next.max_cost_micros === envelope.max_cost_micros && next.max_active_minutes === envelope.max_active_minutes && next.max_rounds === envelope.max_rounds) return t("work.extend.nothingChanged");
    return null;
  });
  const changes = $derived(next ? envelopeChanges(envelope, next) : []);
  // Widening changes limits only: the mode, the crew and the outbox stay as they were approved, and the person sees them here.
  const look = $derived(modeLook(modeOf(envelope)));

  async function widen() {
    if (!next || error) return;
    const ok = await work.extend(id, next, t("work.extend.done"));
    if (ok) open = false;
  }
</script>

<Modal bind:open title={t("work.extend.title", { title: oneLine(title) })} icon="shield" size="lg">
  <div class="flex flex-col gap-3.5">
    {#if why}<Callout tone="warn" title={why} />{/if}
    <div class="grid grid-cols-3 gap-3">
      <Field label={t("work.extend.money")}>{#snippet children({ id: fieldId, describedby })}<Input id={fieldId} aria-describedby={describedby} type="number" min="0" step="0.5" bind:value={money} />{/snippet}</Field>
      <Field label={t("work.extend.minutes")}>{#snippet children({ id: fieldId, describedby })}<Input id={fieldId} aria-describedby={describedby} type="number" min="1" step="5" bind:value={time} />{/snippet}</Field>
      <Field label={t("work.extend.rounds")}>{#snippet children({ id: fieldId, describedby })}<Input id={fieldId} aria-describedby={describedby} type="number" min="1" step="1" bind:value={rounds} />{/snippet}</Field>
    </div>
    {#if error}<p class="text-xs text-err" role="alert">{error}</p>{/if}
    <dl class="divide-y divide-line-soft border-t border-line-soft text-sm">
      {#each changes as c (c.key)}
        <div class="grid grid-cols-[8rem_1fr] gap-3 py-2">
          <dt class="text-xs text-muted">{changeLabel(c.key)}</dt>
          <dd class="min-w-0 break-words">
            {#if c.changed}
              <span class="inline-flex flex-wrap items-center gap-2"><span class="text-muted tabular-nums">{c.from}</span><Icon name="arrow-right" size={13} class="text-faint" /><b class={c.grew ? "text-warn tabular-nums" : "tabular-nums"}>{c.to}</b></span>
            {:else}
              <span class="text-muted">{t("work.change.unchanged", { value: c.to })}</span>
            {/if}
          </dd>
        </div>
      {/each}
    </dl>
    <p class="flex flex-wrap items-center gap-x-2 gap-y-1 text-sm"><span class="text-xs text-muted">{t("work.envelope.mode")}</span><Badge tone={look.tone}><Icon name={look.icon} size={12} />{look.name}</Badge><span class="min-w-0 break-words text-muted">{look.text}</span></p>
    <p class="text-sm leading-relaxed text-muted">{t("work.extend.consequence")}</p>
    <p class="mono text-xs text-faint">{t("work.extend.fingerprint", { hash: shortHash(hash) })}</p>
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("work.notNow")}</Button>
    <Button variant="primary" icon="sliders" disabled={!!error || work.busy} onclick={widen}>{t("work.envelope.widen")}</Button>
  {/snippet}
</Modal>
