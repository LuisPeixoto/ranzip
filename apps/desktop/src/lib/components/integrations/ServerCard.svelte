<script lang="ts">
  import { t, said } from "../../i18n/index.ts";
  import type { ServerRow } from "../../api.ts";
  import { integrations } from "../../stores/integrations.svelte.ts";
  import { Badge, BrandLogo, Button, IconButton, StatusPill, Switch, cn } from "../../ui/index.ts";

  /** A server at a glance: its state, how many of its tools may be used, and the one thing to do next. */
  let { server, onopen, onremove }: { server: ServerRow; onopen: () => void; onremove: () => void } = $props();

  const pill = $derived(server.tools_to_review > 0 && server.state === "ready" ? "review" : server.state);
  const label = $derived(server.tools_to_review > 0 && server.state === "ready" ? t("integrations.serverCard.toReview", { tools_to_review: server.tools_to_review }) : undefined);
  const signingIn = $derived(integrations.signingIn.includes(server.name));
  const share = $derived(server.tools_listed === 0 ? 0 : (server.tools_ready / server.tools_listed) * 100);
</script>

<div class={cn("shadow-card flex h-full flex-col gap-3 rounded-2xl border border-line bg-panel p-4", !server.enabled && "opacity-80")}>
  <div class="flex items-start gap-3">
    <BrandLogo name={server.logo ?? (server.kind === "http" ? "globe" : "server")} size={40} />
    <div class="min-w-0 flex-1">
      <button type="button" class="block max-w-full truncate text-left text-lg font-semibold hover:underline" onclick={onopen}>{server.name}</button>
      <p class="mono truncate text-xs text-muted" title={server.summary}>{server.summary}</p>
    </div>
    <Switch checked={server.enabled} aria-label={t("integrations.serverDrawer.turnOn", { name: server.name })} onchange={(e) => void integrations.setEnabled(server.name, e.currentTarget.checked)} />
  </div>
  <div class="flex flex-wrap items-center gap-2">
    <StatusPill state={pill} {label} />
    <span class="ml-auto"><Badge tone="muted">{server.kind === "stdio" ? t("integrations.serverCard.runsHere") : t("integrations.facts.remoteBadge")}</Badge></span>
  </div>
  {#if server.reason}<p class="truncate text-xs text-muted" title={said(server.reason)}>{said(server.reason)}</p>{/if}
  {#if server.enabled && server.state !== "needs_login"}
    <div>
      <p class="tnum text-sm text-muted">{t("integrations.serverCard.ofToolsReady", { tools_ready: server.tools_ready, tools_listed: server.tools_listed })}</p>
      <div class="mt-1.5 h-1 overflow-hidden rounded-full bg-hover" aria-hidden="true"><div class="h-full rounded-full bg-accent-ink" style:width="{share}%"></div></div>
    </div>
  {/if}
  <div class="mt-auto flex items-center gap-2">
    {#if server.enabled && server.state === "needs_login"}
      {#if signingIn}
        <Button size="sm" onclick={() => integrations.cancelLogin(server.name)}>{t("common.cancel")}</Button>
        <span class="text-sm text-muted">{t("integrations.serverDrawer.waitingForYourBrowser")}</span>
      {:else}
        <Button size="sm" variant="primary" icon="log-in" onclick={() => integrations.login(server.name)}>{t("integrations.serverDrawer.signIn")}</Button>
      {/if}
    {:else if server.enabled && server.tools_to_review > 0}
      <Button size="sm" variant="primary" icon="sliders" onclick={onopen}>{t("integrations.serverCard.chooseTools")}</Button>
    {:else}
      <Button size="sm" onclick={onopen}>{t("integrations.serverCard.open")}</Button>
      {#if server.enabled && server.state === "ready"}<Button size="sm" variant="ghost" icon="refresh" onclick={() => integrations.refreshTools(server.name)}>{t("integrations.serverDrawer.refreshTools")}</Button>{/if}
    {/if}
    <IconButton size="sm" icon="trash" class="ml-auto" label={t("deletion.server.remove", { name: server.name })} onclick={onremove} />
  </div>
</div>
