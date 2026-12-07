<script lang="ts">
  import type { Snippet } from "svelte";

  import BrandMark from "./BrandMark.svelte";
  import { cn } from "./cn.ts";

  /**
   * What a screen shows before it has anything: an icon tile, one sentence and the first action. It takes the width of its area, and its
   * height too when its place gives it one (`flex-1` inside a `<Page fill>`). `children` holds more of what a person can start with.
   */
  let {
    icon = "sparkles",
    title,
    text,
    actions,
    children,
    class: klass = "",
  }: { icon?: string; title: string; text?: string; actions?: Snippet; children?: Snippet; class?: string } = $props();
</script>

<div class={cn("relative flex w-full flex-col items-center justify-center overflow-hidden rounded-2xl border border-dashed border-line-strong bg-panel px-6 py-10 text-center", klass)}>
  <span class="glow -top-16 left-1/2 h-36 w-72 -translate-x-1/2" aria-hidden="true"></span>
  <BrandMark size="lg" {icon} />
  <h3 class="relative mt-3.5 text-xl font-semibold">{title}</h3>
  {#if text}<p class="relative mt-1.5 max-w-[40ch] text-base leading-relaxed text-muted">{text}</p>{/if}
  {#if actions}<div class="relative mt-4 flex flex-wrap justify-center gap-2">{@render actions()}</div>{/if}
  {#if children}<div class="relative mt-6 w-full">{@render children()}</div>{/if}
</div>
