<script lang="ts">
  import type { Snippet } from "svelte";

  import type { Template, TemplateCategory } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { groupTemplates } from "../../templates.ts";
  import { Chip, Input } from "../../ui/index.ts";

  /** Ready-made agents under their kinds of work, with a search and a Chip for each kind (design: ScreenNewAgent). */
  let { templates, list, item, results = "" }: { templates: Template[]; list: string; item: Snippet<[Template]>; results?: string } = $props();

  const NAMES: Record<TemplateCategory, string> = {
    engineering: t("agents.templates.engineering"),
    product: t("agents.templates.product"),
    data: t("agents.templates.data"),
    writing: t("agents.templates.writing"),
    research: t("agents.templates.research"),
  };

  let query = $state("");
  let chosen = $state<TemplateCategory | "all">("all");
  const kinds = $derived(groupTemplates(templates, "", "all"));
  // A kind with nothing left to add gives way to all of them.
  const category = $derived(kinds.some((group) => group.category === chosen) ? chosen : "all");
  const shown = $derived(groupTemplates(templates, query, category));
</script>

<div class="space-y-3">
  <Input icon="search" bind:value={query} placeholder={t("agents.templates.find")} aria-label={t("agents.templates.find")} />
  <div class="flex flex-wrap gap-1.5" role="group" aria-label={t("agents.templates.kinds")}>
    <Chip selected={category === "all"} onclick={() => (chosen = "all")}>{t("agents.agents.all", { count: templates.length })}</Chip>
    {#each kinds as group (group.category)}
      <Chip selected={category === group.category} onclick={() => (chosen = group.category)}>{t("agents.templates.kind", { name: NAMES[group.category], count: group.items.length })}</Chip>
    {/each}
  </div>
  <div class="space-y-3 {results}">
    {#each shown as group (group.category)}
      <section aria-label={NAMES[group.category]}>
        <h3 class="mt-1 mb-2 text-xs font-semibold tracking-wide text-faint uppercase">{NAMES[group.category]}</h3>
        <ul class={list}>
          {#each group.items as template (template.id)}
            <li class="min-w-0">{@render item(template)}</li>
          {/each}
        </ul>
      </section>
    {:else}
      <p class="rounded-xl border border-dashed border-line px-3 py-4 text-sm text-muted">{t("agents.templates.noneMatches")}</p>
    {/each}
  </div>
</div>
