<script lang="ts">
  import { type Key, fmt, t } from "../i18n/index.ts";
  import { keyLabel, keyTone } from "../format.ts";
  import { type PickKind, modelPicks } from "../choices.ts";
  import Embeddings from "./Embeddings.svelte";
  import { store } from "../stores/runs.svelte.ts";
  import { onMount } from "svelte";
  import { type ProviderModel, type ProviderRemoval, errorText, listProviderModels, providerRemoval, removeProvider, setLocalOnly, setModelEnabled, setProviderEnabled } from "../api.ts";
  import { providerSummary } from "../deletion.ts";
  import { providerAccounts } from "../stores/providers.svelte.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import { Badge, Button, Callout, Card, Chip, Icon, Input, Modal, Page, PageHeader, Switch } from "../ui/index.ts";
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
  import { providerName } from "../newRun.ts";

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
  const groups = $derived(
    [
      { label: t("providers.inTheCloud"), rows: store.providers.filter((p) => !p.local) },
      { label: t("pickers.model.local"), rows: store.providers.filter((p) => p.local) },
    ].filter((g) => g.rows.length > 0),
  );
  const modelCount = (provider: string) => (store.models?.models ?? []).filter((m) => m.reference.startsWith(`${provider}/`)).length;
  const usedBy = (reference: string) => agents.cards.filter((c) => c.default_model === reference).length;
  const contextText = (tokens: number) => (tokens >= 1_000_000 ? `${tokens / 1_000_000}M` : `${Math.round(tokens / 1000)}k`);
</script>

{#snippet variants(names: string[])}
  {#each names.slice(0, 4) as v (v)}<Chip><span class="mono">#{v}</span></Chip>{/each}
{/snippet}

<Page>
  <PageHeader title={t("providers.providers")} subtitle={t("providers.whereModelsComeFrom")} glow>
    {#snippet actions()}
      <Button icon="refresh" onclick={() => (updating = true)}>{t("connect.updateCatalogue")}</Button>
      <Button variant="primary" icon="plus" onclick={() => (connecting = true)}>{t("connect.addProvider")}</Button>
    {/snippet}
  </PageHeader>

  {#if store.error}<Callout tone="err" class="mb-4">{store.error}</Callout>{/if}
  {#if changeError}<Callout tone="err" class="mb-4">{changeError}</Callout>{/if}
  {#if providerAccounts.error}<Callout tone="err" class="mb-4">{providerAccounts.error}</Callout>{/if}

  <div class="grid items-start gap-5 lg:grid-cols-[300px_minmax(0,1fr)]">
    <ul class="space-y-2" aria-label={t("providers.providers")}>
      {#each groups as group (group.label)}
        <li class="px-1 pt-1 text-2xs font-semibold tracking-wider text-faint uppercase">{group.label}</li>
        {#each group.rows as p (p.name)}
          {@const on = current?.name === p.name}
          <li>
            <button type="button" aria-pressed={on} onclick={() => (picked = p.name)} class="flex w-full items-center gap-3 rounded-xl border px-3 py-2.5 text-left transition duration-150 {on ? 'border-accent-ink/50 bg-accent-soft' : 'border-line bg-panel hover:border-line-strong'}">
              <span class="grid size-9 shrink-0 place-items-center rounded-lg border border-line bg-panel-2 text-muted"><Icon name={p.local ? "laptop" : "cloud"} size={16} /></span>
              <span class="min-w-0 flex-1">
                <span class="block truncate text-md font-semibold">{providerName(p.name)}</span>
                <span class="block truncate text-xs text-muted" title={p.url}>{t("providers.modelCount", { count: modelCount(p.name) })}</span>
              </span>
              <Badge tone={keyTone(p.key)} dot>{keyLabel(p.key)}</Badge>
            </button>
          </li>
        {/each}
      {/each}
    </ul>

    {#if !current}
      <Card title={t("providers.noProviders")} icon="cloud">
        <p class="text-base text-muted">{t("providers.noProvidersHint")}</p>
      </Card>
    {:else}
      {@const p = current}
      <div class="min-w-0 space-y-5">
        <Card title={providerName(p.name)} icon={p.local ? "laptop" : "cloud"}>
          {#snippet actions()}
            <Badge tone={p.local ? "accent" : "muted"}>{p.local ? t("providers.local") : t("providers.cloud")}</Badge>
            <Switch checked={p.enabled} aria-label={t("connect.providerIsOn", { name: p.name })} onchange={(e) => change(() => setProviderEnabled(p.name, (e.currentTarget as HTMLInputElement).checked))}>{p.enabled ? t("connect.on") : t("connect.off")}</Switch>
            <Button size="sm" icon="refresh" disabled={store.busy} onclick={() => store.check(p.name)}>{t("common.test")}</Button>
            <Button size="sm" variant="danger" icon="trash" disabled={store.busy} onclick={() => askLeave(p.name)}>{t("providers.removeProvider")}</Button>
          {/snippet}
          <p class="selectable mono truncate text-sm text-muted" title={p.url}>{p.kind} · {p.url}</p>
          {#if p.key_note}<p class="mt-1 text-sm text-err">{p.key_note}</p>{/if}
          <div class="mt-4 border-t border-line-soft pt-3">
            <div class="flex flex-wrap items-center gap-3">
              <div class="min-w-0 flex-1 basis-56">
                <p class="text-base font-medium">{t("providers.apiKey")}</p>
                <p class="flex items-center gap-1.5 text-sm text-muted">
                  {#if p.key === "not_needed" && p.local}{t("providers.noKeyNeededStart")}{:else}<Icon name="lock" size={12} />{t("providers.storedInTheSystem")}{/if}
                </p>
              </div>
              {#if p.key === "present"}
                <Badge tone="ok" dot>{keyLabel(p.key)}</Badge>
                <Button size="sm" icon="key" onclick={() => (changing = changing === p.name ? null : p.name)}>{t("providers.changeKey")}</Button>
                <Button size="sm" variant="danger" icon="trash" disabled={store.busy} onclick={() => askRemove(p.name)}>{t("providers.removeKey")}</Button>
              {/if}
            </div>
            {#if (p.key !== "not_needed" || !p.local) && (p.key !== "present" || changing === p.name)}
              <div class="mt-2.5 flex flex-wrap items-center gap-2">
                <Input
                  class="min-w-0 flex-1"
                  type="password"
                  mono
                  icon="key"
                  autocomplete="off"
                  spellcheck={false}
                  placeholder={p.key === "present" ? t("providers.pasteANewKey") : t("providers.pasteTheKey")}
                  aria-label={t("providers.keyFor", { name: p.name })}
                  bind:value={() => drafts[p.name] ?? "", (v) => (drafts[p.name] = v)}
                  onkeydown={(e) => e.key === "Enter" && save(p.name)}
                />
                <Button variant="primary" icon="check" disabled={store.busy || !(drafts[p.name] ?? "").trim()} onclick={() => save(p.name)}>{t("providers.saveKey")}</Button>
              </div>
            {/if}
          </div>
        </Card>

        <AccountsCard provider={p.name} />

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

        <Card title={t("providers.routesAndFallback")} icon="route">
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
      </div>
    {/if}
  </div>

  <div class="mt-5 space-y-5">
    <LocalServers />
    <Card title={t("connect.localOnly")} icon="lock">
      <Switch checked={store.models?.local_only ?? false} onchange={(e) => change(() => setLocalOnly((e.currentTarget as HTMLInputElement).checked))}>{t("connect.localOnlyLabel")}</Switch>
      <p class="mt-2 text-xs text-muted">{t("connect.localOnlyHint")}</p>
    </Card>
    <Embeddings />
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
