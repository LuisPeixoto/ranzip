// The ceiling a person sets once (ADR-0103), as the Settings › Permissions form edits it. Pure: the node tests read it.
//
// The backend validates the same figures and lists and refuses nonsense with a sentence; this checks them first, so the person is told
// next to the field before anything is sent. The vocabulary and the limits mirror `crates/ranzip-core/src/allowance.rs` and
// `envelope.rs`; a test of the backend keeps those lists, and a change there is made here too.
import type { Allowance } from "./api.ts";
import { type Key, fmt, t } from "./i18n/index.ts";
import { numberField, parseNumber } from "./numbers.ts";

/** The families of access an allowance may name. */
export const ACCESS_FAMILIES = ["read", "write", "git", "agent", "project", "task", "org", "code", "repo", "exec"] as const;
/** The kinds of action that may wait in the outbox. */
export const OUTBOX_KINDS = ["git-push", "github", "gitlab", "jira", "slack", "discord", "mcp", "http", "webhook", "db"] as const;

export const LIMITS = {
  /** Millionths of the currency unit: more than zero, at most a thousand units. */
  maxCostMicros: 1_000_000_000,
  maxActiveMinutes: 7 * 24 * 60,
  maxRounds: 100,
  maxAgents: 32,
  minDiskMb: 64,
  maxDiskMb: 100_000,
  /** The most entries of any list. */
  maxEntries: 64,
} as const;

const ACCESS_LABEL: Record<(typeof ACCESS_FAMILIES)[number], Key> = {
  read: "allowance.access.read",
  write: "allowance.access.write",
  git: "allowance.access.git",
  agent: "allowance.access.agent",
  project: "allowance.access.project",
  task: "allowance.access.task",
  org: "allowance.access.org",
  code: "allowance.access.code",
  repo: "allowance.access.repo",
  exec: "allowance.access.exec",
};
const ACCESS_HINT: Record<(typeof ACCESS_FAMILIES)[number], Key> = {
  read: "allowance.access.readHint",
  write: "allowance.access.writeHint",
  git: "allowance.access.gitHint",
  agent: "allowance.access.agentHint",
  project: "allowance.access.projectHint",
  task: "allowance.access.taskHint",
  org: "allowance.access.orgHint",
  code: "allowance.access.codeHint",
  repo: "allowance.access.repoHint",
  exec: "allowance.access.execHint",
};
const OUTBOX_LABEL: Record<(typeof OUTBOX_KINDS)[number], Key> = {
  "git-push": "allowance.outbox.gitPush",
  github: "allowance.outbox.github",
  gitlab: "allowance.outbox.gitlab",
  jira: "allowance.outbox.jira",
  slack: "allowance.outbox.slack",
  discord: "allowance.outbox.discord",
  mcp: "allowance.outbox.mcp",
  http: "allowance.outbox.http",
  webhook: "allowance.outbox.webhook",
  db: "allowance.outbox.db",
};

export interface Choice {
  value: string;
  label: string;
  hint: string;
}

/** The access families a person can allow, each with a name and a sentence. */
export const accessChoices = (): Choice[] => ACCESS_FAMILIES.map((value) => ({ value, label: t(ACCESS_LABEL[value]), hint: t(ACCESS_HINT[value]) }));
/** The kinds of outgoing action a person can let the outbox hold. */
export const outboxChoices = (): Choice[] => OUTBOX_KINDS.map((value) => ({ value, label: t(OUTBOX_LABEL[value]), hint: value }));

/** What the form holds: numbers as typed, lists as they stand. */
export interface AllowanceForm {
  money: string;
  minutes: string;
  rounds: string;
  agents: string;
  disk: string;
  access: string[];
  outbox: string[];
  hosts: string[];
  fetch: boolean;
}

export type FormField = "money" | "minutes" | "rounds" | "agents" | "disk" | "access" | "outbox" | "hosts";
export type FormErrors = Partial<Record<FormField, string>>;

/** The form for an allowance. Money is written in the language's own way, in whole units of the currency. */
export function toForm(a: Allowance, language?: string): AllowanceForm {
  return {
    money: numberField(a.max_cost_micros / 1_000_000, language),
    minutes: String(a.max_active_minutes),
    rounds: String(a.max_rounds),
    agents: String(a.max_agents),
    disk: String(a.disk_mb),
    access: [...a.access],
    outbox: [...a.outbox],
    hosts: [...a.hosts],
    fetch: a.fetch_dependencies,
  };
}

/** Whether a host is one the backend takes: named in full, with no wildcard, path, port or space, and not an address. */
export function validHost(host: string): boolean {
  return host.length > 0 && host.length <= 253 && !/[*/:\s]/.test(host) && host.includes(".");
}

/** A host as it is stored: trimmed and in lower case. */
export const normaliseHost = (text: string): string => text.trim().toLowerCase();

/** Add a host to the list: the sentence that says why not, or the new list. A host already there is not added twice. */
export function addHost(hosts: readonly string[], text: string): { hosts: string[]; error: string | null } {
  const host = normaliseHost(text);
  if (host === "") return { hosts: [...hosts], error: t("allowance.host.empty") };
  if (!validHost(host)) return { hosts: [...hosts], error: t("allowance.host.invalid", { host }) };
  if (hosts.includes(host)) return { hosts: [...hosts], error: t("allowance.host.twice", { host }) };
  if (hosts.length >= LIMITS.maxEntries) return { hosts: [...hosts], error: t("allowance.host.tooMany", { count: LIMITS.maxEntries }) };
  return { hosts: [...hosts, host], error: null };
}

const whole = (text: string, language?: string): number | null => {
  const n = parseNumber(text, language);
  return n !== null && Number.isInteger(n) ? n : null;
};

export type ReadResult = { allowance: Allowance; errors: null } | { allowance: null; errors: FormErrors };

/** The allowance the form describes, or what is wrong with each field. */
export function readForm(form: AllowanceForm, language?: string): ReadResult {
  const errors: FormErrors = {};
  const money = parseNumber(form.money, language);
  const micros = money === null || Number.isNaN(money) ? null : Math.round(money * 1_000_000);
  if (micros === null || micros <= 0 || micros > LIMITS.maxCostMicros) errors.money = t("allowance.error.money", { max: fmt.usd(LIMITS.maxCostMicros) });
  const minutes = whole(form.minutes, language);
  if (minutes === null || minutes <= 0 || minutes > LIMITS.maxActiveMinutes) errors.minutes = t("allowance.error.minutes", { max: LIMITS.maxActiveMinutes });
  const rounds = whole(form.rounds, language);
  if (rounds === null || rounds <= 0 || rounds > LIMITS.maxRounds) errors.rounds = t("allowance.error.rounds", { max: LIMITS.maxRounds });
  const agents = whole(form.agents, language);
  if (agents === null || agents <= 0 || agents > LIMITS.maxAgents) errors.agents = t("allowance.error.agents", { max: LIMITS.maxAgents });
  const disk = whole(form.disk, language);
  if (disk === null || disk < LIMITS.minDiskMb || disk > LIMITS.maxDiskMb) errors.disk = t("allowance.error.disk", { min: LIMITS.minDiskMb, max: LIMITS.maxDiskMb });
  if (form.access.some((f) => !(ACCESS_FAMILIES as readonly string[]).includes(f))) errors.access = t("allowance.error.access");
  if (form.outbox.some((k) => !(OUTBOX_KINDS as readonly string[]).includes(k))) errors.outbox = t("allowance.error.outbox");
  const badHost = form.hosts.find((h) => !validHost(h));
  if (badHost !== undefined) errors.hosts = t("allowance.host.invalid", { host: badHost });
  if (Object.keys(errors).length > 0) return { allowance: null, errors };
  return {
    allowance: {
      max_cost_micros: micros!,
      max_active_minutes: minutes!,
      max_rounds: rounds!,
      max_agents: agents!,
      disk_mb: disk!,
      access: [...form.access],
      hosts: [...form.hosts],
      outbox: [...form.outbox],
      fetch_dependencies: form.fetch,
    },
    errors: null,
  };
}

const sameList = (a: readonly string[], b: readonly string[]) => a.length === b.length && [...a].sort().join("\n") === [...b].sort().join("\n");

/** Whether two ceilings are the same, ignoring the order of their lists. */
export function sameAllowance(a: Allowance | null, b: Allowance | null): boolean {
  if (a === null || b === null) return a === b;
  return (
    a.max_cost_micros === b.max_cost_micros &&
    a.max_active_minutes === b.max_active_minutes &&
    a.max_rounds === b.max_rounds &&
    a.max_agents === b.max_agents &&
    a.disk_mb === b.disk_mb &&
    a.fetch_dependencies === b.fetch_dependencies &&
    sameList(a.access, b.access) &&
    sameList(a.outbox, b.outbox) &&
    sameList(a.hosts, b.hosts)
  );
}

/** Toggle a value in a list, keeping the order of the vocabulary for the values it knows. */
export function toggled(list: readonly string[], value: string, on: boolean, order: readonly string[]): string[] {
  const next = new Set(list);
  if (on) next.add(value);
  else next.delete(value);
  const known = order.filter((v) => next.has(v));
  return [...known, ...[...next].filter((v) => !order.includes(v))];
}
