// What a piece of work looks like on a screen (ADR-0092). Pure: the node tests read it, and the cards draw what it returns.
//
// Every sentence is written here from the record, in the person's language, so no model can phrase it. The words of a model or a
// person that reach a screen (a title, a goal, a summary, a question) are shown on one line, with what could hide or reorder text
// written out as its code.
import type { ActivityStatus, Envelope, PermissionMode, PlanDiff, RoundState, WorkKind, WorkReviewView, WorkRow, WorkStage, WorkStatus } from "./api.ts";
import { type Key, fmt, t } from "./i18n/index.ts";
import { oneLine } from "./plan.ts";

export { oneLine };
import type { IconName } from "./ui/icons.ts";
import type { UiTone } from "./ui/tone.ts";

const STATUS: Record<WorkStatus, { tone: UiTone; icon?: IconName; live: boolean; key: Key }> = {
  planned: { tone: "info", live: false, key: "work.status.planned" },
  running: { tone: "accent", live: true, key: "work.status.running" },
  waiting_you: { tone: "warn", icon: "alert", live: false, key: "work.status.waitingYou" },
  paused: { tone: "muted", live: false, key: "work.status.paused" },
  done: { tone: "ok", icon: "check", live: false, key: "work.status.done" },
  failed: { tone: "err", icon: "x-circle", live: false, key: "work.status.failed" },
  stopped: { tone: "muted", live: false, key: "work.status.stopped" },
};

/** How a state is shown: a tone, a word, and whether something is going on. The word is always there, so colour is never alone. */
export function workLook(status: WorkStatus): { tone: UiTone; text: string; live: boolean; icon?: IconName } {
  const found = STATUS[status];
  return { tone: found.tone, text: t(found.key), live: found.live, icon: found.icon };
}

const KIND: Record<WorkKind, Key> = {
  software: "work.kind.software",
  research: "work.kind.research",
  automation: "work.kind.automation",
  other: "work.kind.other",
};
export const kindLabel = (kind: WorkKind): string => t(KIND[kind] ?? KIND.other);

/** A meter turns warn when 80% of a limit is used and err when it is spent. */
export function meterTone(used: number, limit: number): UiTone {
  if (limit <= 0) return "muted";
  const share = used / limit;
  if (share >= 1) return "err";
  if (share >= 0.8) return "warn";
  return "accent";
}

/** The share of a limit that is used, from 0 to 1. */
export const share = (used: number, limit: number): number => (limit > 0 ? Math.min(1, Math.max(0, used / limit)) : 0);

/** Milliseconds of work as whole minutes, rounded up so that a started minute counts. */
export const minutes = (ms: number): number => Math.ceil(ms / 60_000);

export interface Meter {
  key: "money" | "time" | "rounds";
  label: string;
  used: string;
  limit: string;
  share: number;
  tone: UiTone;
}

/** The three meters of a piece of work: money, time and rounds, each used and limit written out. */
export function meters(row: Pick<WorkRow, "cost_micros" | "max_cost_micros" | "active_ms" | "max_active_minutes" | "rounds" | "max_rounds">): Meter[] {
  const used = minutes(row.active_ms);
  return [
    { key: "money", label: t("work.meter.money"), used: fmt.usd(row.cost_micros), limit: fmt.usd(row.max_cost_micros), share: share(row.cost_micros, row.max_cost_micros), tone: meterTone(row.cost_micros, row.max_cost_micros) },
    { key: "time", label: t("work.meter.time"), used: t("work.minutes", { count: used }), limit: t("work.minutes", { count: row.max_active_minutes }), share: share(used, row.max_active_minutes), tone: meterTone(used, row.max_active_minutes) },
    { key: "rounds", label: t("work.meter.rounds"), used: fmt.number(row.rounds), limit: fmt.number(row.max_rounds), share: share(row.rounds, row.max_rounds), tone: meterTone(row.rounds, row.max_rounds) },
  ];
}

/** One line for what a piece of work is doing, from the record alone. */
export function nowLine(row: Pick<WorkRow, "status" | "rounds" | "open_questions" | "handed_over" | "files_changed" | "note">): string {
  if (row.open_questions > 0) return t("work.line.asksYou", { count: row.open_questions });
  switch (row.status) {
    case "running":
    case "planned":
      return t("work.line.round", { round: Math.max(1, row.rounds) });
    case "waiting_you":
      return row.note ? oneLine(row.note) : t("work.line.waiting");
    case "done":
      return row.handed_over ? t("work.line.branchReady", { count: row.files_changed }) : t("work.line.doneNoBranch");
    case "failed":
      return t("work.line.failed", { round: Math.max(1, row.rounds) });
    case "paused":
      return t("work.line.paused");
    case "stopped":
      return t("work.line.stopped");
  }
}

/** Why a work waits or failed, a sentence a line: what it says now, and the failure of its last round when that is what stopped it. An
 * older round that failed is history, not the reason. */
export function waitingReason(work: { note: string | null; rounds: readonly { failure: string | null }[] }): string[] {
  const said = [work.note, work.rounds.at(-1)?.failure].filter((line): line is string => !!line);
  return [...new Set(said)];
}

/** What a person can do with a piece of work in a state. The answers are on the question and the envelope, not here. */
export function workActions(status: WorkStatus, free = false): { pause: boolean; stop: boolean; continue: boolean; discard: boolean } {
  return {
    pause: status === "running",
    stop: status === "running" || status === "waiting_you" || status === "paused" || status === "planned",
    // A round may not have started for want of a model: `free` says a work that is planned or waiting asks nothing of the person.
    continue: status === "paused" || status === "stopped" || status === "failed" || status === "done" || ((status === "planned" || status === "waiting_you") && free),
    discard: status !== "running",
  };
}

/** What has been spent against the envelope in force, as the platform counts it: after Start, the rounds of the design are not the
 * build's, and what judging calls cost is. */
export function spentOf(work: {
  rounds: readonly { number: number; cost_micros: number; active_ms: number }[];
  design_rounds?: number;
  judging_cost_micros?: number;
}): { cost_micros: number; active_ms: number; rounds: number } {
  const counted = work.rounds.filter((r) => r.number > (work.design_rounds ?? 0));
  return {
    cost_micros: counted.reduce((n, r) => n + r.cost_micros, work.judging_cost_micros ?? 0),
    active_ms: counted.reduce((n, r) => n + r.active_ms, 0),
    rounds: counted.length,
  };
}

/** Work that is not over. */
export const isOpen = (status: WorkStatus): boolean => status === "planned" || status === "running" || status === "waiting_you" || status === "paused";

/** How many pieces of work wait for the person: a question to answer, or an envelope that is spent. */
export const waitingCount = (rows: readonly Pick<WorkRow, "status">[]): number => rows.filter((r) => r.status === "waiting_you").length;

const ACTIVITY: Record<ActivityStatus, { tone: UiTone; icon: IconName; key: Key }> = {
  todo: { tone: "muted", icon: "clock", key: "work.activity.todo" },
  doing: { tone: "accent", icon: "loader", key: "work.activity.doing" },
  blocked: { tone: "warn", icon: "alert", key: "work.activity.blocked" },
  done: { tone: "ok", icon: "check-circle", key: "work.activity.done" },
  failed: { tone: "err", icon: "x-circle", key: "work.activity.failed" },
};
export function activityLook(status: ActivityStatus): { tone: UiTone; icon: IconName; text: string } {
  const found = ACTIVITY[status];
  return { tone: found.tone, icon: found.icon, text: t(found.key) };
}

const ROUND: Record<RoundState, { tone: UiTone; key: Key }> = {
  running: { tone: "accent", key: "work.round.running" },
  done: { tone: "ok", key: "work.round.done" },
  failed: { tone: "err", key: "work.round.failed" },
  cancelled: { tone: "muted", key: "work.round.cancelled" },
};
export const roundLook = (state: RoundState): { tone: UiTone; text: string } => ({ tone: ROUND[state].tone, text: t(ROUND[state].key) });

/** The start of a command line that is allowed, as it is typed. */
export const commandText = (command: string[]): string => command.map(oneLine).join(" ");

export interface EnvelopeChange {
  key: "money" | "time" | "rounds" | "agentsAtOnce" | "disk" | "agents" | "access" | "commands" | "hosts";
  from: string;
  to: string;
  changed: boolean;
  /** It gives the work more: money, time, rounds, agents, disk, or anything it may reach or run. */
  grew: boolean;
}

/** Each part of an envelope before and after, in words, and whether it grew: the comparison a person reads before widening one. */
export function envelopeChanges(before: Envelope, after: Envelope): EnvelopeChange[] {
  const set = (items: string[]) => new Set(items);
  const wider = (a: Set<string>, b: Set<string>) => [...b].some((x) => !a.has(x));
  const text = (items: string[]) => (items.length > 0 ? fmt.series(items.map(oneLine)) : t("work.none"));
  const commandLines = (e: Envelope) => e.commands.map(commandText);
  const list = (key: EnvelopeChange["key"], a: string[], b: string[]): EnvelopeChange => ({ key, from: text(a), to: text(b), changed: a.join("\n") !== b.join("\n"), grew: wider(set(a), set(b)) });
  const figure = (key: EnvelopeChange["key"], a: number, b: number, show: (n: number) => string): EnvelopeChange => ({ key, from: show(a), to: show(b), changed: a !== b, grew: b > a });
  return [
    figure("money", before.max_cost_micros, after.max_cost_micros, (n) => fmt.usd(n)),
    figure("time", before.max_active_minutes, after.max_active_minutes, (n) => t("work.minutes", { count: n })),
    figure("rounds", before.max_rounds, after.max_rounds, (n) => fmt.number(n)),
    figure("agentsAtOnce", before.max_agents, after.max_agents, (n) => fmt.number(n)),
    figure("disk", before.disk_mb, after.disk_mb, (n) => t("work.megabytes", { count: n })),
    list("agents", before.agents, after.agents),
    list("access", before.access, after.access),
    { ...list("commands", commandLines(before), commandLines(after)) },
    list("hosts", before.hosts, after.hosts),
  ];
}

const CHANGE: Record<EnvelopeChange["key"], Key> = {
  money: "work.change.money",
  time: "work.change.time",
  rounds: "work.change.rounds",
  agentsAtOnce: "work.change.agentsAtOnce",
  disk: "work.change.disk",
  agents: "work.change.agents",
  access: "work.change.access",
  commands: "work.change.commands",
  hosts: "work.change.hosts",
};
/** What a row of the comparison is called. */
export const changeLabel = (key: EnvelopeChange["key"]): string => t(CHANGE[key]);

/** The same envelope with more room: what is spent is not given back, and a person may add money, time or rounds. */
export function widened(e: Envelope, grow: { money?: number; minutes?: number; rounds?: number }): Envelope {
  return {
    ...e,
    max_cost_micros: e.max_cost_micros + (grow.money ?? 0),
    max_active_minutes: e.max_active_minutes + (grow.minutes ?? 0),
    max_rounds: e.max_rounds + (grow.rounds ?? 0),
  };
}

/** The command that merges a branch that was added to the repository, as a person types it. */
export const mergeCommand = (branch: string): string => ["git", "merge", "--no-ff", branch].join(" ");

/** The first seven characters of a commit or a fingerprint. */
export const shortId = (id: string): string => id.slice(0, 7);

/** What happens to a call the envelope does not allow on its own. An envelope that says nothing is `automatic`. */
export const modeOf = (e: Pick<Envelope, "permissions">): PermissionMode => e.permissions ?? "automatic";

const MODE: Record<PermissionMode, { tone: UiTone; icon: IconName; name: Key; text: Key }> = {
  contained: { tone: "ok", icon: "shield-check", name: "work.mode.contained", text: "work.mode.containedText" },
  manual: { tone: "warn", icon: "shield", name: "work.mode.manual", text: "work.mode.manualText" },
  automatic: { tone: "info", icon: "shield", name: "work.mode.automatic", text: "work.mode.automaticText" },
  bypass: { tone: "err", icon: "alert", name: "work.mode.bypass", text: "work.mode.bypassText" },
};

/** The mode of an envelope in words: its name, and one sentence that says what it means for the person. The name is always shown. */
export function modeLook(mode: PermissionMode): { tone: UiTone; icon: IconName; name: string; text: string } {
  const found = MODE[mode] ?? MODE.automatic;
  return { tone: found.tone, icon: found.icon, name: t(found.name), text: t(found.text) };
}

/** What each agent of the crew may reach, as the assistant set it: the agents in order, each with its entries. */
export function crewRows(e: Pick<Envelope, "crew">): { agent: string; access: string[] }[] {
  return Object.entries(e.crew ?? {})
    .map(([agent, access]) => ({ agent, access: [...access] }))
    .sort((a, b) => a.agent.localeCompare(b.agent));
}

/** The kind of an outbox entry (`git-push:origin/main` is `git-push`, `chat:slack:#x` is `slack`), or null when it is not one. */
export function outboxKindOf(entry: string): string | null {
  const [head, second] = entry.split(":");
  if (head === "git-push" || head === "jira" || head === "mcp" || head === "http" || head === "db") return head;
  if (head === "repo" && (second === "github" || second === "gitlab")) return second;
  if (head === "chat" && (second === "slack" || second === "discord")) return second;
  return null;
}

/** Whether the person is shown the review: only once the platform says the documents wait for them, never on a review read in another stage. */
export function designReviewing(stage: WorkStage, review: WorkReviewView | null): boolean {
  return stage === "awaiting_approval" && review !== null && review.stage === "awaiting_approval";
}

/** Why Start cannot be pressed now, or `null` when it can. The platform checks all of it again; this only says it before the person tries. */
export function designBlocked(review: WorkReviewView | null, status: WorkStatus): Key | null {
  if (!review || !review.hash) return "work.design.blocked.notReady";
  if (!review.current) return "work.design.blocked.changed";
  if (review.problems.length > 0) return "work.design.blocked.problems";
  if (status === "running") return "work.design.blocked.running";
  if (status !== "waiting_you" && status !== "paused" && status !== "stopped") return "work.design.blocked.status";
  return null;
}

/** The step of the stages of a new system a work is on, from requirements (0) to its build (4). */
export function designStep(stage: WorkStage): number {
  return { requirements: 0, screens: 1, architecture: 2, awaiting_approval: 3, building: 4 }[stage];
}

/** The tasks of a plan under who does them, the owners in the order their first task comes. */
export function tasksByOwner<T extends { owner: string }>(tasks: T[]): { owner: string; tasks: T[] }[] {
  const groups = new Map<string, T[]>();
  for (const task of tasks) groups.set(task.owner, [...(groups.get(task.owner) ?? []), task]);
  return [...groups].map(([owner, list]) => ({ owner, tasks: list }));
}

/** Whether a change of the plan says anything. */
export function hasChanges(diff: PlanDiff | null | undefined): boolean {
  return !!diff && diff.added.length + diff.changed.length + diff.removed.length + diff.affected.length > 0;
}
