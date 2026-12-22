<script lang="ts">
  import type { Snippet } from "svelte";

  import { Icon } from "../ui/index.ts";

  /** A choice of the composer with its question written inside it. */
  let { label, value, onchange, children }: { label: string; value: string; onchange: (value: string) => void; children: Snippet } = $props();
</script>

<label class="relative flex h-8 min-w-0 max-w-72 items-center gap-1.5 rounded-lg border border-line bg-panel pl-2.5 text-base transition duration-150 hover:border-line-strong focus-within:border-accent-ink">
  <span class="shrink-0 text-muted">{label}</span>
  <select {value} onchange={(e) => onchange(e.currentTarget.value)} class="min-w-0 cursor-pointer appearance-none truncate bg-transparent pr-7 font-medium outline-none">
    {@render children()}
  </select>
  <Icon name="chevron-down" size={14} class="pointer-events-none absolute right-2 text-faint" />
</label>
