<script lang="ts">
  import { t } from "../i18n/index.ts";
  import type { Snippet } from "svelte";
  import { fade, fly } from "svelte/transition";

  import Icon from "./Icon.svelte";
  import IconButton from "./IconButton.svelte";
  import { cn } from "./cn.ts";
  import { portal, trapFocus } from "./actions.ts";
  import { place } from "./stack.ts";

  /** A sheet that slides in from the right, for looking at one thing next to the list it came from. */
  let {
    open = $bindable(false),
    title,
    subtitle,
    icon,
    width = "md",
    below = false,
    onclose,
    leading,
    actions,
    footer,
    children,
  }: {
    open?: boolean;
    title: string;
    subtitle?: string;
    icon?: string;
    width?: "md" | "lg" | "panel";
    /** Start under the top bar instead of over it, so the bar and its search stay in reach. */
    below?: boolean;
    onclose?: () => void;
    leading?: Snippet;
    actions?: Snippet;
    footer?: Snippet;
    children?: Snippet;
  } = $props();

  const uid = $props.id();
  const widths = { md: "w-[480px]", lg: "w-[640px]", panel: "w-[460px]" };

  function close() {
    open = false;
    onclose?.();
  }

  // Escape closes what is on top and nothing under it: a dialog over this sheet, or the command palette, answers it first.
  const here = place();
  $effect(() => {
    if (!open) return;
    here.enter();
    return here.leave;
  });
  function escape(e: KeyboardEvent) {
    if (!open || e.key !== "Escape" || e.defaultPrevented || !here.isTop()) return;
    close();
  }
</script>

<svelte:window onkeydown={escape} />

{#if open}
  <div use:portal class={cn("fixed inset-x-0 bottom-0 z-40 m-0!", below ? "top-13" : "top-0")} transition:fade={{ duration: 140 }}>
    <button type="button" class="absolute inset-0 cursor-default bg-black/35" aria-label={t("common.close")} tabindex="-1" onclick={close}></button>
  </div>
  <div
    role="dialog"
    aria-modal="true"
    aria-labelledby="{uid}-title"
    use:portal
    use:trapFocus
    transition:fly={{ x: 40, duration: 200, opacity: 0.4 }}
    class={cn("fixed right-0 bottom-0 z-50 m-0! flex max-w-full flex-col border-l border-line bg-elevated shadow-3", below ? "top-13" : "top-0", widths[width])}
  >
    <header class="flex items-start gap-3 border-b border-line px-5 py-4">
      {#if leading}{@render leading()}{:else if icon}<Icon name={icon} size={18} class="mt-0.5 text-accent-ink" />{/if}
      <div class="min-w-0 flex-1">
        <h2 id="{uid}-title" data-autofocus tabindex="-1" class="truncate text-xl font-semibold outline-none">{title}</h2>
        {#if subtitle}<p class="mt-0.5 truncate text-sm text-muted">{subtitle}</p>{/if}
      </div>
      {@render actions?.()}
      <IconButton label={t("common.close")} icon="x" size="sm" onclick={close} />
    </header>
    <div class="min-h-0 flex-1 overflow-y-auto">{@render children?.()}</div>
    {#if footer}<footer class="flex items-center justify-end gap-2 border-t border-line bg-panel-2 px-5 py-3">{@render footer()}</footer>{/if}
  </div>
{/if}
