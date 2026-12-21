<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { allowanceDefault, errorText } from "../../api.ts";
  import { ACCESS_FAMILIES, LIMITS, OUTBOX_KINDS, type AllowanceForm, type FormErrors, accessChoices, addHost, outboxChoices, readForm, sameAllowance, toForm, toggled } from "../../allowance.ts";
  import { numberField, parseNumber } from "../../numbers.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Card, Chip, ChipChoice, Field, IconButton, Input, NumberStepper, Skeleton, ToggleRow } from "../../ui/index.ts";

  /**
   * The ceiling a person sets once (ADR-0103): how far any envelope may go. A plan, an extension or a hand-made envelope that goes past it
   * is refused before anyone is asked; what fits inside it asks nobody again. Nothing is saved until Save, and the program refuses
   * nonsense with a sentence, shown here as it is.
   */
  let form = $state<AllowanceForm | null>(null);
  let seeded = $state(false);
  let hostText = $state("");
  let hostError = $state<string | null>(null);
  let refused = $state<string | null>(null);
  let saving = $state(false);
  let resetting = $state(false);
  let loadFailed = $state(false);

  const saved = $derived(settingsStore.value?.allowance ?? null);

  // The form starts from what is saved, or from the starting values when nothing is, and is not touched by a later read.
  $effect(() => {
    void settingsStore.load();
  });
  $effect(() => {
    const value = settingsStore.value;
    if (!value || seeded) return;
    seeded = true;
    if (value.allowance) {
      form = toForm(value.allowance);
      return;
    }
    void allowanceDefault().then(
      (found) => (form = toForm(found)),
      () => (loadFailed = true),
    );
  });

  const read = $derived(form ? readForm(form) : null);
  const errors: FormErrors = $derived(read && read.errors ? read.errors : {});
  const changed = $derived(read !== null && read.allowance !== null && !sameAllowance(read.allowance, saved));
  const access = accessChoices();
  const SUGGESTED_HOSTS = ["github.com", "registry.npmjs.org", "pypi.org", "static.crates.io", "docs.rs"];
  const money = $derived.by(() => {
    const n = form ? parseNumber(form.money) : null;
    return n === null || Number.isNaN(n) ? null : n;
  });
  const moneyChoices = [1, 5, 10, 25].map((n) => ({ value: String(n), label: fmt.usd(n * 1_000_000) }));
  const limits = [
    { field: "minutes", label: t("allowance.minutes"), hint: t("allowance.minutesHint"), min: 15, max: LIMITS.maxActiveMinutes, step: 15, format: (n: number) => fmt.number(n) },
    { field: "rounds", label: t("allowance.rounds"), hint: t("allowance.roundsHint"), min: 1, max: LIMITS.maxRounds, step: 1, format: (n: number) => fmt.number(n) },
    { field: "agents", label: t("allowance.agents"), hint: t("allowance.agentsHint"), min: 1, max: LIMITS.maxAgents, step: 1, format: (n: number) => fmt.number(n) },
    { field: "disk", label: t("allowance.disk"), hint: t("allowance.diskHint"), min: LIMITS.minDiskMb, max: LIMITS.maxDiskMb, step: 256, format: (n: number) => `${fmt.number(n)} ${t("allowance.megabytes")}` },
  ] as const;

  // Ready sets of access. "Recommended" is what the program starts with.
  let recommended = $state<string[]>([]);
  $effect(() => {
    void allowanceDefault().then((found) => (recommended = [...found.access]), () => undefined);
  });
  const sets = $derived<Record<string, readonly string[]>>({ read: ["read"], recommended, all: ACCESS_FAMILIES });
  const presets = [
    { value: "read", label: t("allowance.preset.read") },
    { value: "recommended", label: t("allowance.preset.recommended") },
    { value: "all", label: t("allowance.preset.all") },
  ];
  const preset = $derived(
    Object.entries(sets).find(([, set]) => set.length === form?.access.length && set.every((f) => form?.access.includes(f)))?.[0] ?? "",
  );
  function choosePreset(value: string) {
    if (form) form.access = [...(sets[value] ?? [])];
  }
  const outbox = outboxChoices();

  function addTypedHost() {
    if (!form) return;
    const next = addHost(form.hosts, hostText);
    hostError = next.error;
    if (next.error === null) {
      form.hosts = next.hosts;
      hostText = "";
    }
  }

  async function reset() {
    resetting = true;
    refused = null;
    try {
      form = toForm(await allowanceDefault());
      hostError = null;
    } catch (e) {
      refused = errorText(e);
    } finally {
      resetting = false;
    }
  }

  async function save() {
    if (!read || !read.allowance) return;
    const next = read.allowance;
    saving = true;
    refused = null;
    try {
      await settingsStore.save((s) => ({ ...s, allowance: next }));
      toast.ok(t("allowance.saved"));
    } catch (e) {
      // The program says what to change: it is shown beside the form, as it said it.
      refused = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<div class="flex flex-col gap-4">
  {#if loadFailed || settingsStore.error}
    <Callout tone="err" title={t("allowance.loadFailed")}>{settingsStore.error ? errorText(settingsStore.error) : ""}</Callout>
  {:else if !form}
    <div class="flex flex-col gap-3" aria-busy="true"><Skeleton class="h-24 w-full" /><Skeleton class="h-40 w-full" /></div>
  {:else}
    <p class="max-w-prose text-base text-muted">{t("allowance.intro")}</p>
    {#if saved === null}
      <Callout tone="info" title={t("allowance.noneSaved")}>{t("allowance.noneSavedText")}</Callout>
    {/if}

    <div class="flex max-w-3xl flex-col gap-4">
      <Card title={t("allowance.limits")} icon="gauge">
        <p class="mb-2 text-base font-medium">{t("allowance.money")}</p>
        <div class="flex flex-wrap items-center gap-2.5">
          <ChipChoice label={t("allowance.money")} options={moneyChoices} value={money === null ? "" : String(money)} onchange={(v) => (form!.money = numberField(Number(v)))} />
          <NumberStepper label={t("allowance.money")} min={0.5} max={LIMITS.maxCostMicros / 1_000_000} step={0.5} format={(n) => fmt.usd(n * 1_000_000)} bind:value={() => money ?? 0, (n) => (form!.money = numberField(n))} />
        </div>
        <p class="mt-1.5 text-sm text-muted">{t("allowance.moneyHint", { max: fmt.usd(LIMITS.maxCostMicros) })}</p>
        {#if errors.money}<p class="mt-1.5 text-xs text-err" role="alert">{errors.money}</p>{/if}
        <div class="mt-4 flex flex-col divide-y divide-line-soft">
          {#each limits as l (l.field)}
            <div class="flex flex-wrap items-center gap-3 py-2.5">
              <div class="min-w-0 flex-1 basis-56">
                <p class="text-base font-medium">{l.label}</p>
                <p class="text-sm text-muted">{l.hint}</p>
                {#if errors[l.field]}<p class="text-xs text-err" role="alert">{errors[l.field]}</p>{/if}
              </div>
              <NumberStepper label={l.label} min={l.min} max={l.max} step={l.step} format={l.format} bind:value={() => Number(form![l.field]) || l.min, (n) => (form![l.field] = String(n))} />
            </div>
          {/each}
        </div>
      </Card>

      <Card title={t("allowance.accessTitle")} icon="lock">
        <p class="mb-3 text-sm text-muted">{t("allowance.accessIntro")}</p>
        <div class="mb-3 flex flex-wrap items-center gap-2">
          <ChipChoice label={t("allowance.presets")} options={presets} value={preset} onchange={choosePreset} />
        </div>
        <fieldset class="m-0 min-w-0 border-0 p-0" aria-describedby={errors.access ? "allowance-access-error" : undefined}>
          <legend class="sr-only">{t("allowance.accessTitle")}</legend>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(17rem,1fr))] gap-x-2">
            {#each access as c (c.value)}
              <ToggleRow class="px-0" label={c.label} description={c.hint} checked={form.access.includes(c.value)} onchange={(on) => (form!.access = toggled(form!.access, c.value, on, ACCESS_FAMILIES))} />
            {/each}
          </div>
        </fieldset>
        {#if errors.access}<p id="allowance-access-error" class="mt-2 text-xs text-err" role="alert">{errors.access}</p>{/if}
      </Card>

      <Card title={t("allowance.outboxTitle")} icon="send">
        <p class="mb-3 text-sm text-muted">{t("allowance.outboxIntro")}</p>
        <div class="flex flex-wrap gap-2" role="group" aria-label={t("allowance.outboxTitle")}>
          {#each outbox as c (c.value)}
            <Chip selected={form.outbox.includes(c.value)} onclick={() => (form!.outbox = toggled(form!.outbox, c.value, !form!.outbox.includes(c.value), OUTBOX_KINDS))}>{c.label}</Chip>
          {/each}
        </div>
        {#if errors.outbox}<p class="mt-2 text-xs text-err" role="alert">{errors.outbox}</p>{/if}
      </Card>

      <Card title={t("allowance.webTitle")} icon="globe">
        <p class="mb-3 text-sm text-muted">{t("allowance.webIntro")}</p>
        <form
          class="flex items-start gap-2"
          onsubmit={(e) => {
            e.preventDefault();
            addTypedHost();
          }}
        >
          <div class="min-w-0 flex-1">
            <Field label={t("allowance.host.label")} hint={t("allowance.host.hint")} error={hostError}>
              {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} invalid={f.invalid} mono bind:value={hostText} placeholder="docs.rs" autocomplete="off" spellcheck={false} />{/snippet}
            </Field>
          </div>
          <Button type="submit" icon="plus" class="mt-6 shrink-0">{t("allowance.host.add")}</Button>
        </form>
        {#if errors.hosts}<p class="mt-2 text-xs text-err" role="alert">{errors.hosts}</p>{/if}
        <div class="mt-3 flex flex-wrap items-center gap-2">
          <span class="text-sm text-muted">{t("allowance.host.suggestions")}</span>
          {#each SUGGESTED_HOSTS.filter((h) => !form!.hosts.includes(h)) as host (host)}
            <Button size="sm" icon="plus" onclick={() => (form!.hosts = addHost(form!.hosts, host).hosts)}><span class="mono">{host}</span></Button>
          {/each}
        </div>
        {#if form.hosts.length === 0}
          <p class="mt-3 text-sm text-muted">{t("allowance.host.none")}</p>
        {:else}
          <ul class="mt-3 flex flex-wrap gap-2" aria-label={t("allowance.webTitle")}>
            {#each form.hosts as host (host)}
              <li class="inline-flex h-6.5 items-center gap-1 rounded-full border border-line bg-panel pr-1 pl-2.5 text-sm">
                <span class="mono break-all">{host}</span>
                <IconButton icon="x" size="sm" variant="ghost" label={t("allowance.host.remove", { host })} onclick={() => (form!.hosts = form!.hosts.filter((h) => h !== host))} />
              </li>
            {/each}
          </ul>
        {/if}
        <div class="mt-4 -mx-4 border-t border-line-soft pt-1">
          <ToggleRow label={t("allowance.fetch")} description={t("allowance.fetchHint")} bind:checked={form.fetch} />
        </div>
      </Card>
    </div>

    {#if refused}<Callout tone="err" title={t("allowance.refused")}><p class="break-words">{refused}</p></Callout>{/if}

    <div class="flex flex-wrap items-center justify-end gap-3">
      <p class="min-w-0 flex-1 basis-48 text-sm text-muted" aria-live="polite">{#if changed}{t("allowance.unsaved")}{:else if saved !== null}{t("allowance.upToDate")}{/if}</p>
      <Button icon="refresh" disabled={resetting || saving} loading={resetting} onclick={() => void reset()}>{t("allowance.reset")}</Button>
      <Button variant="primary" disabled={!changed || saving} loading={saving} onclick={() => void save()}>{t("common.save")}</Button>
    </div>
  {/if}
</div>
