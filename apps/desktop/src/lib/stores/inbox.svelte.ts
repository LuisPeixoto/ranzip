// What waits for a person. Approvals are fed by the runs store each time it refreshes; servers that want a review come from the Integrations store.
import type { Execution, Plan, TaskNeed, TreeApproval, WfWait } from "../api.ts";
import { type InboxItem, approvalItems, askItems, oldestFirst, planItems, serverItems, taskItems, workItems, workflowItems } from "../inbox.ts";
import { asks } from "./asks.svelte.ts";
import { integrations } from "./integrations.svelte.ts";
import { learning } from "./learning.svelte.ts";
import { work } from "./work.svelte.ts";
import { workflows } from "./workflows.svelte.ts";

class InboxStore {
  approvals = $state<InboxItem[]>([]);
  /** Workflows that stopped for a person. */
  waits = $state<InboxItem[]>([]);
  /** Tasks that need you. */
  tasks = $state<InboxItem[]>([]);
  /** Plans of the assistant that wait for your answer, and steps of plans that ask again. */
  plans = $state<InboxItem[]>([]);

  /** Oldest ask first. */
  get all(): InboxItem[] {
    return oldestFirst([...this.approvals, ...askItems(asks.list), ...this.waits, ...this.tasks, ...this.plans, ...workItems(work.rows), ...work.outboxInbox, ...serverItems(integrations.servers)]);
  }

  get count(): number {
    return this.approvals.length + asks.list.length + this.waits.length + this.tasks.length + this.plans.length + work.waiting + work.outboxInbox.length + serverItems(integrations.servers).length + learning.waiting.length;
  }

  setWaits(waits: readonly WfWait[]): void {
    const names = Object.fromEntries((workflows.overview?.cards ?? []).map((c) => [c.workflow.id, c.workflow.slug]));
    this.waits = workflowItems(waits, names);
  }

  setPlans(plans: readonly Plan[]): void {
    this.plans = planItems(plans);
  }

  setTasks(needs: readonly TaskNeed[]): void {
    this.tasks = taskItems(needs);
  }

  setApprovals(runs: readonly Execution[], byRoot: Record<string, TreeApproval[]>): void {
    this.approvals = approvalItems(runs, byRoot);
  }
}

export const inbox = new InboxStore();
