<script lang="ts">
  import type { Snippet } from "svelte";

  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";

  let {
    title,
    icon,
    step,
    padding = "md",
    interactive = false,
    bare = false,
    actions,
    footer,
    class: klass = "",
    children,
  }: {
    title?: string;
    icon?: string;
    /** The place of this card among the steps of a form, shown instead of an icon. */
    step?: number;
    padding?: "none" | "sm" | "md";
    interactive?: boolean;
    /** Inside a section that already has a frame and names it: no frame and no title, only the actions and the content. */
    bare?: boolean;
    actions?: Snippet;
    footer?: Snippet;
    class?: string;
    children?: Snippet;
  } = $props();

  const pad = { none: "", sm: "p-3", md: "p-4" };
</script>

<section
  class={cn(
    !bare && "overflow-hidden rounded-2xl border border-line bg-panel shadow-card",
    interactive && "transition duration-150 ease-out hover:-translate-y-px hover:border-line-strong hover:shadow-3",
    klass,
  )}
>
  {#if bare}
    {#if actions}<div class="mb-3 flex justify-end gap-2">{@render actions()}</div>{/if}
  {:else if title || actions}
    <header class="flex items-center gap-2 border-b border-line-soft bg-panel-2 px-4 py-3">
      {#if step !== undefined}<span class="tnum grid size-5.5 shrink-0 place-items-center rounded-full bg-accent text-xs font-semibold text-accent-fg" aria-hidden="true">{step}</span>
      {:else if icon}<Icon name={icon} size={15} class="text-accent-ink" />{/if}
      <h3 class="min-w-0 flex-1 truncate text-base font-semibold">{title}</h3>
      {@render actions?.()}
    </header>
  {/if}
  <div class={bare ? "" : pad[padding]}>{@render children?.()}</div>
  {#if footer}<footer class="border-t border-line-soft bg-panel-2 px-4 py-2.5">{@render footer()}</footer>{/if}
</section>
