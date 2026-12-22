<script lang="ts">
  import type { Snippet } from "svelte";

  import { cn } from "./cn.ts";

  /** `tight` leaves no margin under the header, for a screen whose next row (tabs, a toolbar) is spaced by its own container. A margin passed as a class does
   * nothing: classes are only joined, and `mb-6` wins. */
  let {
    title,
    subtitle,
    actions,
    tight = false,
    class: klass = "",
  }: { title: string; subtitle?: string; actions?: Snippet; tight?: boolean; class?: string } = $props();
</script>

<header class={cn("relative flex flex-wrap items-end gap-4 border-b border-line-soft pb-4", tight ? "mb-0" : "mb-6", klass)}>
  <div class="relative min-w-0 grow basis-80">
    <h1 class="text-3xl font-semibold tracking-tight">{title}</h1>
    {#if subtitle}<p class="mt-1 max-w-[62ch] text-base text-muted">{subtitle}</p>{/if}
  </div>
  {#if actions}<div class="relative flex items-center gap-2">{@render actions()}</div>{/if}
</header>
