<script lang="ts">
  import { methodText } from "../../connectMethods.ts";
  import { t } from "../../i18n/index.ts";
  import { providerAccounts } from "../../stores/providers.svelte.ts";
  import { Badge, Button, Callout, Card, Icon, Input, Modal } from "../../ui/index.ts";
  import ConnectProvider from "./ConnectProvider.svelte";

  let { provider }: { provider: string } = $props();

  const mine = $derived(providerAccounts.forProvider(provider));
  let adding = $state(false);
  let renaming = $state<{ id: string; label: string } | null>(null);
  let removing = $state<{ id: string; label: string } | null>(null);
  let renameOpen = $state(false);
  let removeOpen = $state(false);

  const asked = (id: string, label: string, kind: "rename" | "remove") => {
    if (kind === "rename") {
      renaming = { id, label };
      renameOpen = true;
    } else {
      removing = { id, label };
      removeOpen = true;
    }
  };
  async function rename() {
    const r = renaming;
    if (r && r.label.trim() && (await providerAccounts.rename(r.id, r.label.trim()))) renameOpen = false;
  }
  async function remove() {
    const r = removing;
    removeOpen = false;
    if (r) await providerAccounts.remove(r.id);
  }
</script>

<Card title={t("connect.accounts")} icon="users">
  {#snippet actions()}
    <Button size="sm" icon="plus" onclick={() => (adding = true)}>{t("connect.addAccount")}</Button>
  {/snippet}
  {#if providerAccounts.error}<Callout tone="err" class="mb-3">{providerAccounts.error}</Callout>{/if}
  {#if mine.length === 0}
    <p class="text-sm text-muted">{t("connect.noAccounts")}</p>
  {:else}
    <ul class="divide-y divide-line-soft">
      {#each mine as a (a.id)}
        <li class="flex flex-wrap items-center gap-3 py-2.5">
          <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-line bg-panel-2 text-muted"><Icon name={a.method === "command" ? "terminal" : "user"} size={15} /></span>
          <span class="min-w-0 flex-1">
            <span class="flex items-center gap-2 text-base font-semibold">{a.label}{#if a.active}<Badge tone="ok" dot>{t("connect.inUse")}</Badge>{/if}</span>
            <span class="mono block truncate text-xs text-muted" title={a.command ?? undefined}>
              {methodText(a.method)}{a.command ? ` · ${a.command}` : ""}{a.approved === false ? ` · ${t("connect.notApproved")}` : ""}
            </span>
          </span>
          {#if !a.active}<Button size="sm" disabled={providerAccounts.busy} onclick={() => providerAccounts.use(a.id)}>{t("connect.useThisOne")}</Button>{/if}
          {#if a.approved}<Button size="sm" variant="ghost" onclick={() => providerAccounts.revoke(a.id)}>{t("connect.revokeApproval")}</Button>{/if}
          <Button size="sm" variant="ghost" onclick={() => asked(a.id, a.label, "rename")}>{t("connect.rename")}</Button>
          <Button size="sm" variant="ghost" icon="trash" onclick={() => asked(a.id, a.label, "remove")}>{t("common.remove")}</Button>
        </li>
      {/each}
    </ul>
  {/if}
  <p class="mt-3 text-xs text-muted">{t("connect.accountsNote")}</p>
</Card>

<ConnectProvider bind:open={adding} {provider} />

<Modal bind:open={renameOpen} title={t("connect.renameAccount")} icon="user" size="sm">
  {#if renaming}<Input bind:value={renaming.label} aria-label={t("connect.accountName")} onkeydown={(e) => e.key === "Enter" && rename()} />{/if}
  {#snippet footer()}
    <Button onclick={() => (renameOpen = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon="check" onclick={rename}>{t("common.save")}</Button>
  {/snippet}
</Modal>

<Modal bind:open={removeOpen} title={t("connect.removeTheAccount")} icon="user" size="sm">
  <p class="text-base text-muted">{t("connect.removeTheAccountWhy", { name: removing?.label ?? "" })}</p>
  {#snippet footer()}
    <Button onclick={() => (removeOpen = false)}>{t("common.cancel")}</Button>
    <Button variant="danger" icon="trash" onclick={remove}>{t("common.remove")}</Button>
  {/snippet}
</Modal>
