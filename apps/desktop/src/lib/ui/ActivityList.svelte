<script lang="ts">
  import { t } from "../i18n/index.ts";
  import type { WorkActivity } from "../api.ts";
  import { activityLook, oneLine } from "../work.ts";

  import Avatar from "./Avatar.svelte";
  import Badge from "./Badge.svelte";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";
  import { toneClass } from "./tone.ts";

  /** The parts a piece of work was divided into, who has each and where it stands (ADR-0092). The coordinator writes them as it
   * works: a list shows the record, and no control reorders or ticks a row. Titles are shown as data, on one line. */
  let { activities, class: klass = "" }: { activities: readonly WorkActivity[]; class?: string } = $props();

  const done = $derived(activities.filter((a) => a.status === "done").length);
  const byId = $derived(new Map(activities.map((a) => [a.id, a])));
  const after = (a: WorkActivity) => a.depends_on.map((id) => byId.get(id)?.title).filter((x): x is string => !!x).map(oneLine);
</script>

<section class={cn("overflow-hidden rounded-2xl border border-line bg-panel shadow-card", klass)} aria-label={t("ui.activityList.label")}>
  <header class="flex items-center gap-2 border-b border-line-soft bg-panel-2 px-4 py-3">
    <Icon name="list" size={15} class="text-accent-ink" />
    <h3 class="min-w-0 flex-1 truncate text-base font-semibold">{t("ui.activityList.title")}</h3>
    <span class="text-xs text-muted tabular-nums">{t("ui.activityList.done", { done, total: activities.length })}</span>
  </header>
  {#if activities.length === 0}
    <p class="px-4 py-4 text-sm text-muted">{t("ui.activityList.none")}</p>
  {:else}
    <ul>
      {#each activities as a (a.id)}
        {@const look = activityLook(a.status)}
        {@const waits = after(a)}
        <li class="flex items-start gap-3 border-b border-line-soft px-4 py-2.5 last:border-b-0">
          <span class={cn("mt-0.5 shrink-0", toneClass(look.tone, "text"))}><Icon name={look.icon} size={16} /></span>
          <div class="min-w-0 flex-1">
            <p class="truncate font-medium" title={oneLine(a.title)}>{oneLine(a.title)}</p>
            {#if a.note}<p class="mt-0.5 text-xs break-words text-muted">{oneLine(a.note)}</p>{/if}
            {#if waits.length > 0}<p class="mt-0.5 text-xs break-words text-faint">{t("ui.activityList.after", { names: waits.join(", ") })}</p>{/if}
          </div>
          {#if a.owner}<Avatar size="xs" label={oneLine(a.owner)} />{/if}
          <Badge tone={look.tone} class="min-w-16 justify-center">{look.text}</Badge>
        </li>
      {/each}
    </ul>
  {/if}
</section>
