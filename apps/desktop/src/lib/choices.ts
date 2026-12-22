// What the pickers offer, worked out from what the program knows. Pure: the node tests read it.
import type { ModelRow } from "./api.ts";

/** One step up or down, kept inside the bounds and free of the noise of binary fractions. */
export function stepped(value: number, by: number, min: number, max: number): number {
  return Math.min(max, Math.max(min, Math.round((value + by) * 1_000_000) / 1_000_000));
}

export type PickKind = "free" | "cheap" | "capable" | "local";
export interface ModelPick {
  kind: PickKind;
  model: ModelRow;
}

const total = (m: ModelRow) => (m.input_price ?? 0) + (m.output_price ?? 0);

/** At most three models worth offering by name, each with what sets it apart. Only usable models are offered, and a label is
 * given only when the data says so: *free* and *cheapest* need a known price, *most capable* needs tiers that differ. */
export function modelPicks(models: readonly ModelRow[]): ModelPick[] {
  const usable = models.filter((m) => m.usable);
  const byPrice = usable.filter((m) => !m.local && m.price_known).sort((a, b) => total(a) - total(b) || a.reference.localeCompare(b.reference));
  const tiers = usable.map((m) => m.tier).filter((t) => t > 0);
  const top = Math.max(0, ...tiers);
  const best = tiers.some((t) => t < top)
    ? usable.filter((m) => m.tier === top).sort((a, b) => Number(!a.price_known) - Number(!b.price_known) || total(a) - total(b) || a.reference.localeCompare(b.reference))[0]
    : undefined;
  const found: [PickKind, ModelRow | undefined][] = [
    ["free", byPrice.find((m) => total(m) === 0)],
    ["cheap", byPrice.find((m) => total(m) > 0)],
    ["capable", best],
    ["local", usable.find((m) => m.local)],
  ];
  const picks: ModelPick[] = [];
  for (const [kind, model] of found) {
    if (model && picks.length < 3 && !picks.some((p) => p.model.reference === model.reference)) picks.push({ kind, model });
  }
  return picks;
}

export type OfferKind = "fast" | "balanced" | "capable";

interface Offerable {
  id: string;
  input_price: number | null;
  output_price: number | null;
  /** The catalogue's quality tier from 1 to 5; `0` when it has none. */
  tier: number;
}

/** Three models to show a person before they connect a provider: the cheapest, one of the middle tier and the cheapest of the top
 * tier. Only priced models, and only what the data tells apart. */
export function providerOffers<T extends Offerable>(models: readonly T[]): { kind: OfferKind; model: T }[] {
  const price = (m: T) => (m.input_price ?? 0) + (m.output_price ?? 0);
  // A dated id is a snapshot of a model that is also listed by its name, so it is not offered.
  const priced = models.filter((m) => !/-\d{8}$/.test(m.id) && m.input_price !== null && m.output_price !== null).sort((a, b) => price(a) - price(b) || a.id.localeCompare(b.id));
  const tiers = [...new Set(priced.map((m) => m.tier).filter((t) => t > 0))].sort((a, b) => b - a);
  const fast = priced[0];
  const capable = tiers.length > 1 ? priced.find((m) => m.tier === tiers[0]) : undefined;
  const balanced = tiers.length > 2 ? priced.find((m) => m.tier === tiers[Math.floor(tiers.length / 2)]) : undefined;
  const found: [OfferKind, T | undefined][] = [["fast", fast], ["balanced", balanced], ["capable", capable]];
  return found.flatMap(([kind, model], i) => (model && !found.slice(0, i).some(([, other]) => other === model) ? [{ kind, model }] : []));
}
