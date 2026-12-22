<script lang="ts">
  import { type HostInfo, errorText, workflowHost, workflowSettingsSet } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import Rich from "../../i18n/Rich.svelte";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Card, Field, Input, Select, ToggleRow } from "../../ui/index.ts";

  let host = $state<HostInfo | null>(null);
  let webhooks = $state(false);
  let address = $state("");
  let saving = $state(false);
  $effect(() => {
    void workflowHost().then((h) => {
      host = h;
      webhooks = h.webhooks;
      address = h.address;
    });
  });
  // This computer only is a choice with a port; anything else is an address a person writes.
  const local = $derived(/^127\.0\.0\.1:\d+$/.test(address));
  const port = $derived(local ? address.slice("127.0.0.1:".length) : "7788");
  const ports = $derived([...new Set(["7788", "8080", "8788", "9000", port])]);
  const changed = $derived(host !== null && (webhooks !== host.webhooks || address.trim() !== host.address));

  async function saveWebhooks() {
    saving = true;
    try {
      host = await workflowSettingsSet(webhooks, address);
      webhooks = host.webhooks;
      address = host.address;
      toast.ok(host.webhooks ? t("settings.webhooksArriveOn", { address: host.listening ?? host.address }) : t("settings.webhooksAreOff"));
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      saving = false;
    }
  }
</script>

<Card title={t("settings.webhooks")} icon="webhook">
  <p class="mb-3 text-base text-muted"><Rich id="settings.aWorkflowCanStart">{#snippet command()}<code class="mono">ranzip serve</code>{/snippet}</Rich></p>
  <ToggleRow label={t("settings.receiveWebhooks")} description={webhooks ? t("settings.ranzipListensForRequests") : t("settings.nothingListens")} bind:checked={webhooks} />
  {#if webhooks}
    <div class="mt-3 flex flex-wrap items-end gap-3">
      <div class="min-w-56">
        <Field label={t("settings.whoMayCall")} hint={t("settings.whoMayCallHint")}>
          {#snippet children(f)}
            <Select id={f.id} value={local ? "local" : "other"} onchange={(e) => (address = e.currentTarget.value === "local" ? `127.0.0.1:${port}` : "")}>
              <option value="local">{t("settings.onlyThisComputer")}</option>
              <option value="other">{t("settings.anotherAddress")}</option>
            </Select>
          {/snippet}
        </Field>
      </div>
      {#if local}
        <div class="w-32">
          <Field label={t("settings.port")}>
            {#snippet children(f)}
              <Select id={f.id} value={port} onchange={(e) => (address = `127.0.0.1:${e.currentTarget.value}`)}>
                {#each ports as p (p)}<option value={p}>{p}</option>{/each}
              </Select>
            {/snippet}
          </Field>
        </div>
      {:else}
        <div class="min-w-56 flex-1">
          <Field label={t("common.address")} hint={t("settings.127001")}>
            {#snippet children(f)}<Input id={f.id} mono bind:value={address} placeholder="127.0.0.1:7788" />{/snippet}
          </Field>
        </div>
      {/if}
    </div>
  {/if}
  {#if host && !host.running}<div class="mt-3"><Callout tone="warn" title={t("settings.theWorkflowHostIs")}>{t("settings.schedulesAndWebhooksAre")}</Callout></div>{/if}
  <div class="mt-4 flex items-center gap-3">
    <Button variant="primary" disabled={!changed || saving} onclick={() => void saveWebhooks()}>{t("common.save")}</Button>
    {#if host?.listening}<span class="mono text-xs text-muted">{t("settings.listeningOn", { listening: host.listening })}</span>{/if}
  </div>
</Card>
