// What a plan looks like on a screen (ADR-0090). Pure: the node tests read it, and `PlanCard` draws what it returns.
//
// Every row is written here from the plan's data, in the person's language, so no model can phrase it. The only words of a model
// that reach a row are the ones the plan itself carries (a name, a note on what is reused, what a person has to do), and they are
// written out first: what could hide, reorder or draw over text is shown as its code, never as itself.
import type { Allowance, Envelope, Plan, PlanBehind, PlanOperation, PlanStatus, PlanStep, PlanView, ResourceKind, Sensitivity, StepStatus } from "./api.ts";
import { type Key, fmt, said, t } from "./i18n/index.ts";
import type { IconName } from "./ui/icons.ts";
import type { UiTone } from "./ui/tone.ts";

export type SectionId = "reused" | "create" | "change" | "remove" | "run" | "asks" | "needs" | "not_possible";
export type NeedsPlace = "integrations" | "providers" | "settings";

export interface RowState {
  text: string;
  tone: UiTone;
  live?: boolean;
  icon?: IconName;
}

export interface PlanRow {
  key: string;
  /** The plan's own number for the step (from 0), or null for what is reused and what is not possible. */
  step: number | null;
  icon: IconName;
  tone: UiTone;
  /** The number the step has in the order it is applied, from 1: the sections group steps, and a step is named by this number. */
  number: number | null;
  /** What a step in "Still asks you" does (create, change, remove, run), so that it is not taken for what already exists. */
  verb?: string;
  title: string;
  detail: string;
  state: RowState | null;
  /** Where a person goes to do what a step only they can do. */
  place?: NeedsPlace;
  /** Every field of the step, in full, for whoever wants to read what they approve. */
  fields: [string, string][];
  /** What a ready-made agent or workflow brings, or the workflow a step publishes or runs. */
  behind?: { label: PlanBehind["label"]; text: string };
  /** The envelope a step starts work with, or widens it to: approving the step is approving this, whole. */
  envelope?: Envelope | null;
  /** The ceiling a step that starts work proposes, when the person has none saved: approving the plan saves it. */
  allowance?: Allowance | null;
  /** The step asks for its own answer now: Approve and Refuse go on its row. */
  waiting: boolean;
  stepHash?: string;
}

export interface PlanSection {
  id: SectionId;
  label: string;
  rows: PlanRow[];
}

/** Characters that draw nothing or move other text: format and default-ignorable characters, which text can be hidden in. */
function unseen(c: number): boolean {
  return (
    c === 0xad ||
    c === 0x34f ||
    c === 0x61c ||
    c === 0x115f ||
    c === 0x1160 ||
    c === 0x17b4 ||
    c === 0x17b5 ||
    (c >= 0x180b && c <= 0x180f) ||
    (c >= 0x200b && c <= 0x200f) ||
    (c >= 0x2028 && c <= 0x202e) ||
    (c >= 0x2060 && c <= 0x206f) ||
    c === 0x3164 ||
    (c >= 0xfe00 && c <= 0xfe0f) ||
    c === 0xfeff ||
    c === 0xffa0 ||
    (c >= 0xfff0 && c <= 0xfffb) ||
    (c >= 0x1bca0 && c <= 0x1bca3) ||
    (c >= 0x1d173 && c <= 0x1d17a) ||
    (c >= 0xe0000 && c <= 0xe0fff)
  );
}

/** Text from somewhere else, with what could hide, reorder or draw over it written as its code. Line breaks stay. */
export function visibleText(text: string): string {
  let out = "";
  let before = 0x20;
  for (const ch of text) {
    const c = ch.codePointAt(0) ?? 0;
    // The selector that makes the symbol before it an emoji stays; a row of selectors is where text is hidden.
    const emoji = c === 0xfe0f && before > 0x9f && !unseen(before);
    const control = c < 0x20 || (c >= 0x7f && c <= 0x9f);
    out += c === 0x0a || emoji || !(control || unseen(c)) ? ch : `\\u{${c.toString(16)}}`;
    before = c;
  }
  return out;
}

/** How many blank characters in a row are written as they are. */
const BLANKS = 24;

const isBlank = (ch: string) => /\s/u.test(ch) || ch === "\u2800";

/** A line with each long run of blanks said instead of written: it would push what follows out of sight. */
function squeezeLine(line: string): string {
  let out = "";
  let run = "";
  for (const ch of [...line, ""]) {
    if (ch !== "" && isBlank(ch)) {
      run += ch;
      continue;
    }
    const length = [...run].length;
    out += length > BLANKS ? t("plan.spaces", { count: length }) : run;
    run = "";
    out += ch;
  }
  return out;
}

/** Text of somewhere else as lines that cannot hide each other: a run of empty lines, a long run of blanks and a line repeated
 * are counted, not written out. Call it on text that `visibleText` has already been through. */
export function squeezeText(text: string): string {
  const lines: string[] = [];
  let empty = 0;
  for (const line of [...text.split("\n"), null]) {
    if (line !== null && line.trim() === "") {
      empty += 1;
      continue;
    }
    if (empty === 1) lines.push("");
    else if (empty > 1) lines.push(t("plan.emptyLines", { count: empty }));
    empty = 0;
    if (line !== null) lines.push(squeezeLine(line));
  }
  const out: string[] = [];
  for (let at = 0; at < lines.length; at += 1) {
    let again = 0;
    while (at + 1 < lines.length && lines[at + 1] === lines[at]) {
      again += 1;
      at += 1;
    }
    out.push(lines[at - again]);
    if (again === 1) out.push(lines[at]);
    else if (again > 1) out.push(t("plan.repeated", { count: again }));
  }
  return out.join("\n");
}

/** Text from somewhere else as one line that says what it says, with nothing in it that hides or moves other text. */
export function oneLine(text: string): string {
  return squeezeText(visibleText(text).replace(/\s*\n\s*/g, " "));
}

/** What an envelope allows, in one line, for a plan row. */
export function envelopeLine(e: Envelope): string {
  const parts = [fmt.usd(e.max_cost_micros), t("work.minutes", { count: e.max_active_minutes }), t("work.roundsCount", { count: e.max_rounds })];
  if (e.agents.length > 0) parts.push(fmt.series(e.agents.map(oneLine)));
  return parts.join(" · ");
}

/** An envelope read from the plan's own data, or null when it is not one. */
export function asEnvelope(value: unknown): Envelope | null {
  if (typeof value !== "object" || value === null) return null;
  const e = value as Record<string, unknown>;
  const num = (v: unknown) => (typeof v === "number" ? v : null);
  const list = (v: unknown) => (Array.isArray(v) && v.every((x) => typeof x === "string") ? (v as string[]) : null);
  const commands = Array.isArray(e.commands) && e.commands.every((c) => Array.isArray(c) && c.every((x) => typeof x === "string")) ? (e.commands as string[][]) : null;
  const [cost, minutesMax, rounds, agentsMax, disk] = [num(e.max_cost_micros), num(e.max_active_minutes), num(e.max_rounds), num(e.max_agents), num(e.disk_mb)];
  const [agents, access, hosts] = [list(e.agents), list(e.access), list(e.hosts)];
  if ([cost, minutesMax, rounds, agentsMax, disk].some((n) => n === null) || !agents || !access || !hosts || !commands) return null;
  const mode = e.permissions;
  const permissions = mode === "manual" || mode === "automatic" || mode === "bypass" || mode === "contained" ? mode : undefined;
  const outbox = list(e.outbox) ?? undefined;
  const crew = asCrew(e.crew);
  return {
    max_cost_micros: cost!,
    max_active_minutes: minutesMax!,
    max_rounds: rounds!,
    max_agents: agentsMax!,
    agents,
    access,
    commands,
    hosts,
    disk_mb: disk!,
    ...(permissions ? { permissions } : {}),
    ...(crew ? { crew } : {}),
    ...(outbox && outbox.length > 0 ? { outbox } : {}),
  };
}

/** The crew of an envelope: each agent's access entries. Anything that is not that is left out, never guessed. */
function asCrew(value: unknown): Record<string, string[]> | null {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  const crew: Record<string, string[]> = {};
  for (const [agent, entries] of Object.entries(value)) {
    if (!Array.isArray(entries) || !entries.every((x) => typeof x === "string")) return null;
    crew[agent] = entries as string[];
  }
  return Object.keys(crew).length > 0 ? crew : null;
}

/** The ceiling proposed with a plan that starts work, or null when the step carries none or it is not one. */
export function asAllowance(value: unknown): Allowance | null {
  if (typeof value !== "object" || value === null) return null;
  const a = value as Record<string, unknown>;
  const num = (v: unknown) => (typeof v === "number" ? v : null);
  const list = (v: unknown) => (Array.isArray(v) && v.every((x) => typeof x === "string") ? (v as string[]) : null);
  const [cost, minutesMax, rounds, agentsMax, disk] = [num(a.max_cost_micros), num(a.max_active_minutes), num(a.max_rounds), num(a.max_agents), num(a.disk_mb)];
  const [access, hosts, outbox] = [list(a.access), list(a.hosts), list(a.outbox)];
  if ([cost, minutesMax, rounds, agentsMax, disk].some((n) => n === null) || !access || !hosts || !outbox || typeof a.fetch_dependencies !== "boolean") return null;
  return { max_cost_micros: cost!, max_active_minutes: minutesMax!, max_rounds: rounds!, max_agents: agentsMax!, disk_mb: disk!, access, hosts, outbox, fetch_dependencies: a.fetch_dependencies };
}


/** The fingerprint as the footer shows it. */
export function shortHash(hash: string): string {
  return hash.length > 12 ? `${hash.slice(0, 4)}…${hash.slice(-4)}` : hash;
}

const say = (key: Key, args?: Record<string, string | number>) => t(key, args);

// Keys are written out in full, not built from a name, so that the catalogue can tell which messages are used.
const STATUS: Record<PlanStatus, Key> = {
  proposed: "plan.status.proposed",
  approved: "plan.status.approved",
  applying: "plan.status.applying",
  waiting: "plan.status.waiting",
  done: "plan.status.done",
  failed: "plan.status.failed",
  stopped: "plan.status.stopped",
  rejected: "plan.status.rejected",
  replaced: "plan.status.replaced",
};

const REASON: Record<Sensitivity, Key> = {
  removes: "plan.reason.removes",
  widens_access: "plan.reason.widens_access",
  elevates_level: "plan.reason.elevates_level",
  changes_trusted: "plan.reason.changes_trusted",
  connects: "plan.reason.connects",
  spends: "plan.reason.spends",
  unattended: "plan.reason.unattended",
  grants_autonomy: "plan.reason.grants_autonomy",
  sets_budget: "plan.reason.sets_budget",
};

const KIND: Record<ResourceKind, Key> = {
  agent: "plan.kind.agent",
  team: "plan.kind.team",
  workflow: "plan.kind.workflow",
  project: "plan.kind.project",
  task: "plan.kind.task",
  worker: "plan.kind.worker",
  server: "plan.kind.server",
  connection: "plan.kind.connection",
};

const SECTION_LABEL: Record<SectionId, Key> = {
  reused: "plan.section.reused",
  create: "plan.section.create",
  change: "plan.section.change",
  remove: "plan.section.remove",
  run: "plan.section.run",
  asks: "plan.section.asks",
  needs: "plan.section.needs",
  not_possible: "plan.section.notPossible",
};

const PLACES: NeedsPlace[] = ["integrations", "providers", "settings"];

/** The fields a person must see to say yes, shown on the row itself: what an agent may reach and do, how freely a worker acts and
 * what it may spend, who leads, whether a trigger is on. The rest is behind the row's details. */
const FACTS = ["level", "model", "access", "tools", "autonomy", "weekly_budget_micros", "still_ask", "enabled", "lead", "members", "manager", "assignee", "rank", "class", "max_class", "advanced_weekly_cap_micros", "no_advanced_cap", "escalation", "max_escalations", "class_models"];

const TASK_STATE: Record<string, Key> = {
  backlog: "plan.taskState.backlog",
  in_progress: "plan.taskState.in_progress",
  review: "plan.taskState.review",
  done: "plan.taskState.done",
};

const OP_TITLE: Record<string, Key> = {
  create_agent: "plan.op.create_agent",
  agent_from_template: "plan.op.agent_from_template",
  update_agent: "plan.op.update_agent",
  archive_agent: "plan.op.archive_agent",
  delete_agent: "plan.op.delete_agent",
  create_team: "plan.op.create_team",
  update_team: "plan.op.update_team",
  delete_team: "plan.op.delete_team",
  create_workflow: "plan.op.create_workflow",
  workflow_from_template: "plan.op.workflow_from_template",
  update_workflow: "plan.op.update_workflow",
  publish_workflow: "plan.op.publish_workflow",
  delete_workflow: "plan.op.delete_workflow",
  create_project: "plan.op.create_project",
  update_project: "plan.op.update_project",
  create_task: "plan.op.create_task",
  update_task: "plan.op.update_task",
  move_task: "plan.op.move_task",
  comment_task: "plan.op.comment_task",
  delete_task: "plan.op.delete_task",
  hire_worker: "plan.op.hire_worker",
  edit_worker: "plan.op.edit_worker",
  set_allocation_policy: "plan.op.set_allocation_policy",
  add_server: "plan.op.add_server",
  remember: "plan.op.remember",
  run_agent: "plan.op.run_agent",
  run_team: "plan.op.run_team",
  run_workflow: "plan.op.run_workflow",
  start_work: "plan.op.start_work",
  design_work: "plan.op.design_work",
  revise_work: "plan.op.revise_work",
  replan_work: "plan.op.replan_work",
  continue_work: "plan.op.continue_work",
  extend_work: "plan.op.extend_work",
  stop_work: "plan.op.stop_work",
  needs_you: "plan.op.needs_you",
};

const PLAN_LOOK: Record<PlanStatus, { tone: UiTone; live: boolean }> = {
  proposed: { tone: "accent", live: false },
  approved: { tone: "info", live: false },
  applying: { tone: "info", live: true },
  waiting: { tone: "warn", live: false },
  done: { tone: "ok", live: false },
  failed: { tone: "err", live: false },
  stopped: { tone: "muted", live: false },
  rejected: { tone: "muted", live: false },
  replaced: { tone: "muted", live: false },
};

/** How a plan's state is shown: a tone, a word, and whether something is going on. */
export function planLook(status: PlanStatus): { tone: UiTone; text: string; live: boolean } {
  return { ...PLAN_LOOK[status], text: say(STATUS[status]) };
}

/** What a person can do with a plan as a whole. Answering a step is on the step's own row. */
export function planActions(plan: Plan): { approve: boolean; reject: boolean; stop: boolean } {
  return {
    approve: plan.status === "proposed",
    reject: plan.status === "proposed",
    stop: plan.status === "applying" || plan.status === "waiting",
  };
}

// ---------------------------------------------------------------------------------------------------------------------

const GROUP: Record<string, { section: SectionId; icon: IconName }> = {
  create_agent: { section: "create", icon: "bot" },
  agent_from_template: { section: "create", icon: "bot" },
  update_agent: { section: "change", icon: "bot" },
  archive_agent: { section: "remove", icon: "archive" },
  delete_agent: { section: "remove", icon: "trash" },
  create_team: { section: "create", icon: "users" },
  update_team: { section: "change", icon: "users" },
  delete_team: { section: "remove", icon: "trash" },
  create_workflow: { section: "create", icon: "workflow" },
  workflow_from_template: { section: "create", icon: "workflow" },
  update_workflow: { section: "change", icon: "workflow" },
  publish_workflow: { section: "change", icon: "workflow" },
  enable_workflow: { section: "change", icon: "zap" },
  delete_workflow: { section: "remove", icon: "trash" },
  create_project: { section: "create", icon: "kanban" },
  update_project: { section: "change", icon: "kanban" },
  create_task: { section: "create", icon: "target" },
  update_task: { section: "change", icon: "target" },
  move_task: { section: "change", icon: "arrow-right" },
  comment_task: { section: "change", icon: "message" },
  delete_task: { section: "remove", icon: "trash" },
  hire_worker: { section: "create", icon: "user" },
  edit_worker: { section: "change", icon: "user" },
  set_allocation_policy: { section: "change", icon: "sliders" },
  add_server: { section: "create", icon: "plug" },
  remember: { section: "create", icon: "book" },
  run_agent: { section: "run", icon: "play" },
  run_team: { section: "run", icon: "play" },
  run_workflow: { section: "run", icon: "play" },
  start_work: { section: "run", icon: "target" },
  design_work: { section: "create", icon: "file-text" },
  revise_work: { section: "change", icon: "edit" },
  replan_work: { section: "change", icon: "edit" },
  continue_work: { section: "run", icon: "play" },
  extend_work: { section: "change", icon: "sliders" },
  stop_work: { section: "change", icon: "stop" },
  needs_you: { section: "needs", icon: "link" },
};

/** Which field of an operation names what it is about. */
const SUBJECT: Record<string, (op: PlanOperation) => unknown> = {
  create_agent: (o) => o.slug,
  agent_from_template: (o) => o.slug ?? o.template,
  update_agent: (o) => o.agent,
  archive_agent: (o) => o.agent,
  delete_agent: (o) => o.agent,
  create_team: (o) => o.slug,
  update_team: (o) => o.team,
  delete_team: (o) => o.team,
  create_workflow: (o) => o.slug,
  workflow_from_template: (o) => o.slug ?? o.template,
  update_workflow: (o) => o.workflow,
  publish_workflow: (o) => o.workflow,
  enable_workflow: (o) => o.workflow,
  delete_workflow: (o) => o.workflow,
  create_project: (o) => o.key,
  update_project: (o) => o.project,
  create_task: (o) => o.title,
  hire_worker: (o) => o.agent,
  edit_worker: (o) => o.agent,
  add_server: (o) => o.name ?? o.catalogue,
  run_agent: (o) => o.agent,
  run_team: (o) => o.team,
  run_workflow: (o) => o.workflow,
  start_work: (o) => o.title,
  design_work: (o) => o.title,
  revise_work: (o) => o.work,
  replan_work: (o) => o.work,
  continue_work: (o) => o.work,
  extend_work: (o) => o.work,
  stop_work: (o) => o.work,
  needs_you: (o) => o.what,
};

const asText = (value: unknown): string => (typeof value === "string" ? value : value == null ? "" : String(value));

function isStepRef(value: unknown): value is { step: number } {
  return typeof value === "object" && value !== null && typeof (value as { step?: unknown }).step === "number";
}

/** A task as a person can find it. A plan counts the step that makes it from 0, and the screen counts from 1. */
function taskName(plan: Plan, ref: unknown): string {
  if (!isStepRef(ref)) return say("plan.task", { key: oneLine(asText(ref)) });
  const made = plan.steps[ref.step];
  const number = ref.step + 1;
  const title = made?.operation.op === "create_task" ? asText(made.operation.title) : "";
  let out = title ? say("plan.taskOfStepNamed", { step: number, title: oneLine(title) }) : say("plan.taskOfStep", { step: number });
  if (made?.result) out += ` (${oneLine(made.result)})`;
  return out;
}

function subjectOf(plan: Plan, op: PlanOperation): string {
  if (["update_task", "move_task", "comment_task", "delete_task"].includes(op.op)) return taskName(plan, op.task);
  return oneLine(asText(SUBJECT[op.op]?.(op)));
}

/** A value as a person reads it: a list with its entries marked, so a comma inside one cannot pass for two. */
function valueText(value: unknown): string {
  if (typeof value === "string") return value;
  if (typeof value === "object" && value !== null) return JSON.stringify(value);
  return String(value);
}

/** Every field of a step, in full, as text. A step that points at another is named by its number, never as raw data. */
function fieldsOf(plan: Plan, step: PlanStep): [string, string][] {
  const out: [string, string][] = [];
  for (const [name, value] of Object.entries(step.operation)) {
    if (name === "op" || value == null) continue;
    let text: string;
    if (name === "task") text = taskName(plan, value);
    else if (name === "depends_on" && Array.isArray(value)) text = value.map((ref) => taskName(plan, ref)).join("; ");
    else if (typeof value === "string") text = squeezeText(visibleText(value));
    else if (Array.isArray(value)) text = squeezeText(visibleText(JSON.stringify(value)));
    else if (typeof value === "object") text = squeezeText(visibleText(JSON.stringify(value, null, 2)));
    else text = String(value);
    out.push([name, text]);
  }
  // The steps of a workflow that act without asking, by name: they run when it is turned on, and nobody is asked again.
  if (step.acts && step.acts.length > 0) out.push(["acts", step.acts.map(oneLine).join("; ")]);
  return out;
}

/** What a step does, in a line, as the card writes it: for a list that names the step that asks. */
export function stepTitle(plan: Plan, index: number): string {
  const step = plan.steps[index];
  return step ? titleOf(plan, step.operation) : "";
}

function titleOf(plan: Plan, op: PlanOperation): string {
  const name = subjectOf(plan, op);
  if (op.op === "enable_workflow") return say(op.enabled === false ? "plan.op.enable_workflow_off" : "plan.op.enable_workflow_on", { name });
  const state = op.op === "move_task" ? asText(op.state) : "";
  const shown = state in TASK_STATE ? say(TASK_STATE[state]) : oneLine(state);
  // An operation this interface does not know yet is shown by its name, not hidden.
  const key = OP_TITLE[op.op];
  return key ? say(key, { name, state: shown }) : oneLine(op.op);
}

function stateOf(step: PlanStep): RowState | null {
  const states: Partial<Record<StepStatus, RowState>> = {
    done: { text: t("common.done"), tone: "ok" },
    applying: { text: say("plan.applying"), tone: "info", live: true },
    waiting: { text: say("plan.waitingForYou"), tone: "warn" },
    failed: { text: t("common.failed"), tone: "err" },
    skipped: { text: say("plan.skipped"), tone: "muted" },
    refused: { text: say("plan.refused"), tone: "muted" },
    needs_you: { text: t("common.needsYou"), tone: "warn" },
    cleared: { text: say("plan.cleared"), tone: "info" },
  };
  const found = states[step.status];
  if (found) return found;
  return step.sensitivity.length > 0 ? { text: say("plan.asksYou"), tone: "warn", icon: "shield" } : null;
}

/** What the interview found, as the card says it: the person confirms it by approving the plan (ADR-0105). Every line is written here
 * from the plan's data; what the model wrote is a value, cut to one line. */
export function designLines(op: PlanOperation): string[] {
  const lines = [say("plan.design.first")];
  const brief = (typeof op.brief === "object" && op.brief !== null ? op.brief : {}) as Record<string, unknown>;
  if (typeof brief.summary === "string") lines.push(oneLine(brief.summary));
  const parts: [string, Key][] = [
    ["users", "plan.design.users"],
    ["roles", "plan.design.roles"],
    ["data", "plan.design.data"],
    ["rules", "plan.design.rules"],
    ["out_of_scope", "plan.design.outOfScope"],
  ];
  for (const [name, key] of parts) {
    const items = Array.isArray(brief[name]) ? (brief[name] as unknown[]).map((i) => oneLine(asText(i))).filter(Boolean) : [];
    if (items.length > 0) lines.push(say(key, { list: items.join("; ") }));
  }
  lines.push(say(brief.interface === false ? "plan.design.noScreens" : "plan.design.screens"));
  if (op.new_repository === true && typeof op.repository === "string") lines.push(say("plan.design.newFolder", { folder: oneLine(op.repository) }));
  if (Array.isArray(op.sources) && op.sources.length > 0) lines.push(say("plan.design.sources", { list: op.sources.map((n) => oneLine(asText(n))).join(", ") }));
  lines.push(say("plan.design.agents"));
  const envelope = asEnvelope(op.envelope);
  if (envelope) lines.push(say("plan.design.build", { line: envelopeLine(envelope) }));
  return lines;
}

function detailOf(step: PlanStep): string {
  const parts: string[] = [];
  const op = step.operation;
  if (op.op === "agent_from_template" || op.op === "workflow_from_template") {
    parts.push(say("plan.fromTemplate", { template: oneLine(asText(op.template)) }));
  }
  for (const name of FACTS) if (op[name] != null) parts.push(`${name}: ${oneLine(valueText(op[name]))}`);
  if (op.op === "start_work" || op.op === "extend_work") {
    if (op.op === "start_work" && typeof op.kind === "string") parts.push(oneLine(op.kind));
    if (op.op === "start_work" && op.skip_design === true) parts.push(say("plan.skipDesign"));
    const envelope = asEnvelope(op.envelope);
    if (envelope) parts.push(say("plan.envelopeLine", { line: envelopeLine(envelope) }));
  }
  if (op.op === "design_work") parts.push(...designLines(op));
  if (op.op === "revise_work" || op.op === "replan_work") parts.push(say("plan.revise.request", { text: oneLine(asText(op.request)) }));
  for (const reason of step.sensitivity) if (REASON[reason]) parts.push(say(REASON[reason]));
  if (step.acts && step.acts.length > 0) parts.push(say("plan.acts", { count: step.acts.length }));
  if (step.error && (step.status === "failed" || step.status === "skipped" || step.status === "needs_you" || step.status === "waiting")) {
    parts.push(say("plan.errorLine", { text: oneLine(said(step.error)) }));
  }
  return parts.join(" · ");
}

function behindOf(found: PlanBehind | null | undefined): PlanRow["behind"] {
  if (!found) return undefined;
  const text = typeof found.value === "string" ? found.value : JSON.stringify(found.value, null, 2);
  return { label: found.label, text: squeezeText(visibleText(text)) };
}

function rowOf(view: PlanView, index: number): PlanRow {
  const { plan } = view;
  const step = plan.steps[index];
  const op = step.operation;
  const group = GROUP[op.op];
  const running = plan.status === "waiting" || plan.status === "applying";
  const sensitive = step.sensitivity.length > 0;
  // A creation is titled by what it makes ("Agent checker"), so it says what is done to it; the others already say it.
  const verb = sensitive && group?.section === "create" ? say(SECTION_LABEL.create) : undefined;
  const place = asText(op.place) as NeedsPlace;
  return {
    key: `step:${index}`,
    step: index,
    number: index + 1,
    verb,
    icon: group?.icon ?? "info",
    tone: sensitive || op.op === "needs_you" ? "warn" : "accent",
    title: titleOf(plan, op),
    detail: detailOf(step),
    state: stateOf(step),
    // The assistant chooses where the button goes, and only these places exist: any other goes to the settings.
    place: op.op === "needs_you" ? (PLACES.includes(place) ? place : "settings") : undefined,
    fields: fieldsOf(plan, step),
    envelope: op.op === "start_work" || op.op === "extend_work" ? asEnvelope(op.envelope) : undefined,
    allowance: op.op === "start_work" ? asAllowance(op.allowance) : undefined,
    behind: behindOf(view.behind[index]),
    waiting: step.status === "waiting" && running,
    stepHash: step.hash,
  };
}

const ORDER: SectionId[] = ["reused", "create", "change", "remove", "run", "asks", "needs", "not_possible"];

/** The rows of a plan in the design's sections: what is reused, created, changed, removed and run, what still asks, what needs
 * the person, and what cannot be done yet. A section with no rows is left out. */
export function planSections(view: PlanView): PlanSection[] {
  const { plan } = view;
  const rows = new Map<SectionId, PlanRow[]>(ORDER.map((id) => [id, []]));
  for (const [index, item] of plan.reused.entries()) {
    rows.get("reused")?.push({
      key: `reused:${index}`,
      step: null,
      number: null,
      icon: "check",
      tone: "info",
      title: KIND[item.kind] ? say(KIND[item.kind], { name: oneLine(item.name) }) : oneLine(item.name),
      detail: item.note.trim() ? say("plan.noteLine", { text: oneLine(item.note) }) : "",
      state: { text: say("plan.exists"), tone: "muted", icon: "check" },
      fields: [],
      waiting: false,
    });
  }
  for (const [index, step] of plan.steps.entries()) {
    const section: SectionId = step.sensitivity.length > 0 ? "asks" : (GROUP[step.operation.op]?.section ?? "change");
    rows.get(section)?.push(rowOf(view, index));
  }
  for (const [index, text] of plan.not_possible.entries()) {
    rows.get("not_possible")?.push({
      key: `not_possible:${index}`,
      step: null,
      number: null,
      icon: "info",
      tone: "info",
      title: oneLine(text),
      detail: "",
      state: null,
      fields: [],
      waiting: false,
    });
  }
  return ORDER.flatMap((id) => {
    const found = rows.get(id) ?? [];
    return found.length > 0 ? [{ id, label: say(SECTION_LABEL[id]), rows: found }] : [];
  });
}
