/** The keys of a radio group: the arrows, Home and End move the choice and the focus goes with it. */
export function radioIndex(key: string, index: number, count: number): number | null {
  if (key === "ArrowRight" || key === "ArrowDown") return (index + 1) % count;
  if (key === "ArrowLeft" || key === "ArrowUp") return (index - 1 + count) % count;
  if (key === "Home") return 0;
  if (key === "End") return count - 1;
  return null;
}

export function radioKeys(event: KeyboardEvent, values: string[], index: number, choose: (value: string) => void): void {
  const next = radioIndex(event.key, index, values.length);
  if (next === null) return;
  event.preventDefault();
  choose(values[next]);
  (event.currentTarget as HTMLElement).parentElement?.querySelectorAll<HTMLElement>('[role="radio"]')[next]?.focus();
}
