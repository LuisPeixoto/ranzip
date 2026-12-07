<script lang="ts">
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";
  import { FLAME } from "./logo.ts";

  /**
   * The Ranzip mark: the flame on a tile filled with the brand gradient. `sm` is 28 px and sits beside the wordmark in the toolbar, `lg` is
   * 56 px for empty states and the About screen. Pass `wordmark` to set Ranzip beside the small tile. An empty state passes `icon` to show
   * its screen's icon on the same tile instead of the flame. Never recolour the tile.
   */
  let {
    size = "sm",
    icon,
    wordmark = false,
    class: klass = "",
  }: { size?: "sm" | "lg"; icon?: string; wordmark?: boolean; class?: string } = $props();
</script>

<span class={cn("inline-flex items-center gap-2.5", klass)}>
  <span
    class={cn("brand-gradient brand-tile relative grid shrink-0 place-items-center", size === "sm" ? "size-7 rounded-lg" : "size-14 rounded-2xl")}
    aria-hidden={wordmark ? "true" : undefined}
  >
    {#if icon}
      <Icon name={icon} size={size === "sm" ? 15 : 26} stroke={size === "sm" ? 2 : 1.8} />
    {:else}
      <!-- The viewBox is the whole tile, so the flame sits in it as it does in the application icon. -->
      <svg class="size-full" viewBox="0 0 1024 1024" aria-hidden="true"><path fill="currentColor" d={FLAME} /></svg>
    {/if}
  </span>
  {#if wordmark}<span class="text-lg font-semibold tracking-tight">Ranzip</span>{/if}
</span>
