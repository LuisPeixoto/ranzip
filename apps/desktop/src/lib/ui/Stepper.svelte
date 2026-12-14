<script lang="ts">
  import { t } from "../i18n/index.ts";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";

  /** Where a person is in a short flow. Steps before the current one are done. */
  let { steps, current, class: klass = "" }: { steps: { label: string; hint?: string }[]; current: number; class?: string } = $props();

  // Four or five names do not fit side by side in a narrow column: there the numbers stay and only the current step is named.
  const tight = $derived(steps.length > 3);
</script>

<div class={cn("@container", klass)}>
<ol class="flex items-start gap-2" aria-label={t("common.progress")}>
  {#each steps as step, i (step.label)}
    {@const done = i < current}
    {@const here = i === current}
    <li class="relative flex min-w-0 flex-1 flex-col gap-1.5" aria-current={here ? "step" : undefined}>
      <div class="flex items-center gap-2">
        <span
          class={cn(
            "grid size-6 shrink-0 place-items-center rounded-full border-[1.5px] text-xs font-semibold transition duration-200",
            done && "border-accent-ink bg-accent text-accent-fg",
            here && "border-accent-ink bg-panel text-accent-ink shadow-[var(--ring)]",
            !done && !here && "border-line-strong bg-panel text-muted",
          )}
        >
          {#if done}<Icon name="check" size={13} stroke={2.4} />{:else}<span class="tnum">{i + 1}</span>{/if}
        </span>
        {#if i < steps.length - 1}<span class={cn("h-px flex-1", done ? "bg-accent-ink" : "bg-line")}></span>{/if}
      </div>
      <p class={cn("text-sm font-medium", tight ? "sr-only @lg:not-sr-only" : "truncate", here ? "text-fg" : "text-muted")}>{step.label}<span class="sr-only">{done ? t("ui.stepper.done") : here ? t("ui.stepper.current") : ""}</span></p>
      {#if step.hint}<p class={cn("truncate text-xs text-muted", tight && "hidden @lg:block")}>{step.hint}</p>{/if}
    </li>
  {/each}
</ol>
{#if tight && steps[current]}
  <p class="mt-2 text-sm font-medium break-words @lg:hidden" aria-hidden="true">{t("ui.stepper.at", { n: current + 1, count: steps.length, label: steps[current].label })}</p>
{/if}
</div>
