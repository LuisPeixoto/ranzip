<script lang="ts">
  import { exceptionOf, listed, serverState, withException, withServer, withTool } from "../../../access.ts";
  import type { AccessOptions, AccessReview, AgentSpec, CatalogServer } from "../../../api.ts";
  import { t } from "../../../i18n/index.ts";
  import { store } from "../../../stores/runs.svelte.ts";
  import { Button, Card, Icon, Switch } from "../../../ui/index.ts";
  import ToolRow from "./ToolRow.svelte";

  let { spec, options, review, onchange }: { spec: AgentSpec; options: AccessOptions; review: AccessReview | null; onchange: (next: AgentSpec) => void } = $props();

  let open = $state<Record<string, boolean>>({});
  const servers = $derived(options.catalog.servers);
  const names = $derived(servers.map((s) => s.name));
  const known = $derived([...options.catalog.tools, ...servers.flatMap((s) => s.tools)].map((tool) => tool.id));
  const outcomes = $derived(new Map((review?.tools ?? []).map((o) => [o.id, o])));
  const ids = (server: CatalogServer) => server.tools.map((tool) => tool.id);

  function meta(server: CatalogServer): string {
    if (!server.enabled) return t("access.mcp.serverOff");
    const state = serverState(spec, server.name, ids(server));
    const count = server.tools.length;
    if (state === "all") return t("access.mcp.all", { count });
    if (state === "none") return t("access.mcp.notGiven", { count });
    return t("access.mcp.some", { given: ids(server).filter((id) => listed(spec, id)).length, count });
  }
</script>

<Card title={t("access.mcp.title")} icon="plug">
  <div class="space-y-2.5">
    {#each servers as server (server.name)}
      <div class="rounded-xl border border-line">
        <div class="flex flex-wrap items-center gap-3 px-3 py-2.5">
          <span class="grid size-8 shrink-0 place-items-center rounded-lg border border-line-soft bg-panel-2 text-muted"><Icon name="server" size={15} /></span>
          <div class="min-w-0 flex-1">
            <p class="truncate text-base font-semibold">{server.name}</p>
            <p class="text-xs text-muted">{meta(server)}</p>
          </div>
          {#if server.tools.length}
            <Button variant="ghost" size="sm" iconRight={open[server.name] ? "chevron-up" : "chevron-down"} aria-expanded={open[server.name] ?? false} onclick={() => (open[server.name] = !open[server.name])}>
              {open[server.name] ? t("access.mcp.hide") : t("access.mcp.choose")}
            </Button>
          {/if}
          <Switch checked={serverState(spec, server.name, ids(server)) !== "none"} aria-label={t("access.mcp.give", { name: server.name })} onchange={(e) => onchange(withServer(spec, server.name, (e.target as HTMLInputElement).checked, names))} />
        </div>
        {#if open[server.name]}
          <div class="px-3 pb-1">
            {#each server.tools as tool (tool.id)}
              {@const set = exceptionOf(spec, tool.id)}
              <ToolRow
                {tool}
                name={tool.id.slice(`mcp.${server.name}.`.length)}
                given={listed(spec, tool.id)}
                outcome={outcomes.get(tool.id)?.outcome}
                why={outcomes.get(tool.id)?.why}
                exception={set.value}
                by={set.by}
                ontoggle={(on) => onchange(withTool(spec, tool.id, on, known))}
                onexception={(value) => onchange(withException(spec, tool.id, value))}
              />
            {/each}
          </div>
        {/if}
      </div>
    {:else}
      <div class="flex flex-wrap items-center justify-between gap-3">
        <p class="text-base text-muted">{t("access.mcp.none")}</p>
        <Button size="sm" icon="plug" onclick={() => store.showIntegrations()}>{t("access.mcp.openIntegrations")}</Button>
      </div>
    {/each}
    {#each servers.filter((s) => s.waiting_review > 0) as server (server.name)}
      <p class="text-xs text-muted">{t("access.mcp.waiting", { count: server.waiting_review, name: server.name })}</p>
    {/each}
  </div>
</Card>
