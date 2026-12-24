import { untrack } from "svelte";
import { changeEdge, openingEdge } from "./onOpen.ts";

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

/**
 * Runs `fill` each time `key` names something else. Use it to clear a form when the thing it answers changes: an effect on the
 * object itself runs on every read of the screen behind it.
 */
export function onChange(key: () => string | null, fill: () => void): void {
  const edge = changeEdge();
  $effect(() => {
    const current = key();
    untrack(() => edge(current, fill));
  });
}
