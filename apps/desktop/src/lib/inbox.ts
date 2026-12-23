// What is waiting for a person, in one list: tool approvals anywhere in a tree of runs, and tools or sign-ins MCP servers want a person to review.
// Pure functions, tested in inbox.test.ts.
import type { Approval, Execution, NeedsYou, PendingAsk, Plan, ServerRow, TaskNeed, TreeApproval, WfWait, WorkRow } from "./api.ts";
import { shorten } from "./format.ts";
import { oneLine, stepTitle } from "./plan.ts";

export type InboxItem =
  | {
      kind: "approval";
      id: string;
      /** The run the person started: the answer is given there, even when a sub-run asked. */
      root: string;
      rootPrompt: string;
      /** The run that waits (the root, or a sub-run). */
      execution: string;
      agent: string | null;
      depth: number;
      tool: string;
      /** What the call is about, in a few words: a path, an address, a channel. */
      target: string;
      reason: string;
      at: number;
      approval: Approval;
    }
  | { kind: "server"; id: string; server: string; why: "tools" | "login"; tools: number; at: number }
  | {
      /** An MCP server asks for something while a tool of a run runs. */
      kind: "ask";
      id: string;
      execution: string;
      server: string;
      tool: string;
      what: "model" | "form" | "link";
      at: number;
    }
  | {
      /** A workflow stopped for a person: an approval, a question, or an action that asks first. */
      kind: "workflow";
      id: string;
      run: string;
      workflow: string;
      step: string;
      title: string;
      message: string;
      what: "approval" | "question" | "action";
      at: number;
    }
  | {
      /** A piece of work waits for a person: a question to answer, or an envelope that is spent. */
      kind: "work";
      id: string;
      work: string;
      title: string;
      /** `review`: the design waits for Start. `outbox`: a finished work has items waiting for you to send. `doubt`: one may already have gone out, and only you can say. */
      what: "question" | "review" | "limit" | "outbox" | "doubt";
      /** How many questions wait. */
      questions: number;
      /** How many items wait in the outbox (for `outbox`) or are in doubt (for `doubt`). */
      sends: number;
      at: number;
    }
  | {
      /** A plan of the assistant that waits for your answer, or a step of one that asks again. */
      kind: "plan";
      id: string;
      plan: string;
      /** The conversation the plan is answered in. */
      conversation: string;
      title: string;
      what: "plan" | "step";
      /** The plan's own number for the step (from 0), for a step. */
      step: number | null;
      /** What the step does, for a step. */
      stepTitle: string;
      at: number;
    }
  | {
      /** A task that needs you: it is in Review, or its run failed or waits for an approval. */
      kind: "task";
      id: string;
      key: string;
      title: string;
      project: string;
      why: NeedsYou;
      at: number;
    };

const TARGET_KEYS = ["target", "path", "url", "channel", "repo", "query", "sql", "to", "name", "subject", "title", "content", "text", "message"];

/** What a tool call is about, taken from its arguments: the first of a few well-known keys, else the arguments in brief. */
export function targetOf(args: unknown): string {
  if (args && typeof args === "object") {
    const record = args as Record<string, unknown>;
    for (const key of TARGET_KEYS) {
      const value = record[key];
      if (typeof value === "string" && value.trim()) return shorten(value, 70);
    }
    const text = JSON.stringify(record);
    return text === "{}" ? "" : shorten(text, 70);
  }
  return typeof args === "string" ? shorten(args, 70) : "";
}

/** One item per pending approval found under the runs that wait. */
export function approvalItems(runs: readonly Pick<Execution, "id" | "request">[], byRoot: Readonly<Record<string, TreeApproval[]>>): InboxItem[] {
  return runs.flatMap((run) =>
    (byRoot[run.id] ?? [])
      .filter((t) => t.approval.status === "pending")
      .map((t): InboxItem => ({
        kind: "approval",
        id: t.approval.id,
        root: run.id,
        rootPrompt: run.request.prompt,
        execution: t.execution,
        agent: t.agent,
        depth: t.depth,
        tool: t.approval.tool,
        target: targetOf(t.approval.arguments),
        reason: t.approval.reason,
        at: t.approval.requested_at,
        approval: t.approval,
      })),
  );
}

/** One item per enabled server that wants a person: tools to review, or a sign-in. */
export function serverItems(servers: readonly ServerRow[]): InboxItem[] {
  return servers
    .filter((s) => s.enabled && (s.tools_to_review > 0 || s.state === "needs_login"))
    .map((s): InboxItem => ({ kind: "server", id: `server:${s.name}`, server: s.name, why: s.state === "needs_login" ? "login" : "tools", tools: s.tools_to_review, at: 0 }));
}

/** One item per wait of a workflow that a person must answer (timers are not asked of anyone). */
export function workflowItems(waits: readonly WfWait[], names: Readonly<Record<string, string>> = {}): InboxItem[] {
  return waits
    .filter((w) => w.status === "pending" && w.kind !== "timer")
    .map((w): InboxItem => ({
      kind: "workflow",
      id: w.id,
      run: w.run,
      workflow: names[w.workflow] ?? "",
      step: w.step,
      title: w.title,
      message: w.message,
      what: w.kind as "approval" | "question" | "action",
      at: w.created_at,
    }));
}

/** One item per request of an MCP server that waits for you. */
export function askItems(asks: readonly PendingAsk[]): InboxItem[] {
  return asks.map((a): InboxItem => ({
    kind: "ask",
    id: a.id,
    execution: a.execution_id,
    server: a.server,
    tool: a.tool,
    what: a.ask.kind === "model" ? "model" : a.ask.mode,
    at: a.asked_at,
  }));
}

/** What waits for a person in the assistant's plans: a plan that was proposed and not answered, and each step of a plan being applied
 * that asks again. A plan that is over waits for no one, whatever its steps still say. */
export function planItems(plans: readonly Plan[]): InboxItem[] {
  return plans.flatMap((plan): InboxItem[] => {
    const title = shorten(oneLine(plan.title), 80);
    const base = { kind: "plan" as const, plan: plan.id, conversation: plan.conversation, title, at: plan.updated_at };
    if (plan.status === "proposed") {
      return [{ ...base, id: `plan:${plan.id}`, what: "plan", step: null, stepTitle: "", at: plan.created_at }];
    }
    if (plan.status !== "applying" && plan.status !== "waiting") return [];
    return plan.steps.flatMap((step, index): InboxItem[] =>
      step.status === "waiting"
        ? [{ ...base, id: `plan:${plan.id}:${index}`, what: "step", step: index, stepTitle: shorten(stepTitle(plan, index), 80) }]
        : [],
    );
  });
}

/** One item per piece of work that waits for a person: a question, a design to review, or an envelope that is spent. */
export function workItems(rows: readonly WorkRow[]): InboxItem[] {
  return rows
    .filter((r) => r.status === "waiting_you")
    .map((r): InboxItem => ({ kind: "work", id: `work:${r.id}`, work: r.id, title: shorten(oneLine(r.title), 80), what: r.open_questions > 0 ? "question" : r.stage === "awaiting_approval" ? "review" : "limit", questions: r.open_questions, sends: 0, at: r.updated_at }));
}

/** What a finished piece of work still holds in its outbox: how many items wait, and how many may already have gone out. */
export interface Sends {
  open: number;
  doubt: number;
}

/** One item for each piece of work that is not running and holds something in its outbox: what waits for you to send, and what is in
 * doubt, each its own item because each asks something different of you. Both open the work's Review. */
export function outboxItems(rows: readonly WorkRow[], sends: Readonly<Record<string, Sends>>): InboxItem[] {
  return rows
    .filter((r) => r.status !== "running" && r.status !== "planned")
    .flatMap((r): InboxItem[] => {
      const found = sends[r.id];
      if (!found) return [];
      const base = { kind: "work" as const, work: r.id, title: shorten(oneLine(r.title), 80), questions: 0, at: r.updated_at };
      const items: InboxItem[] = [];
      if (found.doubt > 0) items.push({ ...base, id: `work:${r.id}:doubt`, what: "doubt", sends: found.doubt });
      if (found.open > 0) items.push({ ...base, id: `work:${r.id}:outbox`, what: "outbox", sends: found.open });
      return items;
    });
}

/** Which finished works have to be read to know what their outbox holds: the ones never read, the ones that changed since, and the
 * ones that held something the last time, because sending from a terminal does not change them. The newest `limit` only. */
export function sendsToRead(rows: readonly Pick<WorkRow, "id" | "status" | "updated_at">[], known: Readonly<Record<string, Sends & { at: number }>>, limit = 20): string[] {
  return [...rows]
    .filter((r) => r.status !== "running" && r.status !== "planned")
    .sort((a, b) => b.updated_at - a.updated_at)
    .slice(0, limit)
    .filter((r) => {
      const k = known[r.id];
      return !k || k.at !== r.updated_at || k.open > 0 || k.doubt > 0;
    })
    .map((r) => r.id);
}

/** One item per task that needs a person. */
export function taskItems(needs: readonly TaskNeed[]): InboxItem[] {
  return needs.map((n): InboxItem => ({ kind: "task", id: `task:${n.key}`, key: n.key, title: n.title, project: n.project_name, why: n.needs, at: n.at }));
}

/** Oldest ask first, as the design system says: what has a time (approvals, workflow waits) by time, then servers (which have none) by name. */
export function oldestFirst(items: readonly InboxItem[]): InboxItem[] {
  const timed = (i: InboxItem) => i.kind !== "server";
  return [...items].sort((a, b) => {
    if (timed(a) !== timed(b)) return timed(a) ? -1 : 1;
    if (timed(a)) return a.at - b.at || a.id.localeCompare(b.id);
    return a.id.localeCompare(b.id);
  });
}
