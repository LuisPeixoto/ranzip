<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { allowanceDefault, errorText } from "../../api.ts";
  import { ACCESS_FAMILIES, LIMITS, OUTBOX_KINDS, type AllowanceForm, type FormErrors, accessChoices, addHost, outboxChoices, readForm, sameAllowance, toForm, toggled } from "../../allowance.ts";
  import { settingsStore } from "../../stores/appSettings.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Card, Checkbox, Field, IconButton, Input, Skeleton, ToggleRow } from "../../ui/index.ts";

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

    <div class="card-columns">
      <Card title={t("allowance.limits")} icon="gauge">
        <div class="grid grid-cols-[repeat(auto-fit,minmax(10rem,1fr))] items-start gap-4">
          <Field label={t("allowance.money")} hint={t("allowance.moneyHint", { max: fmt.usd(LIMITS.maxCostMicros) })} error={errors.money}>
            {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} invalid={f.invalid} inputmode="decimal" bind:value={form!.money} />{/snippet}
          </Field>
          <Field label={t("allowance.minutes")} hint={t("allowance.minutesHint")} error={errors.minutes}>
            {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} invalid={f.invalid} inputmode="numeric" bind:value={form!.minutes} />{/snippet}
          </Field>
          <Field label={t("allowance.rounds")} hint={t("allowance.roundsHint")} error={errors.rounds}>
            {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} invalid={f.invalid} inputmode="numeric" bind:value={form!.rounds} />{/snippet}
          </Field>
          <Field label={t("allowance.agents")} hint={t("allowance.agentsHint")} error={errors.agents}>
            {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} invalid={f.invalid} inputmode="numeric" bind:value={form!.agents} />{/snippet}
          </Field>
          <Field label={t("allowance.disk")} hint={t("allowance.diskHint")} error={errors.disk}>
            {#snippet children(f)}<Input id={f.id} aria-describedby={f.describedby} invalid={f.invalid} inputmode="numeric" bind:value={form!.disk}>{#snippet trailing()}<span class="text-xs text-muted">{t("allowance.megabytes")}</span>{/snippet}</Input>{/snippet}
          </Field>
        </div>
      </Card>

      <Card title={t("allowance.accessTitle")} icon="lock">
        <p class="mb-3 text-sm text-muted">{t("allowance.accessIntro")}</p>
        <fieldset class="m-0 min-w-0 border-0 p-0" aria-describedby={errors.access ? "allowance-access-error" : undefined}>
          <legend class="sr-only">{t("allowance.accessTitle")}</legend>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-x-4 gap-y-3">
            {#each access as c (c.value)}
              <Checkbox checked={form.access.includes(c.value)} description={c.hint} onchange={(e) => (form!.access = toggled(form!.access, c.value, e.currentTarget.checked, ACCESS_FAMILIES))}>{c.label}</Checkbox>
            {/each}
          </div>
        </fieldset>
        {#if errors.access}<p id="allowance-access-error" class="mt-2 text-xs text-err" role="alert">{errors.access}</p>{/if}
      </Card>

      <Card title={t("allowance.outboxTitle")} icon="send">
        <p class="mb-3 text-sm text-muted">{t("allowance.outboxIntro")}</p>
        <fieldset class="m-0 min-w-0 border-0 p-0" aria-describedby={errors.outbox ? "allowance-outbox-error" : undefined}>
          <legend class="sr-only">{t("allowance.outboxTitle")}</legend>
          <div class="grid grid-cols-[repeat(auto-fill,minmax(13rem,1fr))] gap-x-4 gap-y-3">
            {#each outbox as c (c.value)}
              <Checkbox checked={form.outbox.includes(c.value)} description={c.hint} onchange={(e) => (form!.outbox = toggled(form!.outbox, c.value, e.currentTarget.checked, OUTBOX_KINDS))}>{c.label}</Checkbox>
            {/each}
          </div>
        </fieldset>
        {#if errors.outbox}<p id="allowance-outbox-error" class="mt-2 text-xs text-err" role="alert">{errors.outbox}</p>{/if}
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
