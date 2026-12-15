// The Review of a finished piece of work (ADR-0103): what changed, the problems found, what the agents above decided, and what waits in
// the outbox for the one confirmation at the end. Pure: the node tests read it, and the screen draws what it returns.
//
// An outbox item's `preview` was written by a tool from what an agent said, and a problem or a judgement is an agent's own words:
// every one of them is shown as one line of plain text (`oneLine`), never as markup, and never decides what is sent. What is sent is
// the call that was shown, named by its hash.
import type { OutboxItem, OutboxState, ReleaseChoice, Released, Severity, Work, WorkJudgement, WorkProblem } from "./api.ts";
import { type Key, t } from "./i18n/index.ts";
import { oneLine } from "./plan.ts";
import type { UiTone } from "./ui/tone.ts";

/** Whether a person can still send or throw away an item: it waits, or its sending failed and nothing is known to have gone out. */
export const isOpenItem = (item: Pick<OutboxItem, "state">): boolean => item.state === "pending" || item.state === "failed";

export interface OutboxGroups {
  /** Waiting, or failed and able to be sent again. */
  open: OutboxItem[];
  /** Being sent when the program stopped: it may already have gone out, and only the person can say. */
  doubt: OutboxItem[];
  /** Sent or thrown away: nothing more to do. */
  closed: OutboxItem[];
}

/** The items of an outbox in the three places a person looks at them, each in the order they were queued. */
export function outboxGroups(items: readonly OutboxItem[]): OutboxGroups {
  const byTime = (a: OutboxItem, b: OutboxItem) => a.queued_at - b.queued_at || a.id.localeCompare(b.id);
  const sorted = [...items].sort(byTime);
  return {
    open: sorted.filter(isOpenItem),
    doubt: sorted.filter((i) => i.state === "releasing"),
    closed: sorted.filter((i) => i.state === "sent" || i.state === "discarded"),
  };
}

/** What is ticked when the list is first shown: what waits. An item whose sending failed is sent again only if the person ticks it. */
export const defaultSelection = (items: readonly OutboxItem[]): Set<string> => new Set(items.filter((i) => i.state === "pending").map((i) => i.id));

/** The ticks that still mean something after the list changed: an item that is gone, or can no longer be sent, is not ticked. */
export const keepSelection = (selected: ReadonlySet<string>, items: readonly OutboxItem[]): Set<string> => new Set(items.filter((i) => isOpenItem(i) && selected.has(i.id)).map((i) => i.id));

/** The items to send, each bound to the hash of the call that was shown: only open items that are ticked, in the order they were queued. */
export function chosenItems(items: readonly OutboxItem[], selected: ReadonlySet<string>): OutboxItem[] {
  return outboxGroups(items).open.filter((i) => selected.has(i.id));
}

/** What the person is sent to the backend as: the item and the hash they saw. */
export const releaseChoices = (chosen: readonly OutboxItem[]): ReleaseChoice[] => chosen.map((i) => ({ item: i.id, call_hash: i.call_hash }));

export interface FinishPlan {
  /** The branch the delivery adds to the repository, or null when there is nothing to add (none made, or already added). */
  branch: string | null;
  /** The branch is already there from an earlier delivery: it is moved on to the new work, not added. */
  moves?: boolean;
  /** The items that will be sent. */
  send: OutboxItem[];
}

/** What the one confirmation will do: add the branch (once), and send what is ticked. Either may be nothing; nothing at all is not a delivery. */
export function finishPlan(input: { branch: string | null; delivered: boolean; before?: boolean; items: readonly OutboxItem[]; selected: ReadonlySet<string> }): FinishPlan {
  const branch = input.delivered ? null : input.branch;
  return { branch, moves: branch !== null && input.before === true, send: chosenItems(input.items, input.selected) };
}

/** Whether the confirmation has anything to do. */
export const hasWork = (plan: FinishPlan): boolean => plan.branch !== null || plan.send.length > 0;

/** The sentences of the confirmation, each a plain statement of one thing that will happen, in the order it happens. The branch goes in first
 * because a push sends it from the repository; nothing is merged, and nothing is sent that is not ticked. */
export function confirmLines(plan: FinishPlan): string[] {
  const lines: string[] = [];
  if (plan.branch !== null) lines.push(t(plan.moves ? "review.confirm.moves" : "review.confirm.branch", { branch: oneLine(plan.branch) }), t("review.confirm.nothingMerged"));
  lines.push(plan.send.length > 0 ? t("review.confirm.sends", { count: plan.send.length }) : t("review.confirm.sendsNothing"));
  return lines;
}

/** What each sent item came to, for the person to read after the confirmation: the preview they saw and what the tool said. */
export interface Outcome {
  item: string;
  preview: string;
  state: OutboxState;
  said: string;
  ok: boolean;
}

export function outcomes(released: readonly Released[], items: readonly OutboxItem[]): Outcome[] {
  const known = new Map(items.map((i) => [i.id, i]));
  return released.map((r) => ({ item: r.item, preview: oneLine(known.get(r.item)?.preview ?? ""), state: r.state, said: oneLine(r.said), ok: r.state === "sent" }));
}

const STATE: Record<OutboxState, { tone: UiTone; key: Key }> = {
  pending: { tone: "warn", key: "review.state.pending" },
  releasing: { tone: "err", key: "review.state.releasing" },
  sent: { tone: "ok", key: "review.state.sent" },
  failed: { tone: "err", key: "review.state.failed" },
  discarded: { tone: "muted", key: "review.state.discarded" },
};
/** How an item's state is shown: a tone and a word (the word is always there, so colour is never alone). */
export const stateLook = (state: OutboxState): { tone: UiTone; text: string } => ({ tone: STATE[state].tone, text: t(STATE[state].key) });

const SEVERITY: Record<Severity, { tone: UiTone; key: Key; rank: number }> = {
  critical: { tone: "err", key: "review.severity.critical", rank: 0 },
  high: { tone: "err", key: "review.severity.high", rank: 1 },
  medium: { tone: "warn", key: "review.severity.medium", rank: 2 },
  low: { tone: "muted", key: "review.severity.low", rank: 3 },
};
export const severityLook = (severity: Severity): { tone: UiTone; text: string } => ({ tone: SEVERITY[severity].tone, text: t(SEVERITY[severity].key) });

const PROBLEM_STATUS: Record<WorkProblem["status"], Key> = {
  open: "review.problem.open",
  investigating: "review.problem.investigating",
  fixed: "review.problem.fixed",
  verified: "review.problem.verified",
  wont_fix: "review.problem.wontFix",
};
export const problemStatusText = (status: WorkProblem["status"]): string => t(PROBLEM_STATUS[status]);

/** Whether a problem is still standing: nothing proved the fix and nobody decided to leave it. */
export const isStanding = (p: Pick<WorkProblem, "status">): boolean => p.status !== "verified" && p.status !== "wont_fix";

/** The problems, the most serious standing ones first, then the closed ones, each group oldest first. */
export function sortedProblems(problems: readonly WorkProblem[]): WorkProblem[] {
  return [...problems].sort((a, b) => Number(!isStanding(a)) - Number(!isStanding(b)) || SEVERITY[a.severity].rank - SEVERITY[b.severity].rank || a.at - b.at || a.id - b.id);
}

/** How many problems still stand, for the title of the card. */
export const standingCount = (problems: readonly WorkProblem[]): number => problems.filter(isStanding).length;

export interface SuperiorRow {
  /** The approval it decided, which stays the proof. */
  key: string;
  /** The agent that asked, or `null` when the record does not say. */
  asker: string | null;
  /** The agent above that gave it, read from the record's reason (`<name>@<run> gave <access>: <why>`), or `null` when it does not parse. */
  granter: string | null;
  /** What was given. */
  access: string | null;
  /** The reason the granter wrote, or the whole reason when it does not parse. */
  why: string;
  at: number;
}

const GAVE = /^([^@\s]+)@\S+ gave ([\s\S]+?)(?:: ([\s\S]*)|:)?$/;

/** What the agents above decided, newest first: who asked, who gave, what and why. Only decisions of a superior; the coordinator's own
 * verdicts about approvals are another list. */
export function superiorRows(judgements: readonly WorkJudgement[] | undefined): SuperiorRow[] {
  return (judgements ?? [])
    .filter((j) => j.verdict === "superior")
    .sort((a, b) => b.at - a.at)
    .map((j) => {
      const found = GAVE.exec(j.reason);
      return {
        key: j.approval,
        asker: j.agent ? oneLine(j.agent) : null,
        granter: found ? oneLine(found[1]) : null,
        access: found ? oneLine(found[2]).trim() : null,
        why: found ? oneLine(found[3] ?? "") : oneLine(j.reason),
        at: j.at,
      };
    });
}

/** Whether the work has anything for the Review: it handed something over, or its outbox is not empty. */
export const reviewable = (work: Pick<Work, "deliverable" | "status">, outbox: readonly OutboxItem[]): boolean => work.deliverable !== null || outbox.length > 0;

/** Whether the branch is in the person's repository. */
export const isDelivered = (work: Pick<Work, "deliverable">): boolean => work.deliverable?.delivered_at != null;
