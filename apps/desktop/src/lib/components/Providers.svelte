<script lang="ts">
  import { type Key, fmt, t } from "../i18n/index.ts";
  import { keyLabel, keyTone } from "../format.ts";
  import { type OfferKind, type PickKind, modelPicks, providerOffers } from "../choices.ts";
  import Embeddings from "./Embeddings.svelte";
  import { store } from "../stores/runs.svelte.ts";
  import { onMount, type Snippet } from "svelte";
  import { type ProviderModel, type ProviderRemoval, type ProviderRow, errorText, listProviderModels, openExternal, providerRemoval, removeProvider, setDefaultModel, setLocalOnly, setModelEnabled, setProviderEnabled } from "../api.ts";
  import { providerSummary } from "../deletion.ts";
  import { providerAccounts } from "../stores/providers.svelte.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import { Badge, Button, Callout, Card, Chip, Field, Icon, Input, Modal, Page, PageHeader, Select, Switch } from "../ui/index.ts";
  import { modelOptions } from "./assistant/AssistantModelOptions.svelte";
  import ConfirmDelete from "../ui/ConfirmDelete.svelte";
  import AccountsCard from "./providers/AccountsCard.svelte";
  import CatalogueUpdate from "./providers/CatalogueUpdate.svelte";
  import ConnectProvider from "./providers/ConnectProvider.svelte";
  import LocalServers from "./providers/LocalServers.svelte";

  // The typed key lives only in this field until it is sent to the keychain, then it is cleared.
  let drafts = $state<Record<string, string>>({});
  // The key field shows when there is no key, or when a person asks to change the saved one.
  let changing = $state<string | null>(null);
  let removing = $state<string | null>(null);
  let confirmOpen = $state(false);

  async function save(name: string) {
    const key = drafts[name] ?? "";
    if (!key.trim()) return;
    if (await store.saveKey(name, key)) {
      drafts[name] = "";
      changing = null;
    }
  }

  function askRemove(name: string) {
    removing = name;
    confirmOpen = true;
  }

  async function remove() {
    const name = removing;
    confirmOpen = false;
    if (name) await store.deleteKey(name);
  }

  import { agents } from "../stores/agents.svelte.ts";
  import { noAi, providerName } from "../newRun.ts";

  let connecting = $state(false);
  let updating = $state(false);
  let providerModels = $state<ProviderModel[]>([]);
  let changeError = $state<string | null>(null);

  onMount(() => providerAccounts.open());

  let picked = $state<string | null>(null);
  const current = $derived(store.providers.find((p) => p.name === picked) ?? store.providers[0]);
  $effect(() => {
    const name = current?.name;
    if (!name) return;
    listProviderModels(name)
      .then((rows) => (providerModels = rows))
      .catch(() => (providerModels = []));
  });

  async function change(work: () => Promise<void>) {
    try {
      await work();
      await providerAccounts.changed();
      changeError = null;
    } catch (e) {
      changeError = errorText(e);
    }
  }
  // What is about to be removed, and what that takes with it.
  let leaving = $state<{ name: string; summary: ReturnType<typeof providerSummary> } | null>(null);
  let leaveOpen = $state(false);
  let leaveBusy = $state(false);

  async function askLeave(name: string) {
    try {
      const removal: ProviderRemoval = await providerRemoval(name);
      leaving = { name, summary: providerSummary(removal) };
      leaveOpen = true;
      changeError = null;
    } catch (e) {
      changeError = errorText(e);
    }
  }

  async function leave() {
    const name = leaving?.name;
    if (!name) return;
    leaveBusy = true;
    try {
      await removeProvider(name);
      toast.ok(t("providers.removed", { name: providerName(name) }));
      changeError = null;
      picked = null;
    } catch (e) {
      changeError = errorText(e);
    } finally {
      // Some of it may be gone even when the removal failed, so what is shown is read again either way.
      await providerAccounts.changed();
      leaveBusy = false;
      leaveOpen = false;
    }
  }

  const toggleModel = (provider: string, m: ProviderModel) =>
    change(async () => {
      await setModelEnabled(provider, m.id, !m.enabled);
      m.enabled = !m.enabled;
    });
  // Only what the data says: a highlight is for the models the program can use now.
  const picks = $derived(modelPicks(store.models?.models ?? []));
  const HIGHLIGHT: Record<PickKind, Key> = { free: "pickers.model.free", cheap: "pickers.model.cheap", capable: "pickers.model.capable", local: "pickers.model.local" };
  const known = (reference: string) => store.models?.models.find((m) => m.reference === reference);
  const unpriced = $derived(!current?.local && providerModels.some((m) => m.input_price === null || m.output_price === null));
  const modelCount = (provider: string) => (store.models?.models ?? []).filter((m) => m.reference.startsWith(`${provider}/`)).length;
  const usedBy = (reference: string) => agents.cards.filter((c) => c.default_model === reference).length;
  const contextText = (tokens: number) => (tokens >= 1_000_000 ? `${tokens / 1_000_000}M` : `${Math.round(tokens / 1000)}k`);

  // What `default` means: what was chosen here, or else what the program takes by itself (an Anthropic key).
  const effective = $derived(store.models && "Ok" in store.models.default ? store.models.default.Ok : "");
  const chosenDefault = $derived(store.models?.aliases.includes("default") ? effective : "");

  const demoOnly = $derived(store.models ? noAi("Ok" in store.models.default ? store.models.default.Ok : null, store.models.models) : false);
  const ABOUT: Record<string, Key> = { anthropic: "providers.about.anthropic", openai: "providers.about.openai", gemini: "providers.about.gemini", ollama: "providers.about.ollama" };
  const about = (p: ProviderRow) => t(ABOUT[p.name] ?? (p.local ? "providers.about.local" : "providers.about.cloud"));
  // Where a key is made, for the services whose page is known.
  const KEY_PAGES: Record<string, string> = {
    anthropic: "https://console.anthropic.com/settings/keys",
    openai: "https://platform.openai.com/api-keys",
    gemini: "https://aistudio.google.com/apikey",
  };
  const connected = (p: ProviderRow) => p.key === "present" || (p.key === "not_needed" && !p.local);

  function connectOrManage(p: ProviderRow) {
    picked = p.name;
    if (p.local) void store.check(p.name);
  }

  async function testAndConnect(name: string) {
    const key = drafts[name] ?? "";
    if (!key.trim() || !(await store.saveKey(name, key))) return;
    drafts[name] = "";
    changing = null;
    await store.check(name);
  }

  const offers = $derived(providerOffers(providerModels.map((m) => ({ ...m, tier: known(`${current?.name}/${m.id}`)?.tier ?? 0 }))));
  const dearest = $derived(Math.max(...offers.map((o) => o.model.output_price ?? 0), 0));
  const OFFER: Record<OfferKind, { name: Key; use: Key }> = {
    fast: { name: "providers.offer.fast", use: "providers.offer.fastUse" },
    balanced: { name: "providers.offer.balanced", use: "providers.offer.balancedUse" },
    capable: { name: "providers.offer.capable", use: "providers.offer.capableUse" },
  };
  let allModels = $state(false);
</script>

{#snippet variants(names: string[])}
  {#each names.slice(0, 4) as v (v)}<Chip><span class="mono">#{v}</span></Chip>{/each}
{/snippet}

{#snippet disclosure(icon: string, title: string, hint: string, body: Snippet)}
  <details class="group border-t border-line-soft first:border-t-0">
    <summary class="flex cursor-pointer list-none items-center gap-3 px-5 py-4 hover:bg-hover">
      <Icon name={icon} size={16} class="text-muted" />
      <span class="min-w-0 flex-1"><span class="block text-md font-semibold">{title}</span><span class="block text-sm text-muted">{hint}</span></span>
      <Icon name="chevron-right" size={16} class="text-faint transition duration-150 group-open:rotate-90" />
    </summary>
    <div class="px-5 pb-5">{@render body()}</div>
  </details>
{/snippet}

<Page>
  <PageHeader title={t("providers.choose")} subtitle={demoOnly ? t("providers.chooseHintDemo") : t("providers.chooseHint")}>
    {#snippet actions()}
      <Button icon="plus" onclick={() => (connecting = true)}>{t("providers.other")}</Button>
    {/snippet}
  </PageHeader>

  {#if store.error}<Callout tone="err" class="mb-4">{store.error}</Callout>{/if}
  {#if changeError}<Callout tone="err" class="mb-4">{changeError}</Callout>{/if}
  {#if providerAccounts.error}<Callout tone="err" class="mb-4">{providerAccounts.error}</Callout>{/if}

  <div class="space-y-6">
    <ul class="grid gap-3 sm:grid-cols-2 xl:grid-cols-4" aria-label={t("providers.providers")}>
      {#each store.providers as p (p.name)}
        {@const on = current?.name === p.name}
        <li class="flex flex-col gap-3 rounded-2xl border bg-panel p-5 transition duration-150 {on ? 'border-accent-ink ring-2 ring-accent-soft' : 'border-line hover:border-line-strong'}">
          <button type="button" aria-pressed={on} onclick={() => (picked = p.name)} class="flex flex-1 flex-col gap-3 text-left">
            <span class="flex items-center gap-3">
              <span class="grid size-11 shrink-0 place-items-center rounded-xl bg-hover text-lg font-semibold" aria-hidden="true">{providerName(p.name).slice(0, 1)}</span>
              <span class="min-w-0">
                <span class="block truncate text-lg font-semibold">{providerName(p.name)}</span>
                <span class="block text-sm text-muted">{p.local ? t("pickers.model.local") : t("providers.modelCount", { count: modelCount(p.name) })}</span>
              </span>
            </span>
            <span class="text-base text-muted">{about(p)}</span>
          </button>
          {#if connected(p)}
            <span class="flex h-8 items-center justify-center gap-1.5 text-sm font-semibold text-ok"><Icon name="check" size={14} />{t("providers.connected")}</span>
          {:else}
            <Button class="w-full" onclick={() => connectOrManage(p)}>{p.local ? t("providers.lookHere") : t("home.setup.connect")}</Button>
          {/if}
        </li>
      {/each}
    </ul>

    {#if !current}
      <Card title={t("providers.noProviders")} icon="cloud">
        <p class="text-base text-muted">{t("providers.noProvidersHint")}</p>
      </Card>
    {:else}
      {@const p = current}
      {@const needsKey = !p.local && p.key !== "not_needed" && (p.key !== "present" || changing === p.name)}
      <div class="grid overflow-hidden rounded-2xl border border-line bg-panel shadow-card @page-wide:grid-cols-2">
        <section class="min-w-0 space-y-4 p-6" aria-labelledby="provider-title">
          <div class="flex flex-wrap items-center gap-3">
            <h2 id="provider-title" class="min-w-0 flex-1 text-2xl font-semibold">{needsKey ? t("providers.connectTo", { name: providerName(p.name) }) : providerName(p.name)}</h2>
            <Switch checked={p.enabled} aria-label={t("connect.providerIsOn", { name: p.name })} onchange={(e) => change(() => setProviderEnabled(p.name, (e.currentTarget as HTMLInputElement).checked))}>{p.enabled ? t("connect.on") : t("connect.off")}</Switch>
          </div>
          {#if p.key_note}<p class="text-sm text-err">{p.key_note}</p>{/if}

          {#if needsKey}
            {@const page = KEY_PAGES[p.name]}
            <ol class="space-y-4">
              {#if page}
                <li class="flex gap-3">
                  <span class="grid size-7 shrink-0 place-items-center rounded-full bg-accent text-sm font-semibold text-accent-fg">1</span>
                  <span class="min-w-0 flex-1">
                    <span class="block text-md font-semibold">{t("providers.step.createKey", { name: providerName(p.name) })}</span>
                    <Button class="mt-2" icon="external" onclick={() => void openExternal(page)}>{t("providers.step.openKeys")}</Button>
                  </span>
                </li>
              {/if}
              <li class="flex gap-3">
                <span class="grid size-7 shrink-0 place-items-center rounded-full bg-accent text-sm font-semibold text-accent-fg">{page ? 2 : 1}</span>
                <span class="min-w-0 flex-1">
                  <span class="block text-md font-semibold">{t("providers.step.paste")}</span>
                  <Input
                    class="mt-2"
                    type="password"
                    mono
                    icon="lock"
                    autocomplete="off"
                    spellcheck={false}
                    placeholder={p.key === "present" ? t("providers.pasteANewKey") : t("providers.pasteTheKey")}
                    aria-label={t("providers.keyFor", { name: p.name })}
                    bind:value={() => drafts[p.name] ?? "", (v) => (drafts[p.name] = v)}
                    onkeydown={(e) => e.key === "Enter" && testAndConnect(p.name)}
                  />
                  <span class="mt-1.5 block text-sm text-muted">{t("providers.storedInTheSystem")}</span>
                </span>
              </li>
              <li class="flex gap-3">
                <span class="grid size-7 shrink-0 place-items-center rounded-full bg-accent text-sm font-semibold text-accent-fg">{page ? 3 : 2}</span>
                <span class="min-w-0 flex-1">
                  <span class="block text-md font-semibold">{t("providers.step.test")}</span>
                  <Button class="mt-2" variant="primary" disabled={store.busy || !(drafts[p.name] ?? "").trim()} loading={store.busy} onclick={() => testAndConnect(p.name)}>{t("providers.testAndConnect")}</Button>
                </span>
              </li>
            </ol>
          {:else}
            <p class="text-base text-muted">
              {#if p.local}{t("providers.noKeyNeededStart")}{:else if p.key === "present"}{t("providers.storedInTheSystem")}{:else}{t("providers.about.cloud")}{/if}
            </p>
            <div class="flex flex-wrap gap-2">
              <Button icon="refresh" disabled={store.busy} onclick={() => store.check(p.name)}>{t("common.test")}</Button>
              {#if p.key === "present"}
                <Button icon="key" onclick={() => (changing = p.name)}>{t("providers.changeKey")}</Button>
                <Button variant="ghost" icon="trash" disabled={store.busy} onclick={() => askRemove(p.name)}>{t("providers.removeKey")}</Button>
              {/if}
            </div>
          {/if}

          <div class="flex flex-wrap items-center gap-2 border-t border-line-soft pt-3">
            <span class="selectable mono min-w-0 flex-1 truncate text-xs text-muted" title={p.url}>{p.kind} · {p.url}</span>
            <Button size="sm" variant="ghost" icon="trash" disabled={store.busy} onclick={() => askLeave(p.name)}>{t("providers.removeProvider")}</Button>
          </div>
        </section>

        <section class="min-w-0 border-t border-line-soft bg-panel-2 p-6 @page-wide:border-t-0 @page-wide:border-l" aria-labelledby="provider-offers">
          <h2 id="provider-offers" class="text-xl font-semibold">{t("providers.whatYouCanUse")}</h2>
          {#if p.local}
            <p class="mt-1 text-base text-muted">{t("providers.localCostsNothing")}</p>
          {:else if offers.length}
            <p class="mt-1 text-sm text-muted">{t("providers.priceExplained")}</p>
            <ul class="mt-3 divide-y divide-line-soft">
              {#each offers as offer (offer.kind)}
                <li class="py-3">
                  <div class="flex items-baseline justify-between gap-3">
                    <span class="text-md font-semibold">{t(OFFER[offer.kind].name)}</span>
                    <span class="tnum text-md font-semibold">{fmt.price(offer.model.input_price ?? 0)} · {fmt.price(offer.model.output_price ?? 0)}</span>
                  </div>
                  <div class="flex items-baseline justify-between gap-3 text-sm text-muted">
                    <span class="mono truncate">{offer.model.id}</span><span class="shrink-0">{t(OFFER[offer.kind].use)}</span>
                  </div>
                  <span class="mt-2 block h-1.5 overflow-hidden rounded-full bg-hover" aria-hidden="true">
                    <span class="block h-full rounded-full bg-accent" style:width="{dearest ? Math.max(3, ((offer.model.output_price ?? 0) / dearest) * 100) : 0}%"></span>
                  </span>
                </li>
              {/each}
            </ul>
          {:else}
            <p class="mt-1 text-base text-muted">{t("providers.noPrices")}</p>
          {/if}
          <button type="button" aria-expanded={allModels} class="mt-3 text-base font-semibold text-accent-ink hover:underline" onclick={() => (allModels = !allModels)}>
            {allModels ? t("providers.hideModels") : t("providers.seeModels", { count: providerModels.length })}
          </button>
        </section>
      </div>

      {#if allModels}
        <Card title={t("providers.models")} icon="cpu" padding="none">
          {#if providerModels.length === 0}
            <p class="px-4 py-6 text-center text-base text-muted">{t("providers.noModelsAreListed", { provider: providerName(p.name) })}</p>
          {:else}
            <!-- Where the card is narrow, the variants and the use of a model sit under its name, so every column stays in view. -->
            <div class="@container overflow-x-auto">
              <table class="w-full text-left text-base">
                <caption class="sr-only">{t("providers.modelsOf", { provider: providerName(p.name) })}</caption>
                <thead>
                  <tr class="border-b border-line-soft bg-panel-2 text-2xs font-semibold tracking-wider text-faint uppercase">
                    <th scope="col" class="px-4 py-2">{t("common.model")}</th>
                    <th scope="col" class="px-3 py-2">{t("providers.context")}</th>
                    <th scope="col" class="px-3 py-2 text-right">{t("providers.pricePerMillion")}</th>
                    <th scope="col" class="hidden px-3 py-2 @4xl:table-cell">{t("connect.variants")}</th>
                    <th scope="col" class="hidden px-4 py-2 whitespace-nowrap @4xl:table-cell">{t("providers.usedBy")}</th>
                    <th scope="col" class="px-4 py-2">{t("connect.modelOn")}</th>
                  </tr>
                </thead>
                <tbody class="divide-y divide-line-soft">
                  {#each providerModels as m (m.id)}
                    {@const users = usedBy(`${p.name}/${m.id}`)}
                    {@const info = known(`${p.name}/${m.id}`)}
                    {@const pick = picks.find((x) => x.model.reference === `${p.name}/${m.id}`)}
                    <tr class={m.enabled ? "" : "opacity-60"}>
                      <td class="px-4 py-2.5">
                        <span class="block text-base font-semibold break-words">{m.name || m.id}</span>
                        <span class="mono block text-xs break-all text-muted">{m.id}</span>
                        {#if pick || info?.vision}
                          <span class="mt-1 flex flex-wrap gap-1">
                            {#if pick}<Badge tone={pick.kind === "free" ? "ok" : "accent"}>{t(HIGHLIGHT[pick.kind])}</Badge>{/if}
                            {#if info?.vision}<Badge tone="muted">{t("providers.readsImages")}</Badge>{/if}
                          </span>
                        {/if}
                        {#if m.variants.length || users}
                          <span class="mt-1 flex flex-wrap items-center gap-1 @4xl:hidden">
                            {@render variants(m.variants)}
                            {#if users}<span class="text-xs text-muted">{t("providers.usedByCount", { count: users })}</span>{/if}
                          </span>
                        {/if}
                      </td>
                      <td class="mono tnum px-3 py-2.5 text-sm text-muted">{contextText(m.context_window)}</td>
                      <td class="tnum px-3 py-2.5 text-right text-sm whitespace-nowrap">
                        {#if p.local}<Badge tone="ok">{t("pickers.model.noCost")}</Badge>
                        {:else if m.input_price === null || m.output_price === null}<Badge tone="warn">{t("pickers.model.priceUnknown")}</Badge>
                        {:else}{fmt.price(m.input_price)} · {fmt.price(m.output_price)}{/if}
                      </td>
                      <td class="hidden px-3 py-2.5 text-sm @4xl:table-cell">
                        <span class="flex flex-wrap gap-1">{#if m.variants.length}{@render variants(m.variants)}{:else}<span class="text-muted">—</span>{/if}</span>
                      </td>
                      <td class="hidden px-4 py-2.5 text-sm text-muted @4xl:table-cell">{users ? t("connect.usedByAgents", { count: users }) : t("connect.noOne")}</td>
                      <td class="px-4 py-2.5"><Switch checked={m.enabled} aria-label={t("connect.modelIsOn", { name: m.id })} onchange={() => toggleModel(p.name, m)} /></td>
                    </tr>
                  {/each}
                </tbody>
              </table>
            </div>
            {#if unpriced}<p class="flex items-center gap-2 border-t border-line-soft bg-panel-2 px-4 py-2.5 text-sm text-muted"><Icon name="shield" size={13} class="text-warn" />{t("providers.unpricedRefused")}</p>{/if}
          {/if}
        </Card>
      {/if}
    {/if}

    {#if store.models && !demoOnly}
      <Card>
        <Field label={t("providers.default.title")} hint={t("providers.default.hint")}>
          {#snippet children({ id, describedby })}
            <Select {id} aria-describedby={describedby} value={chosenDefault} onchange={(e) => change(() => setDefaultModel((e.currentTarget as HTMLSelectElement).value || null))}>
              {@render modelOptions(chosenDefault, effective ? t("providers.default.automatic", { model: effective }) : t("providers.default.none"))}
            </Select>
          {/snippet}
        </Field>
        {#if !effective}<div class="mt-3"><Callout tone="warn">{t("providers.default.needed")}</Callout></div>{/if}
      </Card>
    {/if}

    <section aria-labelledby="providers-advanced">
      <h2 id="providers-advanced" class="mb-3 text-xl font-semibold">{t("settings.tab.advanced")}</h2>
      {#snippet accounts()}{#if current}<AccountsCard provider={current.name} />{/if}{/snippet}
      {#snippet backup()}
        <Card bare>
          {#if (store.models?.routes.length ?? 0) + (store.models?.aliases.length ?? 0) === 0}
            <p class="text-sm text-muted">{t("providers.noRoutesOrAliases")}</p>
          {:else}
            <div class="flex flex-wrap gap-2">
              {#each store.models?.routes ?? [] as r (r)}<Chip><Icon name="route" size={12} /><code class="mono">route:{r}</code></Chip>{/each}
              {#each store.models?.aliases ?? [] as a (a)}<Chip><span class="mono">{a}</span></Chip>{/each}
            </div>
          {/if}
          <p class="mt-3 text-xs text-muted">{t("providers.routesAliasesAndExtra")}</p>
        </Card>
      {/snippet}
      {#snippet local()}<LocalServers />{/snippet}
      {#snippet meaning()}<Embeddings />{/snippet}
      {#snippet private_()}
        <Switch checked={store.models?.local_only ?? false} onchange={(e) => change(() => setLocalOnly((e.currentTarget as HTMLInputElement).checked))}>{t("connect.localOnlyLabel")}</Switch>
        <p class="mt-2 text-xs text-muted">{t("connect.localOnlyHint")}</p>
      {/snippet}
      {#snippet catalogue()}<Button icon="refresh" onclick={() => (updating = true)}>{t("connect.updateCatalogue")}</Button>{/snippet}
      <div class="overflow-hidden rounded-2xl border border-line bg-panel shadow-card">
        {#if current}{@render disclosure("users", t("providers.adv.accounts"), t("providers.adv.accountsHint"), accounts)}{/if}
        {@render disclosure("route", t("providers.adv.backup"), t("providers.adv.backupHint"), backup)}
        {@render disclosure("laptop", t("connect.localServers"), t("providers.adv.localHint"), local)}
        {@render disclosure("sparkles", t("embeddings.searchByMeaning"), t("providers.adv.meaningHint"), meaning)}
        {@render disclosure("lock", t("connect.localOnly"), t("providers.adv.privateHint"), private_)}
        {@render disclosure("refresh", t("providers.adv.catalogue"), t("providers.adv.catalogueHint"), catalogue)}
      </div>
    </section>
  </div>
</Page>

<ConnectProvider bind:open={connecting} />
{#if leaving}
  <ConfirmDelete
    bind:open={leaveOpen}
    title={t("deletion.provider.title", { name: providerName(leaving.name) })}
    confirmLabel={t("providers.removeProvider")}
    gone={leaving.summary.gone}
    kept={leaving.summary.kept}
    warning={leaving.summary.warning}
    busy={leaveBusy}
    onconfirm={leave}
  />
{/if}
<CatalogueUpdate bind:open={updating} />

<ConfirmDelete bind:open={confirmOpen} title={t("deletion.key.title", { name: removing })} confirmLabel={t("providers.removeKey")} warning={t("deletion.key.warning")} gone={[t("deletion.key.gone")]} kept={[t("deletion.key.kept")]} onconfirm={remove} />
