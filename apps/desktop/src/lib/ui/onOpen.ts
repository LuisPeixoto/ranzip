// A dialog fills its fields when it opens, and only then. What it fills them from (a worker, the organisation, a team) is read
// again by the screens behind it every few seconds; if filling followed those reads, it would wipe what a person is typing.

/** Calls `fill` on the step from closed to open, and not again until the dialog was closed. */
export function openingEdge(): (open: boolean, fill: () => void) => void {
  let wasOpen = false;
  return (open, fill) => {
    const opening = open && !wasOpen;
    wasOpen = open;
    if (opening) fill();
  };
}

/** Calls `fill` when `key` names something other than the last thing it named. A record read again is the same thing under a new
 * object, so what a person typed for it stays. `null` (nothing shown) changes nothing. */
export function changeEdge(): (key: string | null, fill: () => void) => void {
  let last: string | null = null;
  return (key, fill) => {
    if (key === null || key === last) return;
    last = key;
    fill();
  };
}
