// What the learning screens work out from the rows (ADR-0085).
import type { AgentSpec, MemoryRow, WaitingMemory } from "./api.ts";

export type LearningMode = "off" | "suggest" | "automatic";

export const modeOf = (spec: AgentSpec): LearningMode => spec.learning?.mode ?? "off";

/** The definition with another way of learning, keeping the model that was chosen for it. */
export function withMode(spec: AgentSpec, mode: LearningMode): AgentSpec {
  const next = { ...spec };
  if (mode === "off") delete next.learning;
  else next.learning = { ...spec.learning, mode };
  return next;
}

/** The definition with another model for learning; an empty one means the model of each run. */
export function withModel(spec: AgentSpec, model: string): AgentSpec {
  if (!spec.learning) return spec;
  const { mode } = spec.learning;
  return { ...spec, learning: model ? { mode, model } : { mode } };
}

/** Why something waits, from what is known about it. */
export function whyItWaits(row: WaitingMemory): "replaces" | "words" | "outside" {
  if (row.replaced.length > 0) return "replaces";
  return row.quote ? "outside" : "words";
}

/** What an agent learned since a moment: what *Forget since* takes back. */
export function learnedSince(rows: readonly MemoryRow[], scope: string, since: number): MemoryRow[] {
  return rows.filter((row) => row.learned && row.scope === scope && row.created_at >= since);
}

/** The first moment of a day written as `YYYY-MM-DD`, in local time; `null` when it is not a day. */
export function startOf(day: string): number | null {
  const match = /^(\d{4})-(\d{2})-(\d{2})$/.exec(day);
  if (!match) return null;
  const [year, month, date] = [Number(match[1]), Number(match[2]), Number(match[3])];
  const at = new Date(year, month - 1, date);
  return at.getMonth() === month - 1 && at.getDate() === date ? at.getTime() : null;
}
