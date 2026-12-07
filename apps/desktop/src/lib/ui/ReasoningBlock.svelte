<script lang="ts">
  import { t } from "../i18n/index.ts";
  import Icon from "./Icon.svelte";
  import { cn } from "./cn.ts";

  /** What a model was thinking. Plain text, folded away until a person wants it (design: ReasoningBlock). */
  let { text, live = false, cut = false, class: klass = "" }: { text: string; live?: boolean; cut?: boolean; class?: string } = $props();
  let open = $state(false);
  const panel = $props.id();
</script>

<div class={cn("rounded-xl border border-line bg-panel-2", klass)}>
  <button type="button" class="flex w-full items-center gap-2 rounded-xl px-3 py-2 text-left text-sm text-muted transition hover:bg-hover hover:text-fg" aria-expanded={open} aria-controls={open ? panel : undefined} onclick={() => (open = !open)}>
    <Icon name="sparkles" size={14} />
    <span class="font-medium">{t("ui.reasoningBlock.reasoning")}</span>
    {#if live}<span class="size-1.5 animate-pulse rounded-full bg-accent-ink" aria-hidden="true"></span><span class="sr-only">{t("ui.reasoningBlock.arriving")}</span>{/if}
    <Icon name={open ? "chevron-down" : "chevron-right"} size={14} class="ml-auto" />
  </button>
  {#if open}
    <div id={panel} class="selectable max-h-64 overflow-y-auto border-t border-line-soft px-3 py-2 text-sm whitespace-pre-wrap text-muted">{text}</div>
    {#if cut}<p class="border-t border-line-soft px-3 py-1.5 text-xs text-faint">{t("ui.reasoningBlock.cut")}</p>{/if}
  {/if}
</div>
