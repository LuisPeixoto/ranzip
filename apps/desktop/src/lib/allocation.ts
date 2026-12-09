// How models are chosen (ADR-0098) and what that cost (ADR-0099), as the screens show it. The rules are in the Rust core; this turns
// its words into the interface's, and what a person typed into a policy the core accepts. It decides nothing.
import {
  type ActivityKind,
  type UsageBy,
  type AllocationPolicy,
  DEFAULT_POLICY,
  type ModelClass,
  type Rank,
  type WorkMember,
  type WorkStructure,
  type WorkActivity,
} from "./api.ts";
import { type Key, t } from "./i18n/index.ts";
import { numberField } from "./numbers.ts";
import { usdToMicros } from "./project.ts";
import type { UiTone } from "./ui/tone.ts";

export const RANKS: Rank[] = ["strategic", "specialist", "operational"];
export const CLASSES: ModelClass[] = ["economy", "standard", "advanced"];
/** The most a task may be tried again; the core refuses more. */
export const MAX_ESCALATIONS = 4;
/** Fewer tasks than this say nothing about a model, and the report says so. */
export const MIN_SAMPLES = 5;

const RANK_KEY: Record<Rank, Key> = {
  strategic: "allocation.rank.strategic",
  specialist: "allocation.rank.specialist",
  operational: "allocation.rank.operational",
};
const CLASS_KEY: Record<ModelClass, Key> = {
  economy: "allocation.class.economy",
  standard: "allocation.class.standard",
  advanced: "allocation.class.advanced",
};
const KIND_KEY: Record<ActivityKind, Key> = {
  plan: "allocation.kind.plan",
  research: "allocation.kind.research",
  code: "allocation.kind.code",
  review: "allocation.kind.review",
  write: "allocation.kind.write",
  operate: "allocation.kind.operate",
  other: "allocation.kind.other",
};
const DEGREE_KEY = { low: "allocation.degree.low", medium: "allocation.degree.medium", high: "allocation.degree.high" } as const satisfies Record<string, Key>;

const BY_KEY: Record<UsageBy, Key> = {
  agent: "allocation.by.agent",
  team: "allocation.by.team",
  project: "allocation.by.project",
  work: "allocation.by.work",
  activity: "allocation.by.activity",
  model: "allocation.by.model",
  provider: "allocation.by.provider",
};
export const byName = (by: UsageBy): string => t(BY_KEY[by]);
export const rankLabel = (rank: Rank): string => t(RANK_KEY[rank]);
export const classLabel = (c: ModelClass): string => t(CLASS_KEY[c]);
export const kindName = (kind: ActivityKind): string => t(KIND_KEY[kind]);
export const degreeName = (degree: keyof typeof DEGREE_KEY): string => t(DEGREE_KEY[degree]);

/** Advanced stands out, Economy recedes; the word is always there, so the tone is never the only signal. */
export const classTone = (c: ModelClass): UiTone => (c === "advanced" ? "accent" : c === "standard" ? "info" : "muted");

export const percent = (rate: number): string => `${Math.round(Math.min(1, Math.max(0, rate)) * 100)}%`;

/** First-try success is good from 90% and worth a look under 80%, the same lines the core draws for a step down. */
export const rateTone = (rate: number): UiTone => (rate >= 0.9 ? "ok" : rate >= 0.8 ? "info" : "warn");

/** The policy as the fields of the form show it. */
export interface PolicyDraft {
  enabled: boolean;
  maxClass: ModelClass;
  /** Dollars a week for the advanced models; empty is no cap. */
  cap: string;
  escalation: boolean;
  maxEscalations: string;
  /** One model for each class, as typed; empty leaves the class to what is connected. */
  models: Record<ModelClass, string>;
}

export function draftOf(policy: AllocationPolicy | undefined): PolicyDraft {
  const p = { ...DEFAULT_POLICY, ...policy };
  const models = (c: ModelClass) => (p.class_models?.[c] ?? []).join(", ");
  return {
    enabled: p.enabled,
    maxClass: p.max_class,
    cap: p.advanced_weekly_cap_micros ? numberField(p.advanced_weekly_cap_micros / 1_000_000) : "",
    escalation: p.escalation,
    maxEscalations: String(p.max_escalations),
    models: { economy: models("economy"), standard: models("standard"), advanced: models("advanced") },
  };
}

const splitModels = (text: string): string[] => text.split(/[\s,;]+/).filter((m) => m !== "");

/** What a person typed as a policy, or the word that says what is wrong. The core checks it again. */
export function policyOf(draft: PolicyDraft, stored?: AllocationPolicy): { policy: AllocationPolicy } | { problem: Key } {
  // A value that was not touched is kept as it is stored, even one the form would not accept (a cap set from the command line above
  // what a person types here), so that another field can still be changed.
  const untouchedCap = stored !== undefined && draft.cap === draftOf(stored).cap;
  const cap = untouchedCap ? (stored.advanced_weekly_cap_micros ?? null) : usdToMicros(draft.cap);
  if (cap === undefined) return { problem: "allocation.problem.cap" };
  const typed = /^\s*\d+\s*$/.test(draft.maxEscalations) ? Number(draft.maxEscalations) : NaN;
  // The number of tries is not asked about while stepping up is off: the field is disabled and keeps what it had.
  const tries = !draft.escalation && Number.isNaN(typed) ? (stored?.max_escalations ?? DEFAULT_POLICY.max_escalations) : typed;
  if (!Number.isInteger(tries) || tries < 0 || tries > MAX_ESCALATIONS) return { problem: "allocation.problem.tries" };
  const class_models: Partial<Record<ModelClass, string[]>> = {};
  const seen = new Map<string, ModelClass>();
  for (const c of CLASSES) {
    const list = splitModels(draft.models[c]);
    for (const model of list) {
      if (seen.has(model) && seen.get(model) !== c) return { problem: "allocation.problem.twoClasses" };
      seen.set(model, c);
    }
    if (list.length > 0) class_models[c] = list;
  }
  return { policy: { enabled: draft.enabled, class_models, max_class: draft.maxClass, advanced_weekly_cap_micros: cap, escalation: draft.escalation, max_escalations: tries } };
}

/** A line of the arrangement of a piece of work: who, how deep under the coordinator, and what they have to do. */
export interface MemberRow {
  agent: string;
  depth: number;
  rank: Rank;
  /** The class it was given for this work; none means it follows its rank. */
  class: ModelClass | null;
  boss: string | null;
  responsibility: string;
  doing: number;
  done: number;
  blocked: number;
}

/** The members under who they report to, depth first, with what each one's activities say. A cycle cannot come from the core, but one that did would stop here. */
export function memberRows(structure: WorkStructure, activities: Pick<WorkActivity, "owner" | "status">[]): MemberRow[] {
  const members = structure.members;
  const known = new Set(members.map((m) => m.agent));
  const children = new Map<string | null, WorkMember[]>();
  for (const m of members) {
    const boss = m.reports_to && known.has(m.reports_to) ? m.reports_to : null;
    children.set(boss, [...(children.get(boss) ?? []), m]);
  }
  const rows: MemberRow[] = [];
  const placed = new Set<string>();
  const place = (boss: string | null, depth: number) => {
    for (const m of children.get(boss) ?? []) {
      if (placed.has(m.agent)) continue;
      placed.add(m.agent);
      const own = activities.filter((a) => a.owner === m.agent);
      rows.push({
        agent: m.agent,
        depth,
        rank: m.rank,
        class: m.class ?? null,
        boss: m.reports_to ?? null,
        responsibility: m.responsibility ?? "",
        doing: own.filter((a) => a.status === "doing").length,
        done: own.filter((a) => a.status === "done").length,
        blocked: own.filter((a) => a.status === "blocked").length,
      });
      place(m.agent, depth + 1);
    }
  };
  place(null, 0);
  // Members that sit in a loop are never reached from the top; they are shown rather than lost.
  for (const m of members) {
    if (placed.has(m.agent)) continue;
    placed.add(m.agent);
    const own = activities.filter((a) => a.owner === m.agent);
    rows.push({
      agent: m.agent,
      depth: 0,
      rank: m.rank,
      class: m.class ?? null,
      boss: m.reports_to ?? null,
      responsibility: m.responsibility ?? "",
      doing: own.filter((a) => a.status === "doing").length,
      done: own.filter((a) => a.status === "done").length,
      blocked: own.filter((a) => a.status === "blocked").length,
    });
  }
  return rows;
}

/** What the coordinator and the planner wrote about the arrangement in the journal of a piece of work, oldest first. */
export function arrangementNotes(events: { seq: number; at: number; kind: string; text: string }[]): { seq: number; at: number; text: string }[] {
  return events.filter((e) => e.kind === "organised").map((e) => ({ seq: e.seq, at: e.at, text: e.text }));
}
