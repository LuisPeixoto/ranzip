import { untrack } from "svelte";
import { openingEdge } from "./onOpen.ts";

/**
 * Runs `fill` each time a dialog opens. Only `isOpen` is followed: `fill` may read anything, and a later change to what it read
 * does not run it again.
 */
export function onOpen(isOpen: () => boolean, fill: () => void): void {
  const edge = openingEdge();
  $effect(() => {
    const open = isOpen();
    untrack(() => edge(open, fill));
  });
}
