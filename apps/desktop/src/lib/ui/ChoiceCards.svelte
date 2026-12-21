<script lang="ts">
  import { cn } from "./cn.ts";
  import Icon from "./Icon.svelte";
  import { radioKeys } from "./radioKeys.ts";

  /** One choice among a few, each with a name and a sentence. A radio group: the arrow keys move the choice. */
  type Option = { value: string; label: string; description?: string; icon?: string; lang?: string };
  let {
    options,
    value = $bindable(),
    label,
    disabled = false,
    onchange,
    class: klass = "",
  }: { options: Option[]; value: string; label: string; disabled?: boolean; onchange?: (value: string) => void; class?: string } = $props();

  function choose(next: string) {
    if (disabled || next === value) return;
    value = next;
    onchange?.(next);
  }
  const chosen = $derived(options.some((o) => o.value === value));
</script>

<div role="radiogroup" aria-label={label} class={cn("grid grid-cols-[repeat(auto-fit,minmax(15rem,1fr))] gap-2.5", klass)}>
  {#each options as option, i (option.value)}
    <button
      type="button"
      role="radio"
      lang={option.lang}
      aria-checked={value === option.value}
      tabindex={value === option.value || (!chosen && i === 0) ? 0 : -1}
      {disabled}
      onclick={() => choose(option.value)}
      onkeydown={(e) => radioKeys(e, options.map((o) => o.value), i, choose)}
      class={cn(
        "flex items-center gap-3 rounded-xl border p-3 text-left transition duration-150 disabled:opacity-50",
        value === option.value ? "border-accent-ink bg-accent-soft" : "border-line bg-panel hover:border-line-strong",
      )}
    >
      {#if option.icon}<span class="grid size-9 shrink-0 place-items-center rounded-lg bg-hover text-accent-ink"><Icon name={option.icon} size={16} /></span>{/if}
      <span class="min-w-0 flex-1">
        <span class="block text-base font-semibold">{option.label}</span>
        {#if option.description}<span class="block text-sm break-words text-muted">{option.description}</span>{/if}
      </span>
      <span class={cn("grid size-4 shrink-0 place-items-center rounded-full border", value === option.value ? "border-accent-ink" : "border-line-strong")} aria-hidden="true">
        {#if value === option.value}<span class="size-2 rounded-full bg-accent-ink"></span>{/if}
      </span>
    </button>
  {/each}
</div>
