<script lang="ts">
  import { type CatalogueDiff, applyCatalogue, checkCatalogue, errorText } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { providerAccounts } from "../../stores/providers.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  let { open = $bindable(false) }: { open?: boolean } = $props();

  let diff = $state<CatalogueDiff | null>(null);
  let upToDate = $state(false);
  let busy = $state(false);
  let error = $state<string | null>(null);

  onOpen(
    () => open,
    () => {
      diff = null;
      upToDate = false;
      error = null;
      busy = true;
      checkCatalogue()
        .then((d) => {
          diff = d;
          upToDate = d === null;
        })
        .catch((e) => (error = errorText(e)))
        .finally(() => (busy = false));
    },
  );

  async function keep() {
    busy = true;
    try {
      await applyCatalogue();
      await providerAccounts.changed();
      toast.ok(t("connect.catalogueUpdated"));
      open = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  const price = (p: number | null) => (p === null ? t("connect.priceUnknown") : `$${p.toFixed(2)}`);
</script>

<Modal bind:open title={t("connect.updateCatalogue")} icon="refresh" size="lg">
  {#if error}<Callout tone="err">{error}</Callout>{/if}
  {#if busy && !diff}<p class="text-base text-muted">{t("connect.checkingCatalogue")}</p>{/if}
  {#if upToDate}<Callout tone="ok">{t("connect.catalogueIsNewest")}</Callout>{/if}
  {#if diff}
    <p class="mb-3 text-sm text-muted">{t("connect.catalogueTaken", { date: diff.as_of })}</p>
    <dl class="mb-4 grid grid-cols-2 gap-2 sm:grid-cols-4">
      {#each [[t("connect.servicesAdded"), diff.services_added], [t("connect.servicesRemoved"), diff.services_removed], [t("connect.modelsAdded"), diff.models_added], [t("connect.modelsRemoved"), diff.models_removed]] as [label, value] (label)}
        <div class="rounded-xl border border-line bg-panel p-3">
          <dt class="text-xs text-muted">{label}</dt>
          <dd class="tnum text-xl font-semibold">{value}</dd>
        </div>
      {/each}
    </dl>
    {#if diff.price_changes.length}
      <table class="w-full text-left text-base">
        <caption class="sr-only">{t("connect.priceChanges")}</caption>
        <thead>
          <tr class="border-b border-line-soft text-2xs font-semibold tracking-wider text-faint uppercase">
            <th scope="col" class="py-2">{t("connect.priceChanges")}</th>
            <th scope="col" class="py-2 text-right">{t("connect.before")}</th>
            <th scope="col" class="py-2 text-right">{t("connect.after")}</th>
          </tr>
        </thead>
        <tbody class="divide-y divide-line-soft">
          {#each diff.price_changes as c (c.model)}
            <tr><td class="mono py-2 text-sm">{c.model}</td><td class="tnum py-2 text-right text-sm text-muted">{price(c.from)}</td><td class="tnum py-2 text-right text-sm">{price(c.to)}</td></tr>
          {/each}
        </tbody>
      </table>
      {#if diff.price_changes_total > diff.price_changes.length}<p class="mt-1 text-xs text-muted">{t("connect.andMorePriceChanges", { count: diff.price_changes_total - diff.price_changes.length })}</p>{/if}
    {/if}
    <Callout tone="muted" class="mt-4">{t("connect.nothingChangesDuringARun")}</Callout>
  {/if}
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    {#if diff}<Button variant="primary" icon="check" disabled={busy} onclick={keep}>{t("connect.keepThisCatalogue")}</Button>{/if}
  {/snippet}
</Modal>
