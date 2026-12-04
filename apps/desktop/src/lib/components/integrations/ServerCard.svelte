<script lang="ts">
  import { t, said } from "../../i18n/index.ts";
  import type { ServerRow } from "../../api.ts";
  import { Badge, BrandLogo, IconButton, StatusPill, cn } from "../../ui/index.ts";

  let { server, onopen, onremove }: { server: ServerRow; onopen: () => void; onremove: () => void } = $props();

  const pill = $derived(server.tools_to_review > 0 && server.state === "ready" ? "review" : server.state);
  const label = $derived(server.tools_to_review > 0 && server.state === "ready" ? t("integrations.serverCard.toReview", { tools_to_review: server.tools_to_review }) : undefined);
</script>

<div class="relative">
<button
  type="button"
  onclick={onopen}
  class={cn(
    "shadow-card group flex h-full w-full flex-col gap-3 rounded-2xl border border-line bg-panel p-4 text-left transition duration-150 ease-out hover:-translate-y-px hover:border-line-strong hover:shadow-3",
    !server.enabled && "opacity-80",
  )}
>
  <div class="flex items-start gap-3">
    <BrandLogo name={server.logo ?? (server.kind === "http" ? "globe" : "server")} size={40} />
    <div class="min-w-0 flex-1 pr-8">
      <p class="truncate text-lg font-semibold">{server.name}</p>
      <p class="mono truncate text-xs text-muted" title={server.summary}>{server.summary}</p>
    </div>
  </div>
  <div class="flex flex-wrap items-center gap-2">
    <StatusPill state={pill} {label} />
    {#if server.enabled && server.state !== "needs_login"}
      <span class="tnum text-xs text-muted">{t("integrations.serverCard.ofToolsReady", { tools_ready: server.tools_ready, tools_listed: server.tools_listed })}</span>
    {/if}
    {#if server.reason}<span class="min-w-0 flex-1 truncate text-xs text-muted" title={said(server.reason)}>{said(server.reason)}</span>{/if}
    <span class="ml-auto flex gap-1.5">
      <Badge tone="muted">{server.kind === "stdio" ? t("integrations.serverCard.runsHere") : t("integrations.facts.remoteBadge")}</Badge>
    </span>
  </div>
</button>
  <IconButton size="sm" icon="trash" class="absolute top-3 right-3" label={t("deletion.server.remove", { name: server.name })} onclick={onremove} />
</div>
