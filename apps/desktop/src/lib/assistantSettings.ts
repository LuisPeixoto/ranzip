// The assistant's limits as a person types them (Settings › Assistant, ADR-0090). Pure: the node tests read it.

/** The most steps one answer may take, as the backend allows. */
export const MAX_STEPS = 100;

/** A price typed in dollars as millionths of a dollar. Empty is `null`, no limit of its own; anything that is not a price above
 * zero is `undefined`, so the card can say what is wrong instead of saving something else. */
export function costToMicros(text: string): number | null | undefined {
  const typed = text.trim().replace(/^\$/, "").replace(",", ".");
  if (typed === "") return null;
  const match = /^(\d+)(?:\.(\d{1,6}))?$/.exec(typed);
  if (!match) return undefined;
  const micros = Number(match[1]) * 1_000_000 + Number((match[2] ?? "").padEnd(6, "0"));
  return Number.isSafeInteger(micros) && micros > 0 ? micros : undefined;
}

/** A stored limit as the person would type it. */
export function microsToCost(micros: number | null): string {
  if (micros === null) return "";
  return (micros / 1_000_000).toFixed(6).replace(/\.?0+$/, "");
}

/** The number of steps typed, or `undefined` when it is not a whole number from 1 to 100. */
export function stepsFrom(text: string): number | undefined {
  const typed = text.trim();
  if (!/^\d+$/.test(typed)) return undefined;
  const steps = Number(typed);
  return steps >= 1 && steps <= MAX_STEPS ? steps : undefined;
}
