// The app's state. Effects follow ids, never the objects, which are replaced on every refresh.
import {
  addMemory,
  agentAsk,
  type AppInfo,
  appInfo,
  type AskAgent,
  cancelRun,
  decideRun,
  deleteFinishedRuns,
  deleteRuns,
  type EraseReport,
  errorText,
  type ExecEvent,
  type Execution,
  forgetMemory,
  listMemory,
  listModels,
  listProviders,
  listRuns,
  listTools,
  type MemoryChange,
  type MemoryRow,
  type ModelChoices,
  type NewFact,
  pauseRun,
  type ProviderRow,
  removeProviderKey,
  resumeRun,
  runContext,
  type RunContext,
  runDetail,
  type RunDetail,
  setProviderKey,
  spendSince,
  type StartRun,
  startRun,
  stopWatch,
  subRunCounts,
  testProvider,
  type ToolSpec,
  treeApprovals,
  updateMemory,
  watchRun,
  plans as listPlans,
  workflowWaits,
} from "../api.ts";
import { eraseSummary } from "../deletion.ts";
import { isFinished } from "../format.ts";
import { startOfDay } from "../shell.ts";
import { announceRemembered } from "./remember.ts";
import { type AgentTab, agents } from "./agents.svelte.ts";
import { inbox } from "./inbox.svelte.ts";
import { learning } from "./learning.svelte.ts";
import { type ProjectTab, projects } from "./projects.svelte.ts";
import { work } from "./work.svelte.ts";
import { type WorkforceTab, workforce } from "./workforce.svelte.ts";
import { type WorkflowSection, workflows } from "./workflows.svelte.ts";
import { toast } from "./toast.svelte.ts";
import { t } from "../i18n/index.ts";

class RunsStore {
  info = $state<AppInfo | null>(null);
  tools = $state<ToolSpec[]>([]);
  runs = $state<Execution[]>([]);
  /** What the runs started today cost, from the whole record, not only the list shown. */
  spentToday = $state(0);
  /** How many sub-runs each listed run started, for the badge in the list. */
  subRuns = $state<Record<string, number>>({});
  /** Runs that are waiting for children while one of those children waits for you. */
  needsYou = $state<Record<string, boolean>>({});
  selectedId = $state<string | null>(null);
  detail = $state<RunDetail | null>(null);
  events = $state<ExecEvent[]>([]);
  error = $state<string | null>(null);
  busy = $state(false);
  /** Which screen is showing. `runs` is the list of runs, or one run when `selectedId` is set; `new` is the form that starts one. */
  view = $state<"home" | "assistant" | "work" | "inbox" | "runs" | "workflows" | "projects" | "workforce" | "new" | "providers" | "memory" | "documents" | "settings" | "design" | "integrations" | "agents">("home");
  /** What was written on Home and carried to New task. */
  draft = "";
  /** The files chosen on Home and carried to New task with it. */
  draftFiles: string[] = [];
  /** The panel of ⌘J, with the assistant, is open over the screen. */
  assistantPanel = $state(false);
  /** A conversation with the assistant to open when its screen shows: set by a link or a start view, read once. */
  assistantConversation = $state<string | null>(null);
  /** The Integrations tab to open first. */
  integrationsTab = $state("connected");
  /** The command palette (⌘K) is open. */
  palette = $state(false);
  memory = $state<MemoryRow[]>([]);
  /** The Memory tab to open first (for screenshots). */
  startTab = $state("facts");
  /** A conversation the New run form should continue, set by the Continue button. */
  continuing = $state<{ id: string; prompt: string } | null>(null);
  context = $state<RunContext | null>(null);
  providers = $state<ProviderRow[]>([]);
  models = $state<ModelChoices | null>(null);
  now = $state(Date.now());

  #refreshTimer: ReturnType<typeof setTimeout> | null = null;
  #started = false;

  /** Load what the screen needs and keep the list fresh. */
  async init(): Promise<void> {
    if (this.#started) return;
    this.#started = true;
    try {
      this.info = await appInfo();
      if (this.info.error) return;
      this.tools = await listTools();
      await this.refreshProviders();
      await this.refreshList();
    } catch (e) {
      this.error = errorText(e);
    }
    setInterval(() => {
      this.now = Date.now();
      if (!this.info?.error) void this.refreshList();
    }, 2000);
  }

  async refreshProviders(): Promise<void> {
    try {
      [this.providers, this.models] = await Promise.all([listProviders(), listModels()]);
    } catch (e) {
      this.error = errorText(e);
    }
  }

  showProviders(): void {
    this.view = "providers";
    void this.refreshProviders();
  }

  showMemory(): void {
    this.view = "memory";
    void this.refreshMemory(true);
  }

  async refreshMemory(includeInactive: boolean): Promise<void> {
    try {
      this.memory = await listMemory(includeInactive);
    } catch (e) {
      this.error = errorText(e);
    }
  }

  async addFact(fact: NewFact, includeInactive: boolean): Promise<boolean> {
    let message = "";
    const ok = await this.#act(async () => {
      message = await addMemory(fact);
    });
    if (ok) toast.ok(message);
    await this.refreshMemory(includeInactive);
    return ok;
  }

  async changeFact(change: MemoryChange, includeInactive: boolean): Promise<boolean> {
    const ok = await this.#act(() => updateMemory(change));
    await this.refreshMemory(includeInactive);
    return ok;
  }

  /** Start a new run in the conversation of the run on screen. */
  continueConversation(): void {
    const run = this.detail?.execution;
    if (!run?.conversation) return;
    this.continuing = { id: run.conversation, prompt: run.request.prompt };
    this.showForm();
  }

  async loadContext(id: string): Promise<void> {
    try {
      const context = await runContext(id);
      if (this.selectedId === id) this.context = context;
    } catch (e) {
      this.error = errorText(e);
    }
  }

  showIntegrations(tab = "connected"): void {
    this.view = "integrations";
    this.integrationsTab = tab;
  }

  /** Open the Agents screen: the gallery, or one agent on a tab. */
  showAgents(slug: string | null = null, tab: AgentTab = "chat", conversation: string | null = null, team: string | null = null): void {
    this.view = "agents";
    void agents.open(slug, tab, conversation, team);
  }

  /** Open the Teams screen, or one team. */
  showTeams(team: string | null = null): void {
    this.view = "agents";
    void agents.openTeams(team);
  }

  showDesign(): void {
    this.view = "design";
  }

  /** Home: the screen the app starts on. */
  showHome(): void {
    this.view = "home";
    this.#leaveRun();
  }

  /** The Assistant. With a conversation, that one is opened. */
  showAssistant(conversation: string | null = null): void {
    this.assistantConversation = conversation;
    this.view = "assistant";
    this.#leaveRun();
  }

  /** The Work screen: the list, or one piece of work, and with `review` the Review of that work. */
  showWork(id: string | null = null, review = false): void {
    this.view = "work";
    this.#leaveRun();
    void work.select(id, review);
  }

  /** Everything waiting for a person. */
  showInbox(): void {
    this.view = "inbox";
    this.#leaveRun();
  }

  /** The Workflows screen: the list, one workflow in the editor, or one run of a workflow. */
  showWorkflows(section: WorkflowSection = "list", id: string | null = null, runId: string | null = null, panel: string | null = null): void {
    this.view = "workflows";
    this.#leaveRun();
    if (section === "editor" && id) workflows.openEditor(id, panel);
    else if (section === "run" && runId) workflows.openRun(runId, id);
    else workflows.openList();
  }

  /** The Projects screen: the list, one project on a tab, or one task open in its project. */
  showProjects(key: string | null = null, tab: ProjectTab = "board", task: string | null = null): void {
    this.view = "projects";
    this.#leaveRun();
    if (key) projects.openProject(key, tab, task);
    else projects.openList();
  }

  /** The Workforce screen: the chart, the list or the activity, or one worker's page. */
  showWorkforce(tab: WorkforceTab = "chart", worker: string | null = null, page = false): void {
    this.view = "workforce";
    this.#leaveRun();
    if (worker && page) workforce.openWorker(worker);
    else workforce.openOverview(tab, worker);
  }

  /** The list of runs. */
  showRuns(): void {
    this.view = "runs";
    this.#leaveRun();
  }

  showDocuments(): void {
    this.view = "documents";
  }

  showSettings(): void {
    this.view = "settings";
  }

  async saveKey(name: string, key: string): Promise<boolean> {
    const ok = await this.#act(() => setProviderKey(name, key));
    if (ok) toast.ok(t("stores.runs.keyForSavedIn", { name }));
    await this.refreshProviders();
    return ok;
  }

  async deleteKey(name: string): Promise<void> {
    const ok = await this.#act(() => removeProviderKey(name));
    if (ok) toast.ok(t("stores.runs.keyForRemoved", { name }));
    await this.refreshProviders();
  }

  async check(name: string): Promise<void> {
    let count = 0;
    const ok = await this.#act(async () => {
      count = await testProvider(name);
    });
    if (ok) toast.ok(t("stores.runs.answeredModelSAvailable", { name, total: count }));
    await this.refreshProviders();
  }

  async refreshList(): Promise<void> {
    try {
      this.runs = await listRuns();
      this.spentToday = await spendSince(startOfDay(Date.now()));
      const parents = this.runs.filter((r) => ["waiting_for_children", "completed", "failed"].includes(r.state) && r.agent).map((r) => r.id);
      if (parents.length) {
        this.subRuns = await subRunCounts(parents.slice(0, 60));
      }
      // Every run that waits, or waits for a sub-run that waits, may hold approvals for the Inbox and the "needs you" marks.
      const holding = this.runs.filter((r) => r.state === "waiting_for_approval" || r.state === "waiting_for_children");
      const found = await Promise.all(holding.map(async (run) => [run.id, await treeApprovals(run.id)] as const));
      const byRoot = Object.fromEntries(found);
      this.needsYou = Object.fromEntries(holding.filter((r) => r.state === "waiting_for_children").map((r) => [r.id, (byRoot[r.id]?.length ?? 0) > 0]));
      inbox.setApprovals(this.runs, byRoot);
      inbox.setWaits(await workflowWaits().catch(() => []));
      // A read that fails leaves the plans that were known: a plan waiting for an answer does not vanish for one failed read.
      await listPlans(null, true).then((found) => inbox.setPlans(found), () => undefined);
      await projects.refreshNeeds();
      inbox.setTasks(projects.needs);
      await learning.refresh();
    } catch (e) {
      this.error = errorText(e);
    }
  }

  async #loadDetail(id: string): Promise<void> {
    try {
      const detail = await runDetail(id);
      if (this.selectedId === id) this.detail = detail;
    } catch (e) {
      this.error = errorText(e);
    }
  }

  /** Show a run and follow it live. */
  async select(id: string): Promise<void> {
    const previous = this.selectedId;
    if (previous && previous !== id) void stopWatch(previous).catch(() => {});
    this.view = "runs";
    this.selectedId = id;
    this.detail = null;
    this.events = [];
    this.error = null;
    this.context = null;
    await this.#loadDetail(id);
    void this.loadContext(id);
    void watchRun(id, 0, (event) => {
      if (this.selectedId !== id) return;
      if (!this.events.some((e) => e.seq === event.seq)) this.events = [...this.events, event];
      this.#scheduleRefresh(id);
    }).catch((e) => {
      if (this.selectedId === id) this.error = errorText(e);
    });
  }

  /** The "new run" form. */
  showForm(): void {
    this.view = "new";
    this.#leaveRun();
  }

  #leaveRun(): void {
    if (this.selectedId) void stopWatch(this.selectedId).catch(() => {});
    this.selectedId = null;
    this.detail = null;
    this.events = [];
    this.error = null;
  }

  #scheduleRefresh(id: string): void {
    if (this.#refreshTimer) clearTimeout(this.#refreshTimer);
    this.#refreshTimer = setTimeout(() => {
      void this.#loadDetail(id);
      void this.refreshList();
    }, 80);
  }

  async #act(work: () => Promise<unknown>): Promise<boolean> {
    this.busy = true;
    this.error = null;
    try {
      await work();
      return true;
    } catch (e) {
      this.error = errorText(e);
      return false;
    } finally {
      this.busy = false;
    }
  }

  async start(request: StartRun): Promise<void> {
    let created: Execution | null = null;
    const ok = await this.#act(async () => {
      created = await startRun(request);
    });
    if (ok && created) {
      this.continuing = null;
      await this.refreshList();
      await this.select((created as Execution).id);
    }
  }

  /** Start a run as an agent (the New run form with an agent picked) and follow it. */
  async startAgent(request: AskAgent): Promise<void> {
    let created: Execution | null = null;
    const ok = await this.#act(async () => {
      created = await agentAsk(request);
    });
    if (ok && created) {
      this.continuing = null;
      await this.refreshList();
      await this.select((created as Execution).id);
    }
  }

  async decide(approvalId: string, callHash: string, approve: boolean, note?: string, remember = false): Promise<void> {
    const id = this.selectedId;
    if (!id) return;
    await this.#act(async () => announceRemembered(await decideRun(id, approvalId, approve, callHash, note, remember)));
    this.#scheduleRefresh(id);
  }

  async cancel(): Promise<void> {
    const id = this.selectedId;
    if (!id) return;
    await this.#act(() => cancelRun(id, t("stores.runs.cancelledFromTheDesktop")));
    this.#scheduleRefresh(id);
  }

  /** Delete runs a person confirmed. With `stop`, one still going is cancelled first. True when the question was answered. */
  async deleteRuns(ids: string[], stop: boolean): Promise<boolean> {
    return this.#erase(() => deleteRuns(ids, stop));
  }

  async deleteFinishedRuns(): Promise<boolean> {
    return this.#erase(() => deleteFinishedRuns());
  }

  async #erase(work: () => Promise<EraseReport>): Promise<boolean> {
    let report: EraseReport | null = null;
    const ok = await this.#act(async () => {
      report = await work();
    });
    if (!ok || !report) {
      if (this.error) toast.err(this.error);
      return false;
    }
    const { deleted } = report as EraseReport;
    const { done, left } = eraseSummary(report);
    if (done) toast.ok(done);
    if (left) toast.err(left);
    if (this.selectedId && deleted.includes(this.selectedId)) this.showRuns();
    await this.refreshList();
    return true;
  }

  async pause(): Promise<void> {
    const id = this.selectedId;
    if (!id) return;
    await this.#act(() => pauseRun(id));
    this.#scheduleRefresh(id);
  }

  async resume(): Promise<void> {
    const id = this.selectedId;
    if (!id) return;
    await this.#act(() => resumeRun(id));
    this.#scheduleRefresh(id);
  }

  get finished(): boolean {
    return this.detail ? isFinished(this.detail.execution.state) : false;
  }
}

export const store = new RunsStore();
