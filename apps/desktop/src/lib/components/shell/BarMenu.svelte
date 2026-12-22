<script lang="ts">
  import type { Snippet } from "svelte";
  import { tick } from "svelte";
  import { scale } from "svelte/transition";

  /** A panel that hangs from a button of the top bar. Escape or a click outside closes it and gives the focus back. */
  let {
    open = $bindable(false),
    label,
    trigger,
    children,
    class: klass = "",
  }: { open?: boolean; label: string; trigger: Snippet<[{ toggle: () => void; open: boolean }]>; children: Snippet; class?: string } = $props();

  let root = $state<HTMLDivElement | null>(null);
  let panel = $state<HTMLDivElement | null>(null);

  $effect(() => {
    if (open) void tick().then(() => (panel?.querySelector<HTMLElement>("[aria-checked=true]") ?? panel)?.focus());
  });

  function close() {
    open = false;
    root?.querySelector<HTMLElement>("button")?.focus();
  }

  function onkeydown(event: KeyboardEvent) {
    if (!open) return;
    if (event.key === "Escape") {
      event.preventDefault();
      close();
      return;
    }
    if (event.key !== "ArrowDown" && event.key !== "ArrowUp") return;
    const items = [...(panel?.querySelectorAll<HTMLElement>("button") ?? [])];
    if (!items.length) return;
    event.preventDefault();
    const from = items.indexOf(document.activeElement as HTMLElement);
    const to = from < 0 ? (event.key === "ArrowDown" ? 0 : -1) : from + (event.key === "ArrowDown" ? 1 : -1);
    items.at(to % items.length)?.focus();
  }
</script>

<svelte:window {onkeydown} onpointerdown={(e) => { if (open && !root?.contains(e.target as Node)) open = false; }} />

<div bind:this={root} class="relative" onfocusout={(e) => { if (e.relatedTarget && !root?.contains(e.relatedTarget as Node)) open = false; }}>
  {@render trigger({ toggle: () => (open = !open), open })}
  {#if open}
    <div
      bind:this={panel}
      role="group"
      tabindex="-1"
      aria-label={label}
      transition:scale={{ start: 0.97, duration: 150 }}
      class="absolute top-10 right-0 z-40 origin-top-right overflow-hidden rounded-xl border border-line bg-elevated shadow-pop outline-none {klass}"
    >
      {@render children()}
    </div>
  {/if}
</div>
