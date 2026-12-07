<script lang="ts">
  import type { Snippet } from "svelte";

  import { cn } from "./cn.ts";

  /**
   * The scrolling body of a screen. It has no maximum width: a screen uses the window, and only running text keeps its measure.
   * Its padding grows with the room it has, and what is inside can ask about the same room with `@page-md:`, `@page-wide:` and `@page-lg:`.
   * `fill` makes it a column at least as tall as the window, so an empty state or a canvas can take what is left with `flex-1`.
   * `footer` is a bar that stays at the bottom while the screen scrolls, and room is kept for it. Not with `fill`.
   */
  let { fill = false, class: klass = "", children, footer }: { fill?: boolean; class?: string; children: Snippet; footer?: Snippet } = $props();
</script>

<div class={cn("@container h-full min-h-0 overflow-y-auto", footer && "flex flex-col")}>
  <div
    data-page
    class={cn(
      "p-6 @page-md:px-8 @page-md:py-7 @page-lg:px-10 @page-lg:py-8",
      fill && "flex min-h-full flex-col",
      // Grown to the window, so the bar is at the bottom of a short screen too.
      footer && "grow shrink-0 pb-28 @page-md:pb-28 @page-lg:pb-28",
      klass,
    )}
  >
    {@render children()}
  </div>
  {#if footer}<div class="pointer-events-none sticky bottom-0 z-10 flex justify-center px-6 pb-5 @page-md:px-8 @page-lg:px-10">{@render footer()}</div>{/if}
</div>
