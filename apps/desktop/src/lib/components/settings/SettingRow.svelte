<script lang="ts">
  import type { Snippet } from "svelte";

  /** One setting of a panel: what it is, what it means and the control that changes it. */
  let { id, title, hint, children }: { id?: string; title: string; hint?: string; children: Snippet } = $props();
</script>

<div {id} tabindex="-1" class="flex flex-wrap items-center gap-3 border-t border-line-soft px-5 py-4 first:border-t-0">
  <div class="min-w-0 flex-1 basis-56">
    <p class="text-md font-medium">{title}</p>
    {#if hint}<p class="text-sm text-muted">{hint}</p>{/if}
  </div>
  {@render children()}
</div>
