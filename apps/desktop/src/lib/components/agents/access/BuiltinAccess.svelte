<script lang="ts">
  import { exceptionOf, listed, withException, withTool } from "../../../access.ts";
  import type { AccessOptions, AccessReview, AgentSpec, CatalogTool } from "../../../api.ts";
  import { type Key, t } from "../../../i18n/index.ts";
  import { Button, Card, Chip } from "../../../ui/index.ts";
  import ToolRow from "./ToolRow.svelte";

  let { spec, options, review, onchange }: { spec: AgentSpec; options: AccessOptions; review: AccessReview | null; onchange: (next: AgentSpec) => void } = $props();

  let each = $state(false);
  // Tools that need a resource (a repository, a database, a host…) are given by the fields below, not by a chip.
  const BY_RESOURCE = ["agents", "code", "db", "discord", "git", "github", "gitlab", "http", "jira", "org", "skill", "slack", "task", "tasks", "webhook"];
  const GROUPS: { label: Key; families: string[] }[] = [
    { label: "access.builtin.everyday", families: ["clock", "math", "text", "notes", "scratch"] },
    { label: "access.builtin.memory", families: ["history", "knowledge", "memory"] },
    { label: "access.builtin.workspace", families: ["workspace"] },
  ];
  const family = (tool: CatalogTool) => tool.id.split(".")[0];
  const free = $derived(options.catalog.tools.filter((tool) => !BY_RESOURCE.includes(family(tool))));
  const groups = $derived(
    [
      ...GROUPS.map((g) => ({ label: g.label, tools: free.filter((tool) => g.families.includes(family(tool))) })),
      { label: "access.builtin.other" as Key, tools: free.filter((tool) => !GROUPS.some((g) => g.families.includes(family(tool)))) },
    ].filter((g) => g.tools.length),
  );
  const known = $derived([...options.catalog.tools, ...options.catalog.servers.flatMap((s) => s.tools)].map((tool) => tool.id));
  const outcomes = $derived(new Map((review?.tools ?? []).map((o) => [o.id, o])));
  const reached = $derived(options.catalog.tools.filter((tool) => outcomes.has(tool.id) || listed(spec, tool.id)));
  const has = (id: string) => listed(spec, id) || outcomes.has(id);
  /** Reached through a resource only: it is taken away where the resource was given, or turned off by an exception. */
  const elsewhere = (id: string) => !listed(spec, id) && outcomes.has(id) && outcomes.get(id)?.outcome !== "off";
</script>

<Card title={t("access.builtin.title")} icon="wrench">
  <div class="space-y-3">
    {#each groups as group (group.label)}
      <div class="space-y-1.5" role="group" aria-label={t(group.label)}>
        <p class="text-xs font-semibold tracking-wide text-faint uppercase">{t(group.label)}</p>
        <div class="flex flex-wrap gap-1.5">
          {#each group.tools as tool (tool.id)}
            <span title={elsewhere(tool.id) ? t("access.builtin.givenElsewhere") : tool.description}>
              <Chip selected={has(tool.id)} onclick={() => !elsewhere(tool.id) && onchange(withTool(spec, tool.id, !listed(spec, tool.id), known))}>{tool.title}</Chip>
            </span>
          {/each}
        </div>
      </div>
    {/each}
    {#if reached.length}
      <Button variant="ghost" size="sm" iconRight={each ? "chevron-up" : "chevron-down"} aria-expanded={each} onclick={() => (each = !each)}>{each ? t("access.builtin.hideEach") : t("access.builtin.each")}</Button>
      {#if each}
        <div>
          {#each reached as tool (tool.id)}
            {@const set = exceptionOf(spec, tool.id)}
            <ToolRow
              {tool}
              given={true}
              locked={elsewhere(tool.id)}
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
    {/if}
  </div>
</Card>
