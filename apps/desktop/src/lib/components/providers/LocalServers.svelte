<script lang="ts">
  import { type DetectedServer, addLocal, detectLocal, errorText } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { providerAccounts } from "../../stores/providers.svelte.ts";
  import { Badge, Button, Callout, Card, Icon } from "../../ui/index.ts";

  let found = $state<DetectedServer[] | null>(null);
  let busy = $state(false);
  let error = $state<string | null>(null);

  async function look() {
    busy = true;
    error = null;
    try {
      found = await detectLocal();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }

  async function add(server: DetectedServer) {
    try {
      await addLocal(server.kind, server.url);
      await providerAccounts.changed();
      await look();
    } catch (e) {
      error = errorText(e);
    }
  }

  const names: Record<string, string> = { ollama: t("connect.server.ollama"), lmstudio: t("connect.server.lmstudio"), vllm: t("connect.server.vllm") };
</script>

<Card bare title={t("connect.localServers")} icon="laptop">
  {#snippet actions()}
    <Button size="sm" icon="refresh" disabled={busy} onclick={look}>{found ? t("connect.lookAgain") : t("connect.lookForServers")}</Button>
  {/snippet}
  {#if error}<Callout tone="err" class="mb-3">{error}</Callout>{/if}
  {#if found === null}
    <p class="text-sm text-muted">{t("connect.localServersHint")}</p>
  {:else if found.length === 0}
    <p class="text-sm text-muted">{t("connect.noLocalServers")}</p>
  {:else}
    <ul class="divide-y divide-line-soft">
      {#each found as s (s.url)}
        <li class="flex flex-wrap items-center gap-3 py-2.5">
          <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-line bg-panel-2 text-muted"><Icon name="laptop" size={15} /></span>
          <span class="min-w-0 flex-1">
            <span class="block text-base font-semibold">{names[s.kind] ?? s.kind}</span>
            <span class="mono block truncate text-xs text-muted">{s.url.replace(/^https?:\/\//, "")} · {t("connect.chatModels", { count: s.models })}</span>
          </span>
          {#if s.added}<Badge tone="ok"><Icon name="check" size={11} />{t("connect.added")}</Badge>{:else}<Button size="sm" variant="primary" icon="plus" onclick={() => add(s)}>{t("connect.add")}</Button>{/if}
        </li>
      {/each}
    </ul>
  {/if}
  <p class="mt-3 text-xs text-muted">{t("connect.localOnlyThisComputer")}</p>
</Card>
