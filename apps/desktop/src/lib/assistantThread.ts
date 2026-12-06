// What the Assistant screen draws from a conversation (ADR-0090): the person's messages, the assistant's reads folded into one
// line, its answers, and a card for each plan a run proposed. Pure, so the node tests read it.
import type { Plan, ThreadRun, ToolCall } from "./api.ts";
import { type Live, type ThreadItem, buildThread } from "./thread.ts";

/** The tool the assistant proposes with. A proposal that worked is the plan card, so the call is not shown; one that was refused is,
 * with the reads, because the answer may say that a plan was made. */
export const PROPOSE = "plan.propose";

export type AssistantItem =
  | Exclude<ThreadItem, { kind: "tool" }>
  /** Reads that follow each other, folded into one line that opens to the exact calls. */
  | { kind: "reads"; id: string; runId: string; calls: ToolCall[] }
  /** The plans a run proposed, as ids: the card of each is drawn from the plan itself. */
  | { kind: "plans"; id: string; runId: string; plans: string[] };

/** The ids of the plans each run proposed, oldest first. */
function proposedBy(plans: Plan[]): Map<string, string[]> {
  const out = new Map<string, string[]>();
  for (const plan of [...plans].sort((a, b) => a.created_at - b.created_at)) {
    out.set(plan.proposed_by, [...(out.get(plan.proposed_by) ?? []), plan.id]);
  }
  return out;
}

export function buildAssistantThread(runs: ThreadRun[], plans: Plan[], live: Live | null = null): AssistantItem[] {
  const proposed = proposedBy(plans);
  const items: AssistantItem[] = [];
  let reads: Extract<AssistantItem, { kind: "reads" }> | null = null;
  const closeRun = (runId: string) => {
    reads = null;
    const ids = proposed.get(runId);
    if (ids) items.push({ kind: "plans", id: `${runId}:plans`, runId, plans: ids });
  };
  let current: string | null = null;
  for (const item of buildThread(runs, live)) {
    if (current !== null && current !== item.runId) closeRun(current);
    current = item.runId;
    if (item.kind !== "tool") {
      reads = null;
      items.push(item);
    } else if (item.call.tool !== PROPOSE || item.call.status === "failed") {
      if (reads) reads.calls.push(item.call);
      else {
        reads = { kind: "reads", id: `${item.id}:reads`, runId: item.runId, calls: [item.call] };
        items.push(reads);
      }
    }
  }
  if (current !== null) closeRun(current);
  return items;
}
