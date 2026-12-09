<script lang="ts">
  import Avatar from "./Avatar.svelte";
  import { cn } from "./cn.ts";

  /**
   * A worker in the organisation: its face, name, role, status and three figures. A person's card is dashed with a round avatar, so
   * a person is never taken for an agent (design system: WorkerCard).
   */
  let {
    name,
    role,
    emoji = "🤖",
    color = "accent",
    image = null,
    status = null,
    human = false,
    initials,
    rank = "",
    figures,
    selected = false,
    onclick,
    label,
    class: klass = "",
  }: {
    name: string;
    role: string;
    emoji?: string;
    color?: string;
    image?: string | null;
    status?: "ok" | "warn" | "err" | null;
    human?: boolean;
    initials?: string;
    /** A small word after the role: its rank, when it has one. It never moves the card. */
    rank?: string;
    figures: [value: string, label: string][];
    selected?: boolean;
    onclick?: () => void;
    label?: string;
    class?: string;
  } = $props();
</script>

<button
  type="button"
  {onclick}
  aria-pressed={selected}
  aria-label={label}
  class={cn(
    "flex w-49 flex-col gap-2.5 rounded-xl border bg-panel p-3 text-left shadow-2 transition duration-150 ease-out outline-none hover:border-line-strong focus-visible:ring-2 focus-visible:ring-accent-ink/60",
    human ? "border-dashed border-line" : "border-line",
    selected && "border-accent-ink ring-2 ring-accent-ink/30",
    klass,
  )}
>
  <span class="flex min-w-0 items-center gap-2.5">
    <Avatar {emoji} {color} {image} {human} {initials} {status} class="size-8 rounded-xl {human ? 'rounded-full!' : ''}" />
    <span class="min-w-0">
      <span class="block truncate text-base font-semibold">{name}</span>
      <span class="line-clamp-2 block text-xs leading-snug text-muted">{role}{#if rank}<span class="sr-only">, </span> <span class="ml-0.5 inline-block rounded-full bg-hover px-1.5 text-2xs font-medium text-muted">{rank}</span>{/if}</span>
    </span>
  </span>
  <span class="flex justify-between border-t border-line-soft pt-2 text-2xs text-muted">
    {#each figures as [value, caption] (caption)}
      <span><b class="block text-sm font-semibold text-fg tabular-nums">{value}</b>{caption}</span>
    {/each}
  </span>
</button>
