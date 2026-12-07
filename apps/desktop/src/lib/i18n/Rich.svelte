<script lang="ts">
  import type { Snippet } from "svelte";
  import { type Args, type Key, parts } from "./index.ts";

  /**
   * A message with parts the screen draws: `<Rich id="x.y">{#snippet command()}<code>ranzip serve</code>{/snippet}</Rich>` puts the
   * snippet where the sentence says `{command}`. The whole sentence stays one message, so a translation orders it as its language does.
   */
  let { id, args, ...slots }: { id: Key; args?: Args; [slot: string]: unknown } = $props();
</script>

{#each parts(id, args) as part, i (i)}{#if "slot" in part}{#if slots[part.slot]}{@render (slots[part.slot] as Snippet)()}{:else}{`{${part.slot}}`}{/if}{:else}{part.text}{/if}{/each}
