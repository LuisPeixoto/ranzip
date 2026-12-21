<script lang="ts">
  import { cn } from "./cn.ts";
  import { radioKeys } from "./radioKeys.ts";

  /** A few ready values in a row of pills. A radio group, so the arrow keys move the choice. */
  type Option = { value: string; label: string };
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

<div role="radiogroup" aria-label={label} class={cn("flex flex-wrap gap-1.5", klass)}>
  {#each options as option, i (option.value)}
    <button
      type="button"
      role="radio"
      aria-checked={value === option.value}
      tabindex={value === option.value || (!chosen && i === 0) ? 0 : -1}
      {disabled}
      onclick={() => choose(option.value)}
      onkeydown={(e) => radioKeys(e, options.map((o) => o.value), i, choose)}
      class={cn(
        "h-7.5 rounded-full border px-3 text-sm font-medium transition duration-150 disabled:opacity-50",
        value === option.value ? "border-accent-ink/50 bg-accent-soft text-accent-ink" : "border-line bg-panel text-fg hover:border-line-strong",
      )}
    >{option.label}</button>
  {/each}
</div>
