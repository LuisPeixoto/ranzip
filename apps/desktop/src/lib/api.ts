// The only file that talks to the Rust side. Types mirror what the engine sends (serde JSON).
import type { AgentPermissions, ListName } from "./access.ts";
import { Channel, invoke } from "@tauri-apps/api/core";
import type { CheckedFile } from "./attach.ts";
import { type UnlistenFn, listen } from "@tauri-apps/api/event";
import { localCatalogEntry, localTeamTemplate, localTemplate, localWorkflowTemplate } from "./localized.ts";

export type ExecutionState =
  | "created"
  | "queued"
  | "running"
  | "waiting_for_model"
  | "waiting_for_tool"
  | "waiting_for_approval"
  | "waiting_for_children"
  | "paused"
  | "completed"
  | "failed"
  | "cancelled";

export interface Usage {
  input_tokens: number;
  output_tokens: number;
  cost_micros: number;
  model_calls: number;
  tool_calls: number;
}

export interface Execution {
  /** The run this one repeats, and where its tool results come from. */
  replay?: { of: string; tools: "recorded" | "live" };
  /** What the run may spend. A sub-run's is its share, plus what it borrowed from its siblings. */
  limits?: Limits;
  id: string;
  tenant: string;
  request: { prompt: string; instructions: string | null; model: string; metadata?: Record<string, string> };
  state: ExecutionState;
  version: number;
  iteration: number;
  tool_calls_requested: number;
  active_ms: number;
  usage: Usage;
  conversation?: string | null;
  /** The agent (and version) that made this run, when one did. */
  agent?: { agent: string; slug: string; version: number; hash: string; team?: string | null } | null;
  /** The run that asked for this one, when work was delegated. */
  parent?: string | null;
  /** The run at the top of its tree (none for a root). */
  root?: string | null;
  /** How deep it is: 0 for a root. */
  depth?: number;
  result: { text: string; structured: unknown } | null;
  failure: { kind: string; message: string; limit: string | null } | null;
  cancel_reason: string | null;
  created_at: number;
  updated_at: number;
  started_at: number | null;
  finished_at: number | null;
  /** Deleted by a person: only when it was and what it cost are left. */
  erased?: boolean;
}

export interface ExecEvent {
  seq: number;
  execution_id: string;
  at: number;
  schema_version: number;
  kind: string;
  // eslint-disable-next-line @typescript-eslint/no-explicit-any
  payload: Record<string, any>;
}

export interface Approval {
  id: string;
  execution_id: string;
  call_id: string;
  tool: string;
  arguments: unknown;
  call_hash: string;
  reason: string;
  status: "pending" | "approved" | "denied";
  requested_at: number;
  decided_at: number | null;
  decided_by: string | null;
  note: string | null;
  /** True when "approve and don't ask again" would change something for this call. */
  rememberable?: boolean;
}

export interface ToolCall {
  call_id: string;
  tool: string;
  arguments: unknown;
  status: "requested" | "awaiting_approval" | "started" | "succeeded" | "failed" | "denied" | "delegated";
  attempts: number;
  error: string | null;
  /** What the tool answered once it succeeded. For a delegation: the sub-runs started, then their results. */
  result?: unknown;
}

export interface Summary {
  iterations: number;
  model_calls: number;
  model_retries: number;
  models: string[];
  fallbacks: number;
  total_ms: number | null;
  active_ms: number;
  usage: Usage;
  steps: { kind: string; name: string; provider: string | null; duration_ms: number }[];
}

export interface RunDetail {
  execution: Execution;
  tool_calls: ToolCall[];
  approvals: Approval[];
  summary: Summary;
}

export interface ToolSpec {
  id: string;
  name: string;
  description: string;
  requires_approval: boolean;
  annotations: { read_only: boolean; destructive: boolean; idempotent: boolean; open_world: boolean };
  /** Where it comes from: built in, memory, an MCP server, a native integration or the sandbox. */
  source?: { kind: "builtin" | "memory" | "mcp" | "integration" | "sandbox"; server?: string; connection?: string | null };
}

export interface AppInfo {
  version: string;
  data_dir: string;
  error: string | null;
  start_view?: string | null;
}

export interface StartRun {
  prompt: string;
  instructions?: string;
  allow_tools: string[];
  allow_read: string[];
  allow_write: string[];
  workspace?: string;
  max_iterations?: number;
  /** The most the run may spend, in millionths of a dollar. Left out: no limit. */
  max_cost_micros?: number;
  /** The most seconds of work. Left out: the default. */
  max_seconds?: number;
  /** `provider/model`, `route:name`, an alias or `demo`. Left out: the default. */
  model?: string;
  /** Continue this conversation. Left out: a new one starts. */
  conversation?: string;
  /** What the run may use from memory. Left out: everything. */
  memory?: { conversation: boolean; long_term: boolean; knowledge: boolean; operations: boolean };
  /** Files the run is given to read, by path: at most ten, each checked before the run exists. */
  attachments?: string[];
  /** The servers and services the run may reach. Each entry means what the matching `--allow-…` flag means. */
  integrations?: Partial<Record<"mcp" | "http" | "repo" | "jira" | "chat" | "db" | "code" | "git" | "git_push", string[]>>;
}

export type MemoryKind = "fact" | "preference" | "learning";

export interface MemoryRow {
  id: string;
  kind: MemoryKind;
  /** `global`, `project:<folder>` or `conversation:<id>`. */
  scope: string;
  scope_label: string;
  subject: string | null;
  content: string;
  status: "active" | "waiting" | "replaced" | "expired";
  /** For something learned: the words of yours it came from. */
  quote: string | null;
  /** The agent learned it on its own. */
  learned: boolean;
  /** A person approved it after it waited. */
  approved: boolean;
  /** What it replaced, or will once approved. */
  replaces: string[];
  replaced_by: string | null;
  by: string;
  proposed_in: string | null;
  created_at: number;
  confirmed_at: number;
  valid_until: number | null;
  stale_days: number | null;
  use_count: number;
}

export interface NewFact {
  content: string;
  kind: MemoryKind;
  scope: string;
  subject?: string;
  valid_until?: string;
}

export interface MemoryChange {
  id: string;
  content?: string;
  subject?: string;
  clear_subject?: boolean;
  valid_until?: string;
  clear_valid_until?: boolean;
  scope?: string;
  confirm?: boolean;
}

export interface RecallItem {
  id: string;
  kind: "fact" | "exchange" | "chunk" | "past_work";
  text: string;
  label: string;
  score: number;
  found_by: string[];
  tokens: number;
}

export interface RunContext {
  recall: {
    query: string;
    degraded: string | null;
    embedding_model: string | null;
    scrubbed: boolean;
    items: RecallItem[];
  } | null;
  segments: { origin: string; tokens: number; kept: boolean }[] | null;
  token_factor: number | null;
}

export interface ProviderRow {
  name: string;
  kind: string;
  url: string;
  local: boolean;
  enabled: boolean;
  key: "not_needed" | "present" | "missing" | "unavailable";
  key_note: string | null;
}

export interface ModelRow {
  reference: string;
  name: string;
  context_window: number;
  tools: boolean;
  vision: boolean;
  local: boolean;
  price_known: boolean;
  /** Dollars per million tokens read and written; `null` when the price is not known. */
  input_price: number | null;
  output_price: number | null;
  /** The catalogue's quality tier from 1 to 5; `0` when it has none. */
  tier: number;
  /** A run could be given it now: its provider is connected and on, the policy allows it and it can use tools. */
  usable: boolean;
}

export interface ModelChoices {
  aliases: string[];
  routes: string[];
  models: ModelRow[];
  /** What "default" means, or why it means nothing yet. */
  default: { Ok: string } | { Err: string };
  /** Only providers on this computer are used. */
  local_only: boolean;
}

export interface ServiceRow {
  id: string;
  name: string;
  kind: string;
  models: number;
  supported: boolean;
  reason: string | null;
  settings: { key: string; label: string }[];
  methods: string[];
}

export interface ServiceSearch {
  total: number;
  as_of: string;
  note: string | null;
  rows: ServiceRow[];
}

export interface AccountRow {
  id: string;
  provider: string;
  label: string;
  method: string;
  active: boolean;
  last_used_at: number | null;
  command: string | null;
  approved: boolean | null;
}

export interface ConnectInput {
  provider?: string | null;
  service: string;
  method: string;
  name?: string | null;
  label: string;
  activate: boolean;
  approve: boolean;
  settings: Record<string, string>;
  secret?: string | null;
  variable?: string | null;
  command?: string | null;
  profile?: string | null;
  tenant?: string | null;
  client_id?: string | null;
  role_arn?: string | null;
  token_file?: string | null;
  aws_access_key_id?: string | null;
  aws_secret_access_key?: string | null;
  aws_session_token?: string | null;
  file_text?: string | null;
}

export type ConnectOutcome = { status: "connected"; provider: string } | { status: "needs_approval"; command: string };

export interface ProviderModel {
  id: string;
  name: string;
  context_window: number;
  input_price: number | null;
  output_price: number | null;
  enabled: boolean;
  variants: string[];
}

export interface DetectedServer {
  kind: string;
  url: string;
  models: number;
  added: boolean;
}

export interface CatalogueDiff {
  as_of: string;
  services_added: number;
  services_removed: number;
  models_added: number;
  models_removed: number;
  price_changes_total: number;
  price_changes: { model: string; from: number | null; to: number | null }[];
}

export const listMemory = (includeInactive: boolean) => invoke<MemoryRow[]>("list_memory", { includeInactive });

/** Something learned that waits for a person. */
export interface WaitingMemory extends MemoryRow {
  agent: string | null;
  agent_name: string | null;
  /** The words of what it would replace. */
  replaced: string[];
}

/** What an agent's learning did and cost since a moment. */
export interface LearningSummary {
  runs: number;
  added: number;
  corrected: number;
  reinforced: number;
  waiting: number;
  cost_micros: number;
  problem: string | null;
}

export const waitingMemory = () => invoke<WaitingMemory[]>("waiting_memory");
/** Keep or refuse what waits; says how many were answered. */
export const reviewMemory = (ids: string[], approve: boolean) => invoke<number>("review_memory", { ids, approve });
export type GraphNodeKind = "agent" | "scope" | "subject" | "memory" | "conversation";
export type GraphEdgeKind = "holds" | "about" | "learned_in" | "replaced" | "related" | "similar";
export type GraphMemoryStatus = "active" | "waiting" | "replaced" | "expired";
export interface GraphNode {
  id: string;
  kind: GraphNodeKind;
  /** The words of a memory; the name of everything else. */
  label: string;
  at: number;
  /** The owner it belongs to; empty for an owner or a conversation. */
  owner: string;
  memory: { kind: MemoryKind; status: GraphMemoryStatus; learned: boolean; reviewed: boolean; quote: string | null; subject: string | null; uses: number } | null;
  run: string | null;
  /** How many memories are gathered in it. */
  count: number;
}
export interface GraphEdge {
  from: string;
  to: string;
  kind: GraphEdgeKind;
}
export interface GraphWeek {
  start: number;
  learned: number;
  reinforced: number;
  corrected: number;
}
export interface MemoryGraphData {
  nodes: GraphNode[];
  edges: GraphEdge[];
  weeks: GraphWeek[];
  memories: number;
  grouped: boolean;
}
export const memoryGraph = (agent: string | null) => invoke<MemoryGraphData>("memory_graph", { agent });
export const undoLearned = (id: string) => invoke<boolean>("undo_learned", { id });
export const forgetLearned = (agent: string, since: number) => invoke<number>("forget_learned", { agent, since });
export const learningSummary = (agent: string, since: number) => invoke<LearningSummary>("learning_summary", { agent, since });
export const addMemory = (fact: NewFact) => invoke<string>("add_memory", { fact });
export const updateMemory = (change: MemoryChange) => invoke<MemoryRow>("update_memory", { change });
export const memoryUsage = (id: string) => invoke<string[]>("memory_usage", { id });
export const forgetMemory = (id: string) => invoke<boolean>("forget_memory", { id });
export const forgetWork = (execution: string) => invoke<boolean>("forget_work", { execution });
export const runContext = (id: string) => invoke<RunContext>("run_context", { id });
export interface SyncCounts {
  scanned: number;
  indexed: number;
  unchanged: number;
  skipped: number;
  failed: number;
  removed: number;
  chunks: number;
  embedded: number;
  cancelled: boolean;
  degraded: string | null;
  too_many_files: boolean;
}

export interface RootRow {
  id: string;
  path: string;
  scope: string;
  enabled: boolean;
  auto_sync: boolean;
  include: string[];
  exclude: string[];
  last_sync_at: number | null;
  last_sync: SyncCounts | null;
  indexed: number;
  skipped: number;
  failed: number;
  /** Files whose text came from reading the pictures of their pages. */
  ocr_read: number;
  /** Scanned PDFs that are left out: reading scans is off, or the reading failed. */
  scans_unread: number;
  syncing: boolean;
  /** Set to be kept up to date while the app runs. */
  watch: boolean;
  /** How it is kept up to date now: the system says when something changes, or it is checked every ten minutes, or neither. */
  watching: "watching" | "polling" | "off";
  /** Why it is checked on a timer and not watched. */
  watch_note: string | null;
}

export interface NewRoot {
  path: string;
  project?: string;
  include?: string[];
  exclude?: string[];
  auto_sync?: boolean;
  /** Keep the index up to date while the app runs. Left out: on. */
  watch?: boolean;
}

export interface FileRow {
  file: string;
  status: "indexed" | "failed" | "skipped";
  reason: string | null;
}

export interface Hit {
  title: string;
  text: string;
  keyword_rank: number | null;
  vector_rank: number | null;
  cosine: number | null;
  execution: string | null;
  state: string | null;
}

export interface Found {
  hits: Hit[];
  degraded: string | null;
}

export interface EmbeddingsState {
  model: string | null;
  dimensions: number | null;
  allow_cloud: boolean;
  embedded: number;
  texts: number;
}

export interface EmbeddingModel {
  reference: string;
  dimensions: number | null;
  local: boolean;
  installed: boolean;
}

export interface SyncProgress {
  root: string;
  progress: { phase: "scanning" | "indexing" | "embedding" | "done"; done: number; total: number; file: string | null; errors: number };
}

export interface SyncDone {
  root: string;
  report: SyncCounts | null;
  error: string | null;
}

/** Where reading scanned PDFs stands: the setting, and whether the models are loaded or being downloaded. */
export interface OcrStatus {
  enabled: boolean;
  state: "off" | "ready" | "missing" | "installing";
  /** Bytes received of the download, while there is one. */
  done: number;
  /** Bytes the download will have. */
  total: number;
}

/** Check files as they are chosen or dropped: nothing is read, and a refusal comes back as a sentence. */
export const attachmentsCheck = (paths: string[], workspace?: string) =>
  invoke<CheckedFile[]>("attachments_check", { paths, workspace: workspace ?? null });

/** One file the `@` menu offers. */
export interface AttachCandidate {
  path: string;
  name: string;
  folder: string;
}

/** What the `@` menu lists for what was typed: indexed documents, and files of the workspace folder. */
export interface AttachCandidates {
  documents: AttachCandidate[];
  files: AttachCandidate[];
}

export const attachmentCandidates = (query: string, workspace?: string) =>
  invoke<AttachCandidates>("attachment_candidates", { query, workspace: workspace ?? null });

export const ocrStatus = () => invoke<OcrStatus>("ocr_status");
/** Turn reading scans on (downloading the models the first time) or off. Resolves when it is done. */
export const ocrSet = (enabled: boolean) => invoke<OcrStatus>("ocr_set", { enabled });
/** Follow the download of the models. Returns a function that stops listening. */
export async function onOcrProgress(handler: (p: { done: number; total: number }) => void): Promise<() => void> {
  const stop = await listen<{ done: number; total: number }>("ocr://progress", (e) => handler(e.payload));
  return () => stop();
}

export const listRoots = () => invoke<RootRow[]>("list_roots");
export const addRoot = (root: NewRoot) => invoke<RootRow>("add_root", { root });
export const setRootWatch = (id: string, on: boolean) => invoke<RootRow>("set_root_watch", { id, on });
export const syncRoot = (id: string) => invoke<boolean>("sync_root", { id });
export const cancelSync = (id: string) => invoke<void>("cancel_sync", { id });
export const removeRoot = (id: string) => invoke<boolean>("remove_root", { id });
export const rootFiles = (id: string, problemsOnly: boolean) => invoke<FileRow[]>("root_files", { id, problemsOnly });
export const tryQuery = (query: string, corpus: "knowledge" | "history", project?: string) =>
  invoke<Found>("try_query", { query, corpus, project });
export const embeddingsInfo = () => invoke<EmbeddingsState>("embeddings_info");
export const embeddingModels = () => invoke<[EmbeddingModel[], string[]]>("embedding_models");
export const setEmbeddings = (model: string, dimensions: number | undefined, cloud: boolean) =>
  invoke<number>("set_embeddings", { model, dimensions, cloud });
export const embeddingsOff = () => invoke<void>("embeddings_off");
export const testEmbeddings = () => invoke<[number, number]>("test_embeddings");
export const reembed = () => invoke<boolean>("reembed");
export const reembedding = () => invoke<boolean>("reembedding");

/** Follow the background jobs of the knowledge index. Returns a function that stops listening. */
export async function onKnowledge(handlers: {
  progress?: (p: SyncProgress) => void;
  done?: (d: SyncDone) => void;
  embedded?: (d: { facts: number; error: string | null }) => void;
}): Promise<() => void> {
  const stops: UnlistenFn[] = [];
  if (handlers.progress) stops.push(await listen<SyncProgress>("knowledge://progress", (e) => handlers.progress?.(e.payload)));
  if (handlers.done) stops.push(await listen<SyncDone>("knowledge://done", (e) => handlers.done?.(e.payload)));
  if (handlers.embedded) stops.push(await listen<{ facts: number; error: string | null }>("knowledge://embedded", (e) => handlers.embedded?.(e.payload)));
  return () => stops.forEach((stop) => stop());
}

export const listProviders = () => invoke<ProviderRow[]>("list_providers");
export const listModels = () => invoke<ModelChoices>("list_models");
export const searchServices = (query: string) => invoke<ServiceSearch>("search_services", { query });
export const listAccounts = () => invoke<AccountRow[]>("list_accounts");
export const useAccount = (id: string) => invoke<void>("use_account", { id });
export const renameAccount = (id: string, label: string) => invoke<void>("rename_account", { id, label });
export const removeAccount = (id: string) => invoke<void>("remove_account", { id });
export const revokeAccountCommand = (id: string) => invoke<void>("revoke_account_command", { id });
export const connectProvider = (input: ConnectInput) => invoke<ConnectOutcome>("connect_provider", { input });
export const setProviderEnabled = (name: string, enabled: boolean) => invoke<void>("set_provider_enabled", { name, enabled });
export const setModelEnabled = (provider: string, model: string, enabled: boolean) => invoke<void>("set_model_enabled", { provider, model, enabled });
export const setDefaultModel = (reference: string | null) => invoke<void>("set_default_model", { reference });
export const setLocalOnly = (on: boolean) => invoke<void>("set_local_only", { on });
export const listProviderModels = (provider: string) => invoke<ProviderModel[]>("list_provider_models", { provider });
export const detectLocal = () => invoke<DetectedServer[]>("detect_local");
export const addLocal = (kind: string, url: string) => invoke<void>("add_local", { kind, url });
export const checkCatalogue = () => invoke<CatalogueDiff | null>("check_catalogue");
export const applyCatalogue = () => invoke<void>("apply_catalogue");
/** What removing a provider would take. */
export interface ProviderRemoval {
  built_in: boolean;
  accounts: string[];
  key: boolean;
  routes_changed: string[];
  routes_removed: string[];
  aliases_removed: string[];
  agents: string[];
  embeddings: boolean;
}
export const providerRemoval = (name: string) => invoke<ProviderRemoval>("provider_removal", { name });
export const removeProvider = (name: string) => invoke<void>("remove_provider", { name });
export const removedProviders = () => invoke<string[]>("removed_providers");
export const restoreProvider = (name: string) => invoke<void>("restore_provider", { name });
/** Use what was changed in `providers.toml` outside the app. */
export const reloadProviders = () => invoke<boolean>("reload_providers");
/** The key goes straight to the system keychain on the Rust side; nothing keeps it here. */
export const setProviderKey = (name: string, key: string) => invoke<void>("set_provider_key", { name, key });
export const removeProviderKey = (name: string) => invoke<boolean>("remove_provider_key", { name });
export const testProvider = (name: string) => invoke<number>("test_provider", { name });
export const appInfo = () => invoke<AppInfo>("app_info");

/** Tell the shell the interface has loaded (it only does something when a check asked for it with RANZIP_SMOKE). */
export const appReady = () => invoke<void>("app_ready");
export const listTools = () => invoke<ToolSpec[]>("list_tools");
/** The latest work asked of a team. */
export const teamRuns = (slug: string) => invoke<Execution[]>("team_runs", { slug });
/** Run a finished execution again on another model. */
export const replayRun = (id: string, model: string, live: boolean) => invoke<Execution>("replay_run", { id, model, live });
export const listRuns = (limit = 50) => invoke<Execution[]>("list_runs", { limit });

/** A task as the search lists it. */
export interface RunName {
  id: string;
  /** The start of what was asked. */
  title: string;
  state: ExecutionState;
}
export const runIndex = () => invoke<RunName[]>("run_index");
/** What the runs started since `since` have cost, in micro-dollars, however many there are. */
export const spendSince = (since: number) => invoke<number>("spend_since", { since });
export const runDetail = (id: string) => invoke<RunDetail>("run_detail", { id });
export const startRun = (request: StartRun) => invoke<Execution>("start_run", { request });
export const stopWatch = (id: string) => invoke<void>("stop_watch", { id });
export const pauseRun = (id: string) => invoke<Execution>("pause_run", { id });
export const resumeRun = (id: string) => invoke<Execution>("resume_run", { id });
export const cancelRun = (id: string, reason?: string) => invoke<Execution>("cancel_run", { id, reason });
/** Why a run a person asked to delete was left whole. */
export type KeepReason = "missing" | "sub_run" | "active" | "workflow" | "task" | "report";
export interface EraseReport {
  /** Memories removed, when the person asked to forget what was remembered. */
  forgotten?: number;
  deleted: string[];
  /** Rows removed, sub-runs included. */
  records: number;
  kept: { id: string; why: KeepReason }[];
}
export const deleteRuns = (ids: string[], stop: boolean) => invoke<EraseReport>("delete_runs", { ids, stop });
export const deleteFinishedRuns = () => invoke<EraseReport>("delete_finished_runs");
/** What answering did: the run, and what became of a request not to be asked again. */
export interface Decided {
  execution: Execution;
  saved: { agent: string; version: number } | null;
  not_saved: unknown;
}
export const decideRun = (
  id: string,
  approvalId: string,
  approve: boolean,
  callHash: string,
  note?: string,
  remember = false,
) => invoke<Decided>("decide_run", { id, approvalId, approve, note, callHash, remember });

/** Stored events after `afterSeq`, then live ones. The promise ends when the stream does. */
export function watchRun(id: string, afterSeq: number, onEvent: (event: ExecEvent) => void): Promise<void> {
  const channel = new Channel<ExecEvent>();
  channel.onmessage = onEvent;
  return invoke<void>("watch_run", { id, afterSeq, onEvent: channel });
}

export { type UiError, errorCode, errorText } from "./errors.ts";

// ---------------------------------------------------------------------------------------------------------------------
// Integrations: MCP servers, connections and the sandbox

export type ServerState = "off" | "ready" | "starting" | "restarting" | "needs_login" | "failed" | "stopped";

export interface ServerRow {
  name: string;
  kind: "stdio" | "http";
  enabled: boolean;
  state: ServerState;
  reason: string | null;
  summary: string;
  era: string | null;
  server_name: string | null;
  server_version: string | null;
  tools_listed: number;
  tools_ready: number;
  tools_to_review: number;
  auth: "none" | "bearer" | "oauth" | null;
  signed_in: boolean;
  /** The id of the catalogue entry it came from, when there is one. */
  catalog: string | null;
  logo: string | null;
}

export interface McpToolRow {
  name: string;
  /** The hash of this definition: approving sends it back, so what is approved is what was shown. */
  hash: string;
  status: "new" | "pinned" | "changed" | "disabled";
  trust: "ask" | "read_only_no_ask" | "read_only_no_ask_outside";
  listed: boolean;
  title: string | null;
  description: string;
  approved_description: string | null;
  changed_fields: string[];
  inputs: string[];
  schema: unknown;
  approved_schema: unknown | null;
  read_only_hint: boolean;
  destructive_hint: boolean;
  open_world_hint: boolean;
  can_skip_asking: boolean;
  can_skip_asking_outside: boolean;
}

export interface ServerDetail extends ServerRow {
  tools: McpToolRow[];
  log: string[];
  command: string | null;
  args: string[];
  /** Name, whether it is a secret (its value is never sent here), and its value when it is not. */
  env: [string, boolean, string | null][];
  cwd: string | null;
  url: string | null;
  /** The sandbox of a local server; null for a remote one, and for one added before sandboxes. */
  sandbox: ServerSandbox | null;
  enforced: SandboxEnforced;
}

export interface SandboxFolder {
  path: string;
  write: boolean;
}

export interface ServerSandbox {
  mode: "native" | "container" | "off";
  network: boolean;
  folders: SandboxFolder[];
}

export interface SandboxEnforced {
  os: string;
  /** The container program found here, if any. */
  container: string | null;
  files: boolean;
  network: boolean;
  credentials: boolean;
  processes: boolean;
}

export interface CatalogEntry {
  id: string;
  name: string;
  summary: string;
  category: string;
  homepage: string;
  logo: string;
  default_name: string;
  transport:
    | { kind: "stdio"; command: string; args: string[]; env: { name: string; label: string; secret: boolean }[]; inputs: { name: string; label: string; kind: string }[] }
    | { kind: "http"; url: string; auth: "none" | "bearer" | "oauth" };
  requires?: string | null;
  token_help?: string | null;
  notes?: string | null;
}

export interface AddServer {
  name?: string;
  catalog?: string;
  inputs?: Record<string, string>;
  command?: string;
  args?: string[];
  env?: { name: string; value: string; secret: boolean }[];
  cwd?: string;
  url?: string;
  auth?: "none" | "bearer" | "oauth";
  client_id?: string;
  scopes?: string[];
  token?: string;
  secrets?: Record<string, string>;
}

export interface ImportPreview {
  source: string;
  path: string;
  rows: { original_name: string; name: string; summary: string | null; warnings: string[]; skipped: string | null; secrets: number }[];
}

export type ConnectionKind = "http" | "webhook" | "github" | "gitlab" | "jira" | "slack" | "discord" | "postgres" | "sqlite";

export interface ConnectionRow {
  id: string;
  kind: ConnectionKind;
  name: string;
  settings: Record<string, unknown>;
  has_secret: boolean;
  last_test: { at: number; ok: boolean; note: string } | null;
}

export const mcpList = () => invoke<ServerRow[]>("mcp_list");
export const mcpServer = (name: string) => invoke<ServerDetail>("mcp_server", { name });
export const mcpCatalog = () =>
  invoke<{ version: number; checked: string; entries: CatalogEntry[] }>("mcp_catalog").then((catalog) => ({ ...catalog, entries: catalog.entries.map(localCatalogEntry) }));
export const mcpAdd = (request: AddServer) => invoke<ServerRow>("mcp_add", { request });
export const mcpSetEnabled = (name: string, enabled: boolean) => invoke<ServerRow>("mcp_set_enabled", { name, enabled });
export const mcpRemove = (name: string) => invoke<void>("mcp_remove", { name });
export const mcpRestart = (name: string) => invoke<ServerRow>("mcp_restart", { name });
export const mcpRefresh = (name: string) => invoke<void>("mcp_refresh", { name });
export const mcpReview = (name: string, tool: string, action: "approve" | "disable", hash: string | null = null) => invoke<void>("mcp_review", { name, tool, action, hash });
export const mcpApproveAll = (name: string, shown: [string, string][]) => invoke<number>("mcp_approve_all", { name, shown });
export const mcpTrust = (name: string, tool: string, skipAsking: boolean, reachesOutside = false) =>
  invoke<void>("mcp_trust", { name, tool, skipAsking, reachesOutside });
export const mcpSetSandbox = (name: string, sandbox: ServerSandbox) => invoke<void>("mcp_set_sandbox", { name, sandbox });
export const mcpLogin = (name: string) => invoke<string>("mcp_login", { name });
export const mcpLoginCancel = (name: string) => invoke<void>("mcp_login_cancel", { name });
export const mcpLogout = (name: string) => invoke<void>("mcp_logout", { name });
export const mcpImportPreview = (source: string, path?: string) => invoke<ImportPreview[]>("mcp_import_preview", { source, path });
export const mcpImportApply = (source: string, path: string, names: string[]) => invoke<string[]>("mcp_import_apply", { source, path, names });
export const connectionsList = () => invoke<ConnectionRow[]>("connections_list");
export const connectionAdd = (request: { kind: ConnectionKind; name: string; settings: Record<string, unknown>; secret?: string }) =>
  invoke<ConnectionRow>("connection_add", { request });
export interface SignInInfo {
  builtin: boolean;
  scopes: string;
  redirect: string | null;
  needs_secret: boolean;
}
export interface DeviceStep {
  code: string;
  url: string;
}
export const connectionSignInInfo = (kind: ConnectionKind) => invoke<SignInInfo | null>("connection_sign_in_info", { kind });
export function connectionSignIn(
  request: { kind: ConnectionKind; name: string; settings: Record<string, unknown> },
  app: { clientId?: string; clientSecret?: string },
  onStep: (step: DeviceStep) => void,
): Promise<ConnectionRow> {
  const steps = new Channel<DeviceStep>();
  steps.onmessage = onStep;
  return invoke<ConnectionRow>("connection_sign_in", { request, clientId: app.clientId ?? null, clientSecret: app.clientSecret ?? null, steps });
}
export const connectionSignInOpen = (name: string) => invoke<void>("connection_sign_in_open", { name });
export const connectionSignInCancel = (name: string) => invoke<void>("connection_sign_in_cancel", { name });
export const connectionTest = (name: string) => invoke<{ ok: boolean; note: string }>("connection_test", { name });
export const connectionRemove = (name: string) => invoke<void>("connection_remove", { name });
export const sandboxStatus = () => invoke<{ javascript: boolean; python: boolean; python_megabytes: number }>("sandbox_status");
export function sandboxInstallPython(onProgress: (done: number, total: number) => void): Promise<void> {
  const channel = new Channel<[number, number]>();
  channel.onmessage = ([done, total]) => onProgress(done, total);
  return invoke<void>("sandbox_install_python", { progress: channel });
}

/** Be told when any MCP server changes state (the value is the server's id, or `*` when some were missed). */
export function onMcpStatus(handler: () => void): Promise<UnlistenFn> {
  return listen<string>("mcp-status", () => handler());
}


// ---------------------------------------------------------------------------------------------------------------------
// What an MCP server asks of you while a tool runs (sampling and elicitation)

export type AskFieldKind = { type: "text" | "number" | "integer" | "boolean" } | { type: "choice"; options: string[] };
export interface AskField {
  name: string;
  title?: string;
  description?: string;
  kind: AskFieldKind;
  required: boolean;
}
export type ServerRequest =
  | { kind: "model"; system?: string; messages: { role: "user" | "assistant"; text: string }[]; max_tokens: number }
  | { kind: "person"; mode: "form"; message: string; fields: AskField[] }
  | { kind: "person"; mode: "link"; message: string; url: string };
export interface PendingAsk {
  id: string;
  execution_id: string;
  call_id: string;
  server: string;
  tool: string;
  model: string;
  ask: ServerRequest;
  hash: string;
  asked_at: number;
}
export type AskAnswer = { answer: "yes"; values: Record<string, unknown> } | { answer: "no" };

/** What an approval of `git.commit` or `git.push` is about: the diff and, for a push, where it goes. */
export interface GitPreview {
  diff: string;
  branch: string;
  files: string[];
  new_files?: string[];
  not_shown?: number;
  url?: string;
  new_on_remote?: boolean;
  commit?: string;
  subject?: string;
}
export const gitPreview = (executionId: string, approvalId: string) => invoke<GitPreview>("git_preview", { executionId, approvalId });

export const serverAsks = () => invoke<PendingAsk[]>("server_asks");
export const answerServerAsk = (id: string, hash: string, answer: AskAnswer) => invoke<void>("server_ask_answer", { id, hash, answer });
/** Be told when the list of waiting requests changes. */
export function onServerAsks(handler: () => void): Promise<UnlistenFn> {
  return listen<null>("server-asks", () => handler());
}

// ---------------------------------------------------------------------------------------------------------------------
// Agents, skills and evaluations

/** How an agent or a team looks: an emoji and a colour, and a picture by its hash when it has one. */
export interface Face {
  emoji: string;
  color: string;
  image?: string | null;
}

export interface AgentCard {
  id: string;
  slug: string;
  name: string;
  description: string;
  emoji: string;
  color: string;
  image: string | null;
  default_model: string;
  version: number;
  skills: string[];
  archived: boolean;
}

export interface Limits {
  max_iterations: number;
  max_tool_calls: number;
  max_total_tokens: number | null;
  max_cost_micros: number | null;
  max_active_ms: number;
  model_timeout_ms: number;
  max_model_attempts: number;
  max_validation_retries: number;
}

export interface AgentSpec {
  slug: string;
  name: string;
  description: string;
  avatar: Face;
  instructions: string;
  skills: { name: string; hash: string }[];
  tools: string[];
  access: string[];
  permissions?: AgentPermissions;
  /** Whether it learns from its runs; absent when it does not. */
  learning?: { mode: "suggest" | "automatic"; model?: string };
  models: { default: string; allowed: string[] };
  limits: Limits;
  memory: { conversation: boolean; long_term: boolean; knowledge: "off" | "auto"; operations: "off" | "auto" };
  agent_memory: boolean;
  params: { max_output_tokens: number | null; effort: string | null };
  expected_output: unknown;
  metadata: Record<string, string>;
}

export interface AgentVersion {
  agent: string;
  version: number;
  hash: string;
  spec: AgentSpec;
  note: string | null;
  created_at: number;
}

export interface SkillFile {
  path: string;
  size: number;
  sha256: string;
}

/** A package a skill needs, pinned to one file (ADR-0064). */
export interface SkillPackage {
  ecosystem: "pypi" | "npm";
  name: string;
  version: string;
  size: number;
  sha256: string;
  url: string;
}

export interface SkillPackagesView {
  approved_by: string | null;
  approved_at: number | null;
  present: boolean;
}

export interface SkillRecord {
  /** Absent when the skill declares none. */
  packages?: SkillPackage[];
  name: string;
  hash: string;
  description: string;
  files: SkillFile[];
  license: string | null;
  compatibility: string | null;
  metadata: Record<string, string>;
  allowed_tools: string[];
  source: string | null;
  imported_at: number;
}

export interface AgentDetail {
  agent: { id: string; slug: string; current_version: number; archived: boolean; created_at: number; updated_at: number };
  version: AgentVersion;
  skills: SkillRecord[];
  cases: number;
}

export interface Saved {
  slug: string;
  version: number;
  created: boolean;
  changed: boolean;
}

/** The kind of work a ready-made agent does. */
export type TemplateCategory = "engineering" | "product" | "data" | "writing" | "research";

export interface Template {
  id: string;
  category: TemplateCategory;
  name: string;
  description: string;
  emoji: string;
  color: string;
  skills: string[];
  cases: number;
  installed: boolean;
}

export interface DiffRow {
  change: "same" | "added" | "removed";
  text: string;
}

export type EvalCheck =
  | { kind: "contains" | "not_contains"; text: string; ignore_case?: boolean }
  | { kind: "regex"; pattern: string }
  | { kind: "json_schema"; schema: unknown }
  | { kind: "tool_used"; pattern: string; min?: number }
  | { kind: "tool_not_used"; pattern: string }
  | { kind: "max_cost_usd"; usd: number }
  | { kind: "max_steps"; steps: number }
  | { kind: "max_tool_calls"; calls: number }
  | { kind: "status"; state: string };

export interface EvalCase {
  name: string;
  prompt: string;
  input?: unknown;
  tags: string[];
  checks: EvalCheck[];
  judge: { rubric: string; model: string; pass_score: number; criteria?: { name: string; weight: number }[]; reference?: string | null } | null;
  approve: string[];
  allow_writes: boolean;
}

export interface StoredCase {
  id: string;
  agent: string;
  case: EvalCase;
  updated_at: number;
}

export interface EvalResult {
  case: string;
  execution: string | null;
  passed: boolean;
  checks: { check: string; passed: boolean; detail: string }[];
  judge: { score: number; reasons: string; cost_micros: number; model: string } | null;
  state: string;
  steps: number;
  tool_calls: number;
  cost_micros: number;
  error: string | null;
}

export interface EvalRun {
  id: string;
  agent: string;
  version: number;
  model: string;
  status: "running" | "pending_batch" | "finished" | "cancelled";
  started_at: number;
  finished_at: number | null;
  results: EvalResult[];
}

export interface CompareRow {
  case: string;
  change: "StillPasses" | "StillFails" | "Fixed" | "Broke" | "OnlyInOne";
  cost_delta_micros: number;
  steps_delta: number;
  score_delta: number | null;
}

export interface AgentConversation {
  conversation: string;
  /** The name a person gave it, or else its first message. */
  title: string;
  /** One of its runs has not finished. */
  going?: boolean;
  runs: number;
  last_at: number;
}

export interface ThreadRun {
  execution: Execution;
  tool_calls: ToolCall[];
  approvals: Approval[];
}

export interface AskAgent {
  slug: string;
  version?: number;
  prompt: string;
  input?: unknown;
  model?: string;
  conversation?: string;
  /** Ask a team: the agent named above is its lead. */
  team?: string;
  /** What it may use from memory: each switch is on only if the agent allows it too. */
  memory?: { conversation: boolean; long_term: boolean; knowledge: boolean; operations: boolean };
  /** Limits that can only narrow the agent's own. */
  max_cost_micros?: number;
  max_seconds?: number;
  max_iterations?: number;
  /** Files the run is given to read, by path. */
  attachments?: string[];
}

export const agentsList = (includeArchived = false) => invoke<AgentCard[]>("agents_list", { includeArchived });
export const agentGet = (slug: string, version?: number) => invoke<AgentDetail>("agent_get", { slug, version });
export const agentSave = (spec: AgentSpec, note?: string) => invoke<Saved>("agent_save", { spec, note });

/** A tool as the access editor offers it. */
export interface CatalogTool {
  id: string;
  title: string;
  description: string;
  read_only: boolean;
  destructive: boolean;
  open_world: boolean;
  asks: boolean;
  person_only: boolean;
}
export interface CatalogServer {
  name: string;
  enabled: boolean;
  tools: CatalogTool[];
  waiting_review: number;
}
export interface Choice {
  name: string;
  label: string;
}
export interface AccessOptions {
  catalog: { servers: CatalogServer[]; tools: CatalogTool[] };
  connections: { name: string; kind: string }[];
  agents: Choice[];
  projects: Choice[];
}
export type Outcome = "runs" | "asks" | "proposes" | "off" | "blocked";
export type AccessProblemKind = "invalid" | "missing_server" | "server_off" | "missing_agent" | "missing_project" | "missing_connection" | "unreviewed" | "unknown_tool";
export interface AccessProblem {
  list: ListName;
  entry: string;
  kind: AccessProblemKind;
  detail: string;
}
export interface AccessReview {
  tools: { id: string; outcome: Outcome; why: string | null }[];
  problems: AccessProblem[];
}
export const agentAccessOptions = () => invoke<AccessOptions>("agent_access_options");
export const agentAccessReview = (spec: AgentSpec) => invoke<AccessReview>("agent_access_review", { spec });
export const agentAccessCheck = (entry: string) => invoke<string | null>("agent_access_check", { entry });
/** Keep a picture, sent as base64; the answer is its hash. What is not a small PNG, JPEG or WebP is refused. */
export const picturePut = (data: string) => invoke<string>("picture_put", { data });
export const pictureGet = (hash: string) => invoke<string | null>("picture_get", { hash });
/** A new agent as it starts: nothing written, nothing given. */
export const agentBlank = () => invoke<AgentSpec>("agent_blank");
/** Something a model asked for that a draft was not given. */
export interface Dropped {
  kind: "server" | "site" | "level";
  value: string;
}
export interface DraftedAgent {
  spec: AgentSpec;
  dropped: Dropped[];
  /** What the model says the job needs and a person has to give by hand. Untrusted text. */
  needs: string[];
  model: string;
  cost_micros: number;
}
export const agentDraft = (asked: string, model: string) => invoke<DraftedAgent>("agent_draft", { asked, model });
/** Make a new agent; a short name that is taken is refused. */
export const agentCreate = (spec: AgentSpec) => invoke<Saved>("agent_create", { spec });
export const agentDuplicate = (slug: string, newSlug: string, name: string) => invoke<Saved>("agent_duplicate", { slug, newSlug, name });
export const agentImport = (file: string, rename?: string, acceptWider?: boolean) => invoke<Saved>("agent_import", { file, rename, acceptWider });
export const agentExport = (slug: string, version?: number) => invoke<string>("agent_export", { slug, version });
export const agentVersions = (slug: string) => invoke<AgentVersion[]>("agent_versions", { slug });
export const agentDiff = (slug: string, from: number, to: number) => invoke<DiffRow[]>("agent_diff", { slug, from, to });
export const agentRollback = (slug: string, to: number) => invoke<AgentVersion>("agent_rollback", { slug, to });
export const agentArchive = (slug: string, archived: boolean) => invoke<void>("agent_archive", { slug, archived });
/** Where an agent is used and what it holds, for the question that confirms deleting it. */
export interface AgentUses {
  teams: string[];
  workflows: string[];
  delegators: string[];
  worker: boolean;
  reports: string[];
  leads: string | null;
  conversations: number;
  running: number;
  memories: number;
}
export const agentUses = (slug: string) => invoke<AgentUses>("agent_uses", { slug });
export const agentRemove = (slug: string, conversations: boolean, memory: boolean) =>
  invoke<{ runs: EraseReport; forgotten: number }>("agent_remove", { slug, conversations, memory });
export const agentTemplates = () => invoke<Template[]>("agent_templates").then((list) => list.map(localTemplate));
/** What something made from a template is called, in the person's language. */
export interface TemplateWords {
  name?: string;
  description?: string;
}
export const agentAddTemplate = (id: string, rename?: string, words?: TemplateWords) => invoke<Saved>("agent_add_template", { id, rename, words });
export const skillsList = () => invoke<SkillRecord[]>("skills_list");
export const skillImport = (path: string) => invoke<SkillRecord>("skill_import", { path });
export const skillPackages = (name: string, hash: string) => invoke<SkillPackagesView>("skill_packages", { name, hash });
export const skillApprove = (name: string, hash: string) => invoke<SkillPackagesView>("skill_approve", { name, hash });
export const skillRemove = (name: string) => invoke<void>("skill_remove", { name });
export const skillFile = (hash: string, path: string) => invoke<string>("skill_file", { hash, path });
export const evalCases = (slug: string) => invoke<StoredCase[]>("eval_cases", { slug });
export const evalPutCase = (slug: string, evalCase: EvalCase) => invoke<StoredCase>("eval_put_case", { slug, case: evalCase });
export const evalRemoveCase = (slug: string, name: string) => invoke<void>("eval_remove_case", { slug, name });
export const evalRuns = (slug: string) => invoke<EvalRun[]>("eval_runs", { slug });
export const evalDelete = (id: string) => invoke<EraseReport>("eval_delete", { id });
export const evalRunning = (slug: string) => invoke<boolean>("eval_running", { slug });
export const evalCollect = (id: string) => invoke<EvalRun>("eval_collect", { id });
export const evalStart = (request: { slug: string; version?: number; models?: string[]; tags?: string[]; offline?: boolean; batch?: boolean }) =>
  invoke<void>("eval_start", { request });
export const evalCancel = (slug: string) => invoke<void>("eval_cancel", { slug });
export const evalCompare = (before: string, after: string) => invoke<CompareRow[]>("eval_compare", { before, after });
export const agentAsk = (request: AskAgent) => invoke<Execution>("agent_ask", { request });
export const agentThreads = (slug: string) => invoke<AgentConversation[]>("agent_threads", { slug });
/** An empty name goes back to the first message. */
export const conversationRename = (conversation: string, name: string) => invoke<void>("conversation_rename", { conversation, name });
export const conversationsDelete = (slug: string, conversations: string[], all: boolean, stop: boolean, forget: boolean) =>
  invoke<EraseReport>("conversations_delete", { slug, conversations, all, stop, forget });
export const threadRuns = (slug: string, conversation: string) => invoke<ThreadRun[]>("thread_runs", { slug, conversation });
export const stopLive = (id: string) => invoke<void>("stop_live", { id });

// The assistant and its plans (ADR-0090).

export type PlanStatus =
  | "proposed"
  | "approved"
  | "applying"
  | "waiting"
  | "done"
  | "failed"
  | "stopped"
  | "rejected"
  | "replaced";

export type StepStatus =
  | "pending"
  | "waiting"
  | "cleared"
  | "applying"
  | "done"
  | "failed"
  | "skipped"
  | "refused"
  | "needs_you";

/** Why a step asks again on its own, whatever the answer to the plan. */
export type Sensitivity =
  | "removes"
  | "widens_access"
  | "elevates_level"
  | "changes_trusted"
  | "connects"
  | "spends"
  | "unattended"
  | "grants_autonomy"
  | "sets_budget";

export type ResourceKind = "agent" | "team" | "workflow" | "project" | "task" | "worker" | "server" | "connection";

/** One thing the platform does. `op` says which; the other fields are its own. A step may point at another with `{ step }`,
 * counted from 0. */
export type PlanOperation = { op: string } & Record<string, unknown>;

export interface PlanStep {
  operation: PlanOperation;
  why: string;
  sensitivity: Sensitivity[];
  hash: string;
  /** The steps of a workflow this one publishes that will act without asking. */
  acts?: string[];
  status: StepStatus;
  result?: string;
  /** Why it failed or was skipped, or what it waits for. */
  error?: string;
  decided_by?: string;
}

export interface Plan {
  id: string;
  /** Goes up with every write. */
  revision: number;
  conversation: string;
  proposed_by: string;
  title: string;
  summary: string;
  reused: { kind: ResourceKind; name: string; note: string }[];
  not_possible: string[];
  steps: PlanStep[];
  status: PlanStatus;
  /** The fingerprint an answer must carry: what was read is what is approved. */
  hash: string;
  created_at: number;
  decided_at?: number | null;
  decided_by?: string | null;
  updated_at: number;
  replaced_by?: string;
}

/** What stands behind a step: `brings` is what a ready-made agent or workflow would install, `definition` the workflow a
 * step publishes, turns on or runs, or a sentence naming the earlier step that writes it. */
export interface PlanBehind {
  label: "brings" | "definition";
  value: unknown;
}

export interface PlanView {
  plan: Plan;
  /** One entry per step, in order. */
  behind: (PlanBehind | null)[];
}

export interface AssistantConversation {
  conversation: string;
  title: string;
  going: boolean;
  runs: number;
  last_at: number;
}

export interface AskAssistant {
  prompt: string;
  /** Goes on with this conversation; empty starts a new one. */
  conversation?: string;
  model?: string;
  /** Where the person is: the assistant is told, and nothing more. */
  screen?: { name: string; subject?: string };
  /** Paths of files to attach. */
  attachments?: string[];
  idempotency_key?: string;
}

/** Whether the assistant can answer now: the model it would use, or the sentence that says why not. */
export interface AssistantReadiness {
  model: string | null;
  problem: string | null;
}
export const assistantReady = () => invoke<AssistantReadiness>("assistant_ready");
export const assistantAsk = (request: AskAssistant) => invoke<Execution>("assistant_ask", { request });
export const assistantConversations = () => invoke<AssistantConversation[]>("assistant_conversations");
export const assistantThread = (conversation: string) => invoke<ThreadRun[]>("assistant_thread", { conversation });
export const plans = (conversation: string | null, open: boolean) => invoke<Plan[]>("plans", { conversation, open });
export const planGet = (id: string) => invoke<PlanView>("plan_get", { id });
/** Approve or refuse a plan with the fingerprint that was shown. A yes is applied in the background: wait for `plans-changed`. */
export const planDecide = (id: string, hash: string, approve: boolean) =>
  invoke<Plan>("plan_decide", { id, hash, approve });
/** Answer a step that asks again, with the step's own fingerprint. `step` is the plan's number for it, counted from 0. */
export const planStepDecide = (id: string, step: number, hash: string, approve: boolean) =>
  invoke<Plan>("plan_step_decide", { id, step, hash, approve });
export const planStop = (id: string) => invoke<Plan>("plan_stop", { id });
/** Be told when a plan changes: answered, applied a step further, stopped. Read it again then. */
export function onPlansChanged(handler: () => void): Promise<UnlistenFn> {
  return listen<null>("plans-changed", () => handler());
}

// ---------------------------------------------------------------------------------------------------------------------
// Work the agents do in rounds, inside an envelope a person approved (ADR-0092)

export type WorkStatus = "planned" | "running" | "waiting_you" | "paused" | "done" | "failed" | "stopped";
export type WorkKind = "software" | "research" | "automation" | "other";

/** What happens to a call that would need somebody's yes: `contained` runs anything inside the copy and queues what leaves the computer
 * (ADR-0103); `manual`, `automatic` and `bypass` are the modes of ADR-0102. A record that says nothing is `automatic`. */
export type PermissionMode = "manual" | "automatic" | "bypass" | "contained";

/** What a person approved for a piece of work: it is the same document everywhere, and a limit is changed by writing a new one. */
export interface Envelope {
  max_cost_micros: number;
  max_active_minutes: number;
  max_rounds: number;
  max_agents: number;
  agents: string[];
  access: string[];
  commands: string[][];
  hosts: string[];
  disk_mb: number;
  /** What happens to a call the envelope does not allow on its own. Left out of the record when it is the default, `automatic`. */
  permissions?: PermissionMode;
  /** The access of each agent, by slug, as the assistant set it when it built the crew. Left out when empty. */
  crew?: Record<string, string[]>;
  /** What may wait in the outbox for the person: `git-push:origin/feat/*`, `slack:#releases:write`, `http:hooks.example.com`, `mcp:server`. */
  outbox?: string[];
}

/** The ceiling a person sets once: how far any envelope may go (ADR-0103). */
export interface Allowance {
  max_cost_micros: number;
  max_active_minutes: number;
  max_rounds: number;
  max_agents: number;
  disk_mb: number;
  /** The families of access an envelope may name (`read`, `write`, `git`, `agent`, `project`, `task`, `org`, `code`, `repo`, `exec`). */
  access: string[];
  hosts: string[];
  /** The kinds of action that may wait in the outbox (`git-push`, `github`, `gitlab`, `jira`, `slack`, `discord`, `mcp`, `http`, `webhook`, `db`). */
  outbox: string[];
  fetch_dependencies: boolean;
}

/** Where a piece of work stands before its build (ADR-0105). Work that did not begin with requirements is `building` from the start. */
export type WorkStage = "requirements" | "screens" | "architecture" | "awaiting_approval" | "building";

/** What the interview of a new system found, as the person confirmed it. */
export interface DesignBrief {
  summary: string;
  users: string[];
  roles: string[];
  data: string[];
  rules: string[];
  out_of_scope: string[];
  interface: boolean;
}

/** A change the person asked for while reviewing. */
export interface WorkRevision {
  at: number;
  by: string;
  request: string;
}

/** A requirement and the screens that show it, from `docs/screens/index.md`. */
export interface RequirementScreens {
  requirement: string;
  screens: string[];
  reason: string | null;
}

/** A task of the plan of a build (ADR-0111). */
export interface PlanTask {
  id: string;
  title: string;
  owner: string;
  depends_on: string[];
  requirements: string[];
  provides: string[];
  uses: string[];
  acceptance: string[];
  files: string[];
  estimate: { steps: number; tool_calls: number };
}

/** What the architects decided and closed, as Ranzip read it from their files. */
export interface WorkArchitecture {
  decisions: { id: string; title: string; owner: string; decision: string; why: string }[];
  conflicts: string[];
  assumptions: string[];
  endpoints: { id: string; method: string; path: string; input: string; output: string; errors: string }[];
  /** Each field is name, type, required and rules. */
  entities: { id: string; name: string; fields: [string, string, string, string][] }[];
  no_api: string | null;
  no_data: string | null;
}

/** Which tasks a change of the plan adds, changes, removes and touches. */
export interface PlanDiff {
  added: string[];
  changed: string[];
  removed: string[];
  affected: string[];
}

/** How big a set of tasks is and what it is expected to cost; no cost when the models have no known price. */
export interface PlanCost {
  steps: number;
  tool_calls: number;
  cost_micros: number | null;
}

/** A change asked for after Start (ADR-0112). Approving it names `hash`. */
export interface WorkChangeView {
  request: string;
  by: string;
  at: number;
  split_of: string | null;
  hash: string | null;
  diff: PlanDiff;
  tasks: PlanTask[];
  cost: PlanCost;
  left_micros: number;
  contracts: WorkContractChange[];
  access: Record<string, string[]>;
  /** Whether the architects' round for it is running now. */
  planning: boolean;
}

/** One thing of the architecture a change adds, rewrites or takes away. With neither side, a file whose text changed. */
export interface WorkContractChange {
  id: string;
  before: string | null;
  after: string | null;
}

/** What a person reviews before the build of a new system, read from the copy now. Start names `hash`. */
export interface WorkReviewView {
  stage: WorkStage;
  hash: string | null;
  /** Whether the documents in the copy are still what was checked. */
  current: boolean;
  requirements: string | null;
  plan: string | null;
  index: RequirementScreens[];
  screens: string[];
  brief: DesignBrief | null;
  build: Envelope | null;
  design_cost_micros: number;
  design_limit_micros: number;
  architects: string[];
  architecture: WorkArchitecture | null;
  tasks: PlanTask[];
  /** What each owner of a task may reach in the build. */
  access: Record<string, string[]>;
  cost: PlanCost | null;
  change: WorkChangeView | null;
  /** What the last request of the person changed in the plan. */
  changed: PlanDiff | null;
  revisions: WorkRevision[];
  /** The other files under `docs/` the review covers: the build reads them too. */
  others: string[];
  problems: string[];
}

/** A piece of work as the list reads it. */
export interface WorkRow {
  id: string;
  title: string;
  kind: WorkKind;
  status: WorkStatus;
  stage: WorkStage;
  note: string | null;
  conversation: string | null;
  rounds: number;
  max_rounds: number;
  cost_micros: number;
  max_cost_micros: number;
  active_ms: number;
  max_active_minutes: number;
  open_questions: number;
  agents: string[];
  updated_at: number;
  handed_over: boolean;
  files_changed: number;
}

export type RoundState = "running" | "done" | "failed" | "cancelled";
export type ActivityStatus = "todo" | "doing" | "blocked" | "done" | "failed";

export interface WorkRound {
  number: number;
  execution: string | null;
  started_at: number;
  finished_at: number | null;
  state: RoundState;
  cost_micros: number;
  active_ms: number;
  summary: string | null;
  failure: string | null;
  progress: boolean;
}

export interface WorkActivity {
  id: number;
  title: string;
  owner: string | null;
  status: ActivityStatus;
  depends_on: number[];
  note: string | null;
}

export interface WorkDecision {
  id: number;
  round: number;
  question: string;
  options: string[];
  hash: string;
  asked_at: number;
  answer: string | null;
  answered_by: string | null;
  answered_at: number | null;
}

export interface WorkEvidence {
  call_id: string;
  command: string[];
  exit_code: number;
  at: number;
}

export interface WorkDeliverable {
  summary: string;
  evidence: WorkEvidence[];
  tip: string | null;
  files_changed: number;
  added: number;
  removed: number;
  at: number;
  delivered_at: number | null;
}

export interface WorkMember {
  agent: string;
  rank: Rank;
  reports_to?: string | null;
  class?: ModelClass | null;
  responsibility?: string;
}
export interface WorkStructure {
  members: WorkMember[];
  derived: boolean;
}

export type Severity = "critical" | "high" | "medium" | "low";
export type ProblemStatus = "open" | "investigating" | "fixed" | "verified" | "wont_fix";

/** A problem the work found, with its life: who has it, why it happened, what fixed it and the command that proved the fix. */
export interface WorkProblem {
  /** Its number in this work, from 1; 0 for a problem noted before problems had numbers. */
  id: number;
  round: number;
  text: string;
  at: number;
  severity: Severity;
  owner: string | null;
  status: ProblemStatus;
  cause: string | null;
  fix: string | null;
  fixed_at: number | null;
  retest: WorkEvidence | null;
  /** The person who left it as it is, and why. Written by the platform only. */
  set_aside?: { by: string; reason: string; at: number };
}

/** What the coordinator, or an agent above, decided about a call that needed a yes. `superior`: an agent above the one that asked
 * gave the access it asked for, by rule (ADR-0103). */
export type Verdict = "approve" | "deny" | "person" | "superior";

export interface WorkJudgement {
  round: number;
  approval: string;
  /** The agent that asked, when it was an agent. */
  agent: string | null;
  tool: string;
  verdict: Verdict;
  reason: string;
  at: number;
}

/** A review of one commit by an agent that wrote none of the work. What it found was written by a model: show it as plain text. */
export interface WorkCodeReview {
  reviewer: string;
  tree: string;
  approved: boolean;
  summary: string;
  /** Left out of the record when there are none: `reviewRows` puts the empty list back. */
  findings: { severity: "critical" | "high" | "medium" | "low"; file?: string; line?: number; text: string }[];
  at: number;
}

/** A picture a proof kept. */
export interface ProofImage {
  hash: string;
  mime: string;
  width: number;
  height: number;
  bytes: number;
  alt: string;
}

export type ProofStatus = "proved" | "failed" | "stale" | "accepted" | "unproved";

/** How the criteria and approved screens of a work stand on proof (ADR-0109). `detail` is what a run found, written from a page: plain text. */
export interface ProofsView {
  required: boolean;
  browser: boolean;
  tip: string | null;
  criteria: { criterion: string; status: ProofStatus; detail: string | null; accepted_by: string | null; images: ProofImage[] }[];
  screens: { screen: string; status: ProofStatus; detail: string | null; accepted_by: string | null; images: ProofImage[] }[];
}

/** A file that is not handed over unless a person accepts it: written by the running system, or holding accounts (ADR-0114). */
export interface WorkHeldFile {
  path: string;
  why: "written" | "database" | "password_hash" | "account" | "session";
  object: string;
  accepted_by?: string | null;
  accepted_at?: number | null;
}

export interface Work {
  id: string;
  title: string;
  goal: string;
  criteria: string[];
  kind: WorkKind;
  conversation: string | null;
  plan: string | null;
  status: WorkStatus;
  note: string | null;
  envelope: Envelope;
  envelope_hash: string;
  approved_by: string;
  approved_at: number;
  extensions: { at: number; by: string; from: string; to: string }[];
  workspace: { repository: string; copy: string; branch: string; base: string; dirty: boolean } | null;
  rounds: WorkRound[];
  activities: WorkActivity[];
  decisions: WorkDecision[];
  problems: WorkProblem[];
  deliverable: WorkDeliverable | null;
  /** The commit the last delivery put in the person's repository, until it is taken back. */
  delivered?: string | null;
  /** What was decided about calls that needed a yes; the newest are kept. Left out of the record when there are none. */
  judgements?: WorkJudgement[];
  judging_cost_micros?: number;
  /** How its agents are arranged: given by a person, set by the coordinator or derived from the organisation. */
  structure?: WorkStructure | null;
  /** Before its build (ADR-0105). Left out of the record of work that is building. */
  stage?: WorkStage;
  brief?: DesignBrief | null;
  build?: { envelope: Envelope; envelope_hash: string } | null;
  review?: { hash: string; at: number; files: { path: string; sha256: string; bytes: number }[] } | null;
  revisions?: WorkRevision[];
  /** Reviews of the built tree by agents that wrote none of it (ADR-0110). Left out of the record when there are none. */
  reviews?: WorkCodeReview[];
  /** The proofs that were added (ADR-0109). Left out of the record when there are none; the Review reads how they stand from `work_proofs`. */
  proofs?: unknown[];
  held_back?: WorkHeldFile[];
  design_rounds?: number;
  /** The architects of a new system, the tasks of its build and a change that waits (ADR-0111, ADR-0112). */
  architects?: string[];
  task_plan?: { tasks: PlanTask[] } | null;
  replan?: { request: string; hash?: string | null } | null;
  project?: string | null;
  created_at: number;
  updated_at: number;
}

export interface WorkView {
  work: Work;
  left_cost_micros: number;
  left_active_ms: number;
  left_rounds: number;
  copy: string | null;
  /** What waits in the outbox to be sent, and what may or may not have gone out (ADR-0103). */
  outbox_open: number;
  outbox_in_doubt: number;
}

export interface WorkEvent {
  work: string;
  seq: number;
  at: number;
  kind: string;
  text: string;
}

export interface WorkChanges {
  files: { path: string; added: number | null; removed: number | null }[];
  total_files: number;
  added: number;
  removed: number;
  truncated: boolean;
}

export const works = (open: boolean, conversation: string | null = null) => invoke<WorkRow[]>("works", { open, conversation });
export const workGet = (id: string) => invoke<WorkView>("work_get", { id });
export const workEvents = (id: string, after = 0) => invoke<WorkEvent[]>("work_events", { id, after });
export const workPause = (id: string) => invoke<WorkRow>("work_pause", { id });
export const workStop = (id: string) => invoke<WorkRow>("work_stop", { id });
export const workContinue = (id: string) => invoke<WorkRow>("work_continue", { id });
/** A person's answer, bound to the fingerprint of the question that was shown. */
export const workAnswer = (id: string, question: number, hash: string, answer: string) => invoke<WorkRow>("work_answer", { id, question, hash, answer });
export const workExtend = (id: string, envelope: Envelope) => invoke<WorkRow>("work_extend", { id, envelope });
export const workDiscard = (id: string) => invoke<WorkRow>("work_discard", { id });
export const workReview = (id: string) => invoke<WorkReviewView>("work_review", { id });
/** Start the build of a new system, bound to the hash of the review the person read. */
export const workStartBuild = (id: string, hash: string) => invoke<WorkRow>("work_start_build", { id, hash });
export const workRevise = (id: string, request: string, planOnly = false) => invoke<WorkRow>("work_revise", { id, request, planOnly });
/** Ask for a change to what is being built. The architects plan it; only the tasks it touches wait. */
export const workReplan = (id: string, request: string) => invoke<WorkRow>("work_replan", { id, request });
/** Approve the change the person read, by its hash. */
export const workReplanApprove = (id: string, hash: string) => invoke<WorkRow>("work_replan_approve", { id, hash });
export const workReplanDrop = (id: string) => invoke<WorkRow>("work_replan_drop", { id });
/** The address of a screen of a new system in the isolated preview (ADR-0106). Windows serves custom schemes over http. */
export function previewUrl(work: string, file: string): string {
  const path = file.split("/").map(encodeURIComponent).join("/");
  const windows = typeof navigator !== "undefined" && /windows/i.test(navigator.userAgent);
  return windows ? `http://ranzip-preview.localhost/${work}/${path}` : `ranzip-preview://localhost/${work}/${path}`;
}
export const workChanges = (id: string) => invoke<WorkChanges>("work_changes", { id });
export const workPatch = (id: string, file: string | null) => invoke<{ text: string; truncated: boolean }>("work_patch", { id, file });
export const workProofs = (id: string) => invoke<ProofsView>("work_proofs", { id });
/** Run every proof again on the copy as it stands. Hands nothing over. */
export const workRunProofs = (id: string) => invoke<ProofsView>("work_run_proofs", { id });
/** Accept, by the person's name, a criterion no machine can prove. */
export const workAcceptCriterion = (id: string, criterion: string) => invoke<ProofsView>("work_accept_criterion", { id, criterion });
export const workAcceptFile = (id: string, path: string) => invoke<void>("work_accept_file", { id, path });
export const workSetProblemAside = (id: string, problem: number, reason: string) => invoke<void>("work_set_problem_aside", { id, problem, reason });
/** A picture a proof kept, as a `data:` address. */
export const workProofPicture = (id: string, hash: string) => invoke<string>("work_proof_picture", { id, hash });
/** Add the branch to the person's repository. Nothing is merged or pushed. Resolves with the branch's name. */
export const workDeliver = (id: string) => invoke<string>("work_deliver", { id });

// The end of a work (ADR-0103): what waits in its outbox, and the one confirmation that delivers the branch and sends what a person chose.

/** `releasing`: it was being sent when the program stopped, so it may or may not have gone out. */
export type OutboxState = "pending" | "releasing" | "sent" | "failed" | "discarded";

/** One thing the agents asked to do that leaves the computer. `preview` was written by a tool from what an agent said: it is text, never markup. */
export interface OutboxItem {
  id: string;
  work: string;
  execution: string;
  call_id: string;
  agent: string | null;
  tool: string;
  arguments: unknown;
  /** What a person releases is bound to this: an item that is not the call that was shown is not sent. */
  call_hash: string;
  preview: string;
  state: OutboxState;
  queued_at: number;
  decided_at: number | null;
  decided_by: string | null;
  result: string | null;
  error: string | null;
}

export interface ReleaseChoice {
  item: string;
  call_hash: string;
}

export interface Released {
  item: string;
  state: OutboxState;
  /** What the tool said, or why it was not sent. */
  said: string;
}

export interface WorkFinished {
  /** The branch that was added to the repository, when it was. */
  branch: string | null;
  released: Released[];
  /** Why the items were not sent, when the branch was added but sending failed as a whole: what was done is still told. */
  error: string | null;
}

export const workOutbox = (id: string) => invoke<OutboxItem[]>("work_outbox", { id });
/** Add the branch to the repository (when `deliver` and it is not there yet) and send the chosen items, each bound to the hash that was shown. */
export const workFinish = (id: string, deliver: boolean, items: ReleaseChoice[]) => invoke<WorkFinished>("work_finish", { id, deliver, items });
export const workOutboxDiscard = (id: string, item: string) => invoke<OutboxItem>("work_outbox_discard", { id, item });
/** Say whether an item that was `releasing` had gone out. */
export const workOutboxSettle = (id: string, item: string, sent: boolean) => invoke<OutboxItem>("work_outbox_settle", { id, item, sent });
/** Remove the delivered branch from the repository, if it is still what was delivered. Resolves with the branch's name. */
export const workUndoDelivery = (id: string) => invoke<string>("work_undo_delivery", { id });

// Conversations with the assistant: named and deleted by a person.
export const assistantConversationRename = (conversation: string, title: string) => invoke<void>("assistant_conversation_rename", { conversation, title });
export const assistantConversationDelete = (conversation: string, stop: boolean) => invoke<EraseReport>("assistant_conversation_delete", { conversation, stop });
export const openExternal = (url: string) => invoke<void>("open_external", { url });

export interface LiveBatch {
  execution: string;
  text: string;
  /** What the model is thinking, in the same pieces. */
  reasoning: string;
  /** Forget what was drawn before: another model took over. */
  reset: boolean;
}

/** The text of a run's answer while it is still being written. Resolves when the watch ends. */
export function watchLive(id: string, onBatch: (batch: LiveBatch) => void): Promise<void> {
  const channel = new Channel<LiveBatch>();
  channel.onmessage = onBatch;
  return invoke<void>("watch_live", { id, onText: channel });
}

// ---------------------------------------------------------------------------------------------------------------------
// Trees of work and teams

export interface TreeApproval {
  /** The execution that waits (a sub-run, or the root itself). */
  execution: string;
  agent: string | null;
  depth: number;
  approval: Approval;
}

/** One version of a team. */
export interface TeamVersion {
  team: Team;
  note: string | null;
  created_at: number;
}

export interface Team {
  version: number;
  tenant: string;
  slug: string;
  name: string;
  description: string;
  avatar: Face;
  lead: string;
  members: string[];
  updated_at: number;
}

export interface TeamView {
  team: Team;
  lead: AgentCard | null;
  members: AgentCard[];
  /** Names the team lists that are not agents any more. */
  missing: string[];
}

export interface TeamTemplate {
  id: string;
  name: string;
  description: string;
  emoji: string;
  color: string;
  lead: string;
  members: string[];
  installed: boolean;
}

export interface SaveTeam {
  slug: string;
  name: string;
  description?: string;
  emoji?: string;
  color?: string;
  image?: string | null;
  lead: string;
  members: string[];
}

export const runTree = (id: string) => invoke<Execution[]>("run_tree", { id });

/** A note the runs of one tree share. */
export interface TreeNote {
  key: string;
  value: string;
  author: string;
  version: number;
  updated_at: number;
}
export const treeNotes = (id: string) => invoke<TreeNote[]>("tree_notes", { id });
export const treeApprovals = (id: string) => invoke<TreeApproval[]>("tree_approvals", { id });
export const subRunCounts = (ids: string[]) => invoke<Record<string, number>>("sub_run_counts", { ids });
export const teamsList = () => invoke<TeamView[]>("teams_list");
export const teamSave = (team: SaveTeam) => invoke<TeamView>("team_save", { team });
export const teamRemove = (slug: string) => invoke<void>("team_remove", { slug });
export const teamVersions = (slug: string) => invoke<TeamVersion[]>("team_versions", { slug });
export const teamExport = (slug: string, version?: number) => invoke<string>("team_export", { slug, version });
export const teamRollback = (slug: string, version: number) => invoke<TeamView>("team_rollback", { slug, version });
export const teamImport = (file: string, rename?: string, acceptWider?: boolean) => invoke<TeamView>("team_import", { file, rename, acceptWider });
export const teamTemplates = () => invoke<TeamTemplate[]>("team_templates").then((list) => list.map(localTeamTemplate));
export const teamAddTemplate = (id: string, words?: TemplateWords, agents?: Record<string, TemplateWords>) => invoke<string>("team_add_template", { id, words, agents });

// ---- Workflows ------------------------------------------------------------------------------------------------------------

export type Day = "mon" | "tue" | "wed" | "thu" | "fri" | "sat" | "sun";
export type When = { type: "every"; minutes: number } | { type: "daily"; times: string[]; days: Day[] } | { type: "cron"; expr: string };
export type EventOn = "finished" | "failed" | "any";
export type Then = "refuse" | "continue";
export type Ask = "always" | "never";
export interface Remind {
  after_ms: number;
  connection: string;
  channel: string;
}
export type StepKind =
  | { type: "manual" }
  | { type: "schedule"; when: When; timezone?: string | null }
  | { type: "webhook"; source: string; label?: string | null; filter?: string | null; signed?: boolean }
  | { type: "event"; on: EventOn; agent?: string | null }
  | { type: "after_workflow"; workflow: string; on: EventOn }
  | { type: "task_changed"; project: string; on: "created" | "moved"; to?: TaskState | null }
  | { type: "task"; project: string; title: string; description?: string; assign?: Who | null; lane?: TaskState | null }
  | { type: "new_ticket"; source: "github" | "gitlab" | "jira"; connection?: string | null; project: string; every_minutes?: number | null; filter?: string | null }
  | { type: "agent"; agent: string; prompt: string; version?: number | null; model?: string | null; max_cost_micros?: number | null }
  | { type: "team"; team: string; prompt: string; model?: string | null; max_cost_micros?: number | null }
  | { type: "workflow"; workflow: string; input?: string; max_cost_micros?: number | null }
  | { type: "condition"; expr: string }
  | { type: "loop"; over: string; agent: string; prompt: string }
  | { type: "wait"; for_ms?: number | null; until?: string | null; timezone?: string | null }
  | { type: "approval"; message: string; show?: string[]; timeout_ms?: number | null; then?: Then; remind?: Remind | null }
  | { type: "question"; question: string; default?: string | null; timeout_ms?: number | null; then?: Then }
  | { type: "send"; service: "slack" | "discord"; connection?: string | null; channel: string; text: string; ask?: Ask }
  | { type: "http"; method: string; url: string; body?: string | null; ask?: Ask }
  | { type: "pull_request"; host: "github" | "gitlab"; connection?: string | null; repo: string; head: string; base: string; title: string; body?: string | null; draft?: boolean; ask?: Ask };
export type StepKindName = StepKind["type"];
export interface WfStep {
  id: string;
  title: string;
  x: number;
  y: number;
  kind: StepKind;
}
export interface WfEdge {
  from: string;
  to: string;
  label?: string | null;
}
export interface WorkflowSpec {
  name: string;
  description?: string;
  group?: string;
  steps: WfStep[];
  edges: WfEdge[];
  budget_micros?: number | null;
  period_budget?: { micros: number; period: "day" | "week" | "month" } | null;
  saves_minutes?: number | null;
}
export interface Workflow {
  id: string;
  tenant: string;
  slug: string;
  draft: WorkflowSpec;
  live_version: number | null;
  enabled: boolean;
  created_at: number;
  updated_at: number;
}
export type RunStateName = "running" | "waiting" | "completed" | "failed" | "cancelled";
export type StepStateName = "pending" | "running" | "waiting" | "done" | "failed" | "skipped";
export interface WfStepRun {
  state: StepStateName;
  started_at?: number | null;
  finished_at?: number | null;
  output?: unknown;
  error?: string | null;
  note?: string | null;
  execution?: string | null;
  executions?: string[];
  wait?: string | null;
  cost_micros: number;
}
export interface WfRun {
  id: string;
  slug: string;
  workflow: string;
  version: number | null;
  test: boolean;
  spec: WorkflowSpec;
  fired: { step: string; label: string; payload: unknown; at: number };
  state: RunStateName;
  steps: Record<string, WfStepRun>;
  cost_micros: number;
  error?: string | null;
  chain: number;
  from_run?: string | null;
  started_at: number;
  finished_at?: number | null;
  revision: number;
}
export type WaitKindName = "approval" | "question" | "action" | "timer";
export interface WfWait {
  id: string;
  run: string;
  workflow: string;
  step: string;
  kind: WaitKindName;
  title: string;
  message: string;
  shown: Record<string, unknown>;
  fingerprint: string;
  status: "pending" | "approved" | "refused" | "answered" | "elapsed" | "timed_out" | "cancelled";
  due_at?: number | null;
  then: Then;
  default_answer?: string | null;
  created_at: number;
  decided_at?: number | null;
  decided_by?: string | null;
  answer?: string | null;
  note?: string | null;
}
export type Health = { kind: "paused" } | { kind: "waiting"; count: number } | { kind: "failed"; count: number } | { kind: "healthy" };
export interface WfBar {
  run: string;
  state: RunStateName;
  waited: boolean;
  /** How long the run took, in milliseconds: the height of its bar. */
  ms: number;
}
export interface WfCard {
  workflow: Workflow;
  triggers: { step: string; kind: string; label: string }[];
  bars: WfBar[];
  health: Health;
  unpublished_changes: boolean;
  missed: number;
}
export interface WfFigures {
  active: number;
  paused: number;
  runs_week: number;
  finished_percent: number | null;
  waiting: number;
  oldest_wait_ms: number | null;
  saved_minutes: number | null;
}
export interface HostInfo {
  running: boolean;
  webhooks: boolean;
  listening: string | null;
  address: string;
}
export interface WfOverview {
  cards: WfCard[];
  figures: WfFigures;
  host: HostInfo;
}
export interface WfVersionRow {
  version: number;
  hash: string;
  note: string | null;
  created_at: number;
  confirmed: number;
}
export interface WfMissing {
  step: string;
  kind: "agent" | "team" | "connection";
  name: string;
}
export interface WfDetail {
  workflow: Workflow;
  /** What the current budget period has spent or holds, when there is one. */
  period_spent_micros?: number | null;
  versions: WfVersionRow[];
  missing: WfMissing[];
  to_confirm: string[];
  unpublished_changes: boolean;
}
export interface WfTemplate {
  id: string;
  name: string;
  description: string;
  group: string;
  triggers: string[];
  steps: number;
}
export interface WfDiffLine {
  kind: "same" | "added" | "removed";
  text: string;
}
export interface WfRunDetail {
  run: WfRun;
  waits: WfWait[];
}
export interface WfStepHistory {
  outcomes: StepStateName[];
  median_wait_ms: number | null;
}
export interface WfWebhook {
  url: string;
  signing_secret: string | null;
  listening: boolean;
}

/** The settings of the program that are kept in the database (`AppSettings` in `ranzip-core`). */
export interface AppSettings {
  context: { summaries: boolean };
  /** Finished runs older than `days` are compacted or deleted; `null` keeps everything for ever. */
  retention: { days: number | null; mode: "compact" | "delete" };
  /** An OpenTelemetry collector (OTLP over HTTP); `null` sends nothing. */
  /** `header` is only the name of a header the collector needs: its value is kept in the system keychain and is never returned. */
  telemetry: { endpoint: string | null; header?: string | null };
  knowledge: { ocr: boolean };
  /** The assistant's model (`null` uses the default), its steps and the most one answer may cost. */
  assistant: { model: string | null; max_iterations: number; max_cost_micros: number | null; no_cost_limit: boolean };
  /** The ceiling every envelope is held under; `null` until a person sets one or approves a plan that proposes one (ADR-0103). */
  allowance: Allowance | null;
}

/** What a pass of retention did, or would do. */
export interface RetentionReport {
  runs: number;
  compacted: number;
  deleted: number;
  kept_because_referenced: number;
  events: number;
  checkpoints: number;
  tool_calls: number;
  approvals: number;
  snapshots: number;
  bytes: number;
}

export const appSettings = () => invoke<AppSettings>("app_settings_get");
/** A copy of the database made before an upgrade: the way back to an earlier version. */
export interface DatabaseCopy {
  path: string;
  schema: number;
  bytes: number;
  made_at: number;
}
export const databaseCopies = () => invoke<DatabaseCopy[]>("database_copies");
export const deleteDatabaseCopies = () => invoke<number>("database_copies_delete");
/** The ceiling a person starts from. */
export const allowanceDefault = () => invoke<Allowance>("allowance_default");
export const telemetrySetHeader = (name: string | null, value: string | null) =>
  invoke<AppSettings>("telemetry_set_header", { name, value });
export const retentionPreview = (days: number, mode: "compact" | "delete") => invoke<RetentionReport>("retention_preview", { days, mode });
export const retentionRun = () => invoke<RetentionReport>("retention_run");

/** What a run would probably cost and how long it would take. */
export interface RunEstimate {
  basis: { kind: "history"; runs: number } | { kind: "rough" };
  input_tokens: number;
  output_tokens: number;
  active_ms: number;
  /** Millionths of a dollar; `null` when the model has no known price. */
  cost_micros: number | null;
}

export const estimateRun = (promptChars: number, attachedChars: number, model?: string, agent?: string) =>
  invoke<RunEstimate>("estimate_run", { promptChars, attachedChars, model: model || null, agent: agent || null });
export const appSettingsSet = (settings: AppSettings) => invoke<AppSettings>("app_settings_set", { settings });

export const workflowHost = () => invoke<HostInfo>("workflow_host");
export const workflowSettingsSet = (webhooks: boolean, address: string) => invoke<HostInfo>("workflow_settings_set", { webhooks, address });
export const workflowsOverview = () => invoke<WfOverview>("workflows_overview");
export const workflowDetail = (id: string) => invoke<WfDetail>("workflow_detail", { id });
export const workflowCreate = (slug: string, name: string) => invoke<Workflow>("workflow_create", { slug, name });
export const workflowSave = (id: string, spec: WorkflowSpec) => invoke<Workflow>("workflow_save", { id, spec });
export const workflowPublish = (id: string, note: string | null, confirm: boolean) =>
  invoke<{ version: number; written: boolean }>("workflow_publish", { id, note, confirm });
export const workflowRollback = (id: string, to: number, confirm: boolean) =>
  invoke<{ version: number; written: boolean }>("workflow_rollback", { id, to, confirm });
export const workflowSetEnabled = (id: string, enabled: boolean) => invoke<void>("workflow_set_enabled", { id, enabled });
/** What deleting a workflow would take, and the workflows that name it. */
export interface WorkflowUses {
  runs: number;
  active: number;
  used_by: string[];
}
/** What deleting a workflow or one of its runs did: everything goes, or `kept` says why nothing did. */
export interface WorkflowErase {
  runs: number;
  executions: number;
  kept: KeepReason | null;
}
export const workflowUses = (id: string) => invoke<WorkflowUses>("workflow_uses", { id });
export const workflowRemove = (id: string, stop: boolean) => invoke<WorkflowErase>("workflow_remove", { id, stop });
export const workflowRunDelete = (run: string, stop: boolean) => invoke<WorkflowErase>("workflow_run_delete", { run, stop });
export const workflowExport = (id: string, version?: number) => invoke<string>("workflow_export", { id, version: version ?? null });
export const workflowImport = (contents: string) => invoke<{ workflow: Workflow; created: boolean; changed: boolean }>("workflow_import", { contents });
export const workflowTemplates = () => invoke<WfTemplate[]>("workflow_templates").then((list) => list.map(localWorkflowTemplate));
export const workflowAddTemplate = (template: string, words?: TemplateWords) => invoke<{ workflow: Workflow; missing: WfMissing[] }>("workflow_add_template", { template, words });
export const workflowDiff = (id: string, from: string, to: string) => invoke<WfDiffLine[]>("workflow_diff", { id, from, to });
export const workflowOutline = (id: string, which: string) => invoke<string>("workflow_outline", { id, which });
export const workflowStart = (id: string, test: boolean, payload?: unknown, trigger?: string) =>
  invoke<WfRun>("workflow_start", { request: { id, test, payload: payload ?? {}, trigger: trigger ?? null } });
export const workflowRuns = (id?: string, limit?: number) => invoke<WfRun[]>("workflow_runs", { id: id ?? null, limit: limit ?? null });
export const workflowRun = (run: string) => invoke<WfRunDetail>("workflow_run", { run });
export const workflowCancel = (run: string) => invoke<WfRun>("workflow_cancel", { run });
export const workflowWaits = () => invoke<WfWait[]>("workflow_waits");
export const workflowDecide = (wait: string, fingerprint: string, verdict: "approve" | "refuse" | "answer", text?: string, note?: string) =>
  invoke<WfWait>("workflow_decide", { request: { wait, fingerprint, verdict, text: text ?? null, note: note ?? null } });
export const workflowStepHistory = (id: string, step: string) => invoke<WfStepHistory>("workflow_step_history", { id, step });
export const workflowWebhook = (id: string, reset = false) => invoke<WfWebhook>("workflow_webhook", { id, reset });

// ---------------------------------------------------------------------------------------------------------------------
// Projects and tasks

export type Who = { type: "you" } | { type: "agent"; slug: string } | { type: "team"; slug: string };
export type TaskState = "backlog" | "in_progress" | "review" | "done";
export type TaskPriority = "urgent" | "high" | "normal" | "low";
export type RunOutcome = "running" | "waiting" | "finished" | "failed" | "cancelled";
export type NeedsYou = "review" | "run_failed" | "run_waiting";

export interface TaskRun {
  execution: string;
  started_at: number;
  ended_at: number | null;
  outcome: RunOutcome;
  note: string | null;
  reason: string | null;
  cost_micros: number;
}

export interface TaskLink {
  url: string;
  title: string | null;
}

export interface Deliverable {
  id: string;
  kind: "answer" | "link" | "file";
  title: string;
  body: string;
  by: Who | null;
  at: number;
  execution: string | null;
}

export interface Task {
  id: string;
  project: string;
  key: string;
  title: string;
  description: string;
  state: TaskState;
  /** The lane it was put in, when the project has its own. */
  lane?: string | null;
  repeat?: Repeat | null;
  priority: TaskPriority;
  assignee: Who | null;
  progress: number;
  start: string | null;
  due: string | null;
  depends_on: string[];
  links: TaskLink[];
  deliverables: Deliverable[];
  runs: TaskRun[];
  run_requested: { note: string | null; error: string | null } | null;
  /** The task of a work's plan it mirrors. While `live`, the work moves it. */
  work?: { work: string; task: string; live: boolean } | null;
  rank: number;
  revision: number;
  created_at: number;
  updated_at: number;
}

export interface TaskView {
  task: Task;
  blocked_by: string[];
  needs_you: NeedsYou | null;
  working: boolean;
}

export interface ProjectLane {
  id: string;
  name: string;
  counts_as: TaskState;
}

export interface Project {
  id: string;
  key: string;
  name: string;
  description: string;
  manager: string | null;
  start: string | null;
  due: string | null;
  cost_limit_micros: number | null;
  archived: boolean;
  /** The board's own lanes; empty for the usual four. */
  lanes?: ProjectLane[];
  next_task: number;
  created_at: number;
  updated_at: number;
}

export interface Counts {
  backlog: number;
  in_progress: number;
  review: number;
  done: number;
}

export interface ProjectCard {
  project: Project;
  counts: Counts;
  needs_you: number;
  assignees: Who[];
}

export interface Board {
  project: Project;
  tasks: TaskView[];
  manager_run: { execution: string; waiting: boolean } | null;
}

export type ProjectEventKind =
  | { type: "project_created" }
  | { type: "project_edited" }
  | { type: "project_archived"; archived: boolean }
  | { type: "task_created"; title: string }
  | { type: "task_edited" }
  | { type: "lane_changed"; from: string; to: string }
  | { type: "repeated"; from: string }
  | { type: "moved"; from: TaskState; to: TaskState; approved_by?: string; note?: string }
  | { type: "assigned"; to?: Who }
  | { type: "run_started"; execution: string }
  | { type: "run_finished"; execution: string }
  | { type: "run_failed"; execution: string; reason: string }
  | { type: "start_failed"; reason: string }
  | { type: "run_cancelled"; execution: string }
  | { type: "blocked"; by: string[] }
  | { type: "progress"; percent: number }
  | { type: "deliverable"; title: string }
  | { type: "comment"; text: string }
  | { type: "linked"; url: string }
  | { type: "manager_asked"; execution: string };

export interface ProjectEvent {
  seq: number;
  project: string;
  task: string | null;
  by: Who | null;
  kind: ProjectEventKind;
  at: number;
}

export interface PullState {
  number: number;
  title: string;
  state: string;
  draft: boolean;
}

export interface TaskPage {
  task: TaskView;
  events: ProjectEvent[];
  links: { url: string; pull: PullState | null }[];
}

export interface TaskNeed {
  key: string;
  title: string;
  project: string;
  project_name: string;
  needs: NeedsYou;
  assignee: Who | null;
  at: number;
}

export interface TaskIndexRow {
  key: string;
  title: string;
  project: string;
  state: TaskState;
}

export interface NewProjectRequest {
  key: string;
  name: string;
  description: string;
  manager: string | null;
  start: string | null;
  due: string | null;
  cost_limit_micros: number | null;
}

export interface ProjectFields {
  name: string;
  description: string;
  manager: string | null;
  start: string | null;
  due: string | null;
  cost_limit_micros: number | null;
  archived: boolean;
}

export interface NewTaskRequest {
  title: string;
  description?: string;
  state?: TaskState | null;
  lane?: string | null;
  priority?: TaskPriority;
  assignee?: Who | null;
  start?: string | null;
  due?: string | null;
  depends_on?: string[];
  links?: TaskLink[];
}

export interface RepeatSpec {
  when: When;
  timezone: string | null;
}
export interface Repeat extends RepeatSpec {
  next_at: number;
  missed: number;
}

export interface TaskFields {
  title: string;
  description: string;
  priority: TaskPriority;
  assignee: Who | null;
  start: string | null;
  due: string | null;
  depends_on: string[];
  links: TaskLink[];
  progress: number;
  repeat?: RepeatSpec | null;
}

export interface TaskMove {
  to: TaskState;
  lane?: string | null;
  index?: number | null;
  note?: string | null;
  cancel_run?: boolean;
}

/** The words a failed move starts with when a run is going and would be stopped. */
export const RUN_GOING = "run going:";

// The store leaves out lists that are empty and fields that are not set; the screens always get all of them.
const fillTask = (t: Partial<Task> & Pick<Task, "key">): Task =>
  ({
    description: "",
    assignee: null,
    start: null,
    due: null,
    progress: 0,
    depends_on: [],
    links: [],
    deliverables: [],
    runs: [],
    run_requested: null,
    ...t,
  }) as Task;
const fillView = (v: TaskView): TaskView => ({ ...v, task: fillTask(v.task) });
const fillProject = (p: Project): Project => ({
  ...p,
  description: p.description ?? "",
  manager: p.manager ?? null,
  start: p.start ?? null,
  due: p.due ?? null,
  cost_limit_micros: p.cost_limit_micros ?? null,
});

export const projectsOverview = (archived = false) =>
  invoke<ProjectCard[]>("projects_overview", { archived }).then((cards) => cards.map((c) => ({ ...c, project: fillProject(c.project) })));
export const projectCreate = (request: NewProjectRequest) => invoke<Project>("project_create", { new: request }).then(fillProject);
export const projectUpdate = (key: string, fields: ProjectFields) => invoke<Project>("project_update", { key, fields }).then(fillProject);
export const projectSetLanes = (key: string, lanes: { id: string | null; name: string; counts_as: TaskState }[]) =>
  invoke<Project>("project_set_lanes", { key, lanes }).then(fillProject);
export interface ProjectImportPreview {
  key: string;
  name: string;
  lanes: string[];
  tasks: number;
  repeating: number;
  links: number;
  missing: string[];
  taken: boolean;
}
export const projectExport = (key: string) => invoke<string>("project_export", { key });
export const projectImportPreview = (contents: string, key: string | null) => invoke<ProjectImportPreview>("project_import_preview", { contents, key });
export const projectImport = (contents: string, key: string | null) => invoke<ProjectImportPreview>("project_import", { contents, key });
export const projectRemove = (key: string) => invoke<void>("project_remove", { key });
export const projectBoard = (key: string) =>
  invoke<Board>("project_board", { key }).then((b) => ({ ...b, project: fillProject(b.project), tasks: b.tasks.map(fillView) }));
export const projectAsk = (key: string, prompt?: string) => invoke<string>("project_ask", { key, prompt: prompt ?? null });
export const projectHistory = (key: string, limit = 100) => invoke<ProjectEvent[]>("project_history", { key, limit });
export const taskAdd = (project: string, request: NewTaskRequest) => invoke<Task>("task_add", { project, new: request }).then(fillTask);
export const taskUpdate = (key: string, fields: TaskFields) => invoke<Task>("task_update", { key, fields }).then(fillTask);
export const taskMove = (key: string, mv: TaskMove) => invoke<Task>("task_move", { key, mv }).then(fillTask);
export const taskRestart = (key: string, note?: string) => invoke<Task>("task_restart", { key, note: note ?? null }).then(fillTask);
export const taskRemove = (key: string) => invoke<void>("task_remove", { key });
export const taskDetail = (key: string) => invoke<TaskPage>("task_detail", { key }).then((p) => ({ ...p, task: fillView(p.task) }));
export const taskComment = (key: string, body: string) => invoke<void>("task_comment", { key, body });
export const taskLink = (key: string, url: string, title?: string) => invoke<Task>("task_link", { key, url, title: title ?? null }).then(fillTask);
export const taskDeliver = (key: string, kind: "answer" | "link", title: string, body: string) =>
  invoke<Task>("task_deliver", { key, kind, title, body }).then(fillTask);
export const tasksNeedingYou = () => invoke<TaskNeed[]>("tasks_needing_you");
export const tasksIndex = () => invoke<TaskIndexRow[]>("tasks_index");

// ---------------------------------------------------------------------------------------------------------------------
// The workforce

export type AutonomyLevel = "suggest" | "ask" | "notify" | "budgeted" | "full";

export interface WorkerSchedule {
  enabled: boolean;
  plan: When;
  report: When;
  timezone?: string | null;
  last_plan?: number | null;
  last_report?: number | null;
}

export type WorkerKind = "agent" | "team";
/** How much responsibility a worker carries. */
export type Rank = "strategic" | "specialist" | "operational";
/** How capable a model must be, from the cheapest. */
export type ModelClass = "economy" | "standard" | "advanced";
export interface Worker {
  tenant: string;
  agent: string;
  /** Absent for an agent. */
  kind?: WorkerKind;
  role: string;
  department: string;
  /** Who it answers to: another worker, or you (none). */
  reports_to: string | null;
  manager: boolean;
  autonomy: AutonomyLevel;
  weekly_budget_micros: number | null;
  task_time_ms: number;
  still_ask: string[];
  schedule: WorkerSchedule;
  /** Set by a person; derived from who reports to it when absent. */
  rank?: Rank | null;
  /** The class of model it works with; its rank's when absent. */
  class?: ModelClass | null;
  /** A model it prefers, among the ones its agent allows. */
  model?: string | null;
  revision: number;
  hired_at: number;
  updated_at: number;
}

export interface Department {
  slug: string;
  name: string;
  description: string;
  lead: string | null;
}

/** How models are chosen for delegated work, Work and workers' runs. */
export interface AllocationPolicy {
  enabled: boolean;
  /** The models of each class, best first; a class that is left out takes what is connected. */
  class_models?: Partial<Record<ModelClass, string[]>>;
  max_class: ModelClass;
  /** The most the advanced models may cost in a week, in millionths of a dollar. */
  advanced_weekly_cap_micros?: number | null;
  escalation: boolean;
  max_escalations: number;
}

export interface OrgSettings {
  weekly_budget_micros: number | null;
  default_level: AutonomyLevel;
  departments: Department[];
  seen_until?: number | null;
  /** The day a week of budgets and spend starts. */
  week_start?: Day;
  allocation?: AllocationPolicy;
}

export interface Figures {
  tasks: number;
  on_time_done: number;
  on_time_all: number;
  eval: number | null;
  week_micros: number;
  waiting: number;
}

export type WorkerStatus = "ok" | "warn" | "err";

export interface WorkerView {
  worker: Worker;
  name: string;
  description: string;
  avatar: Face;
  status: WorkerStatus | null;
  /** For a worker with reports, everyone below it too. */
  figures: Figures;
  own: Figures;
  reports: string[];
  budget_left_micros: number | null;
  archived: boolean;
}

export interface YouView {
  to_review: number;
  approvals: number;
  reports: string[];
}

export interface Overview {
  settings: OrgSettings;
  workers: WorkerView[];
  you: YouView;
  open_tasks: number;
  due_this_week: number;
  waiting_approvals: number;
  waiting_reviews: number;
  week_micros: number;
  budget_micros: number | null;
  running: number;
  busy: number;
  week: string;
}

export type ActivityLevel = "OK" | "INFO" | "WAIT" | "WARN" | "ERR";

export interface ActivityLine {
  id: string;
  at: number;
  level: ActivityLevel;
  source: string;
  text: string;
  kind: "suggestion" | "unattended" | "waiting" | "failed" | "plan" | "report" | "budget" | "org";
  run: string | null;
}

export interface Notice {
  id: string;
  kind: "suggestion" | "notice" | "report";
  at: number;
  worker: string | null;
  title: string;
  text: string;
  run: string | null;
}

export type ReportKind = "plan" | "report";
export type ReportStatus = "running" | "done" | "failed";

export interface OrgReport {
  id: string;
  worker: string;
  kind: ReportKind;
  week: string;
  run: string;
  status: ReportStatus;
  body: string;
  error?: string | null;
  by: string;
  started_at: number;
  finished_at?: number | null;
}

export interface OpenTask {
  key: string;
  title: string;
  state: TaskState;
  due: string | null;
  late: boolean;
}

export interface WorkerDetail {
  view: WorkerView;
  spend_days: number[];
  spend_last_week_micros: number;
  tasks: OpenTask[];
  activity: ActivityLine[];
  reports: OrgReport[];
  busy_with: ReportKind | null;
}

export interface NewWorkerRequest {
  agent: string;
  kind?: WorkerKind;
  role: string;
  department: string;
  reports_to: string | null;
  manager: boolean;
  autonomy: AutonomyLevel | null;
  weekly_budget_micros: number | null;
  task_time_ms: number | null;
  still_ask: string[];
}

export interface WorkerFields {
  role: string;
  department: string;
  reports_to: string | null;
  manager: boolean;
  autonomy: AutonomyLevel;
  weekly_budget_micros: number | null;
  task_time_ms: number;
  still_ask: string[];
  schedule_enabled: boolean;
  /** Carried as it is: leaving them out would take them away. */
  rank: Rank | null;
  class: ModelClass | null;
  model: string | null;
}

export interface SettingsFields {
  weekly_budget_micros: number | null;
  default_level: AutonomyLevel;
  departments: Department[];
  week_start: Day;
  /** Left out, how models are chosen stays as it is. */
  allocation?: AllocationPolicy;
}

const fillDepartment = (d: Department): Department => ({ ...d, description: d.description ?? "", lead: d.lead ?? null });
export const DEFAULT_POLICY: AllocationPolicy = { enabled: true, class_models: {}, max_class: "advanced", advanced_weekly_cap_micros: null, escalation: true, max_escalations: 2 };
const fillPolicy = (p: AllocationPolicy | undefined): AllocationPolicy => ({ ...DEFAULT_POLICY, ...p, class_models: p?.class_models ?? {}, advanced_weekly_cap_micros: p?.advanced_weekly_cap_micros ?? null });
const fillSettings = (s: OrgSettings): OrgSettings => ({
  ...s,
  weekly_budget_micros: s.weekly_budget_micros ?? null,
  departments: s.departments.map(fillDepartment),
  week_start: s.week_start ?? "mon",
  allocation: fillPolicy(s.allocation),
});
const fillWorker = (w: Worker): Worker => ({
  ...w,
  reports_to: w.reports_to ?? null,
  weekly_budget_micros: w.weekly_budget_micros ?? null,
  still_ask: w.still_ask ?? [],
  rank: w.rank ?? null,
  class: w.class ?? null,
  model: w.model ?? null,
});
const fillFigures = (f: Figures): Figures => ({ ...f, eval: f.eval ?? null });
const fillWorkerView = (v: WorkerView): WorkerView => ({
  ...v,
  worker: fillWorker(v.worker),
  status: v.status ?? null,
  figures: fillFigures(v.figures),
  own: fillFigures(v.own),
  budget_left_micros: v.budget_left_micros ?? null,
});
const fillActivity = (l: ActivityLine): ActivityLine => ({ ...l, run: l.run ?? null });

export const workforceOverview = () =>
  invoke<Overview>("workforce_overview").then((o) => ({ ...o, settings: fillSettings(o.settings), budget_micros: o.budget_micros ?? null, workers: o.workers.map(fillWorkerView) }));
export const workerDetail = (agent: string) =>
  invoke<WorkerDetail>("worker_detail", { agent }).then((d) => ({
    ...d,
    view: fillWorkerView(d.view),
    activity: d.activity.map(fillActivity),
    busy_with: d.busy_with ?? null,
    tasks: d.tasks.map((t) => ({ ...t, due: t.due ?? null })),
  }));
export const workerHire = (request: NewWorkerRequest) => invoke<Worker>("worker_hire", { new: request }).then(fillWorker);
export interface OrgRowChange {
  field: "level" | "budget" | "still_ask" | "manager" | "task_time";
  before: string | null;
  after: string | null;
}
export interface OrgPreviewRow {
  name: string;
  role: string;
  department: string;
  reports_to: string;
  action: "none" | "update" | "hire" | "hire_team" | "error";
  problem: string | null;
  changes: OrgRowChange[];
}
export interface OrgPreview {
  rows: OrgPreviewRow[];
  new_departments: string[];
  changes: number;
  problem: string | null;
  fingerprint: string;
}
export const orgExport = () => invoke<string>("org_export");
export const orgImportPreview = (contents: string) => invoke<OrgPreview>("org_import_preview", { contents });
export const orgImport = (contents: string, fingerprint: string) => invoke<OrgPreview>("org_import", { contents, fingerprint });
export const workerMove = (agent: string, department: string) => invoke<Worker>("worker_move", { agent, department }).then(fillWorker);
export const workerEdit = (agent: string, fields: WorkerFields) => invoke<Worker>("worker_edit", { agent, fields }).then(fillWorker);
export const workerFire = (agent: string) => invoke<void>("worker_fire", { agent });
export const workforceAllocationSave = (policy: AllocationPolicy) => invoke<OrgSettings>("workforce_allocation_save", { policy }).then(fillSettings);
export const workforceSettingsSave = (fields: SettingsFields) => invoke<OrgSettings>("workforce_settings_save", { fields }).then(fillSettings);
// What was spent, and how models did (ADR-0099).
export type UsageBy = "agent" | "team" | "project" | "work" | "activity" | "model" | "provider";
export const USAGE_BY: UsageBy[] = ["model", "agent", "team", "project", "work", "activity", "provider"];
export type ActivityKind = "plan" | "research" | "code" | "review" | "write" | "operate" | "other";
export type Degree = "low" | "medium" | "high";
export interface UsageLine {
  key: string;
  calls: number;
  input_tokens: number;
  output_tokens: number;
  cost_micros: number;
  share: number;
  approximate: boolean;
}
export interface UsageReport {
  by: UsageBy;
  days: number;
  total: { calls: number; input_tokens: number; output_tokens: number; cost_micros: number; approximate: boolean };
  rows: UsageLine[];
}
export interface QualityRow {
  model: string;
  kind: ActivityKind;
  tasks: number;
  first_try_ok: number;
  rate: number;
  escalated: number;
  avg_cost_micros: number;
}
export interface Saving {
  kind: ActivityKind;
  complexity: Degree;
  from: ModelClass;
  to: ModelClass;
  tasks: number;
  measured: number;
  rate: number;
  saved_micros: number;
}
export interface SavingsReport {
  days: number;
  savings: Saving[];
  saved_micros: number;
}
export const usageReport = (by: UsageBy, days: number) => invoke<UsageReport>("usage_report", { by, days });
export const usageQuality = (days: number) => invoke<QualityRow[]>("usage_quality", { days });
export const usageSavings = (days: number) => invoke<SavingsReport>("usage_savings", { days });
export const workforceActivity = (limit = 100) => invoke<ActivityLine[]>("workforce_activity", { limit }).then((l) => l.map(fillActivity));
export const workforceNotices = () => invoke<Notice[]>("workforce_notices").then((n) => n.map((x) => ({ ...x, run: x.run ?? null })));
export const workforceMarkSeen = () => invoke<void>("workforce_mark_seen");
export const workerPlan = (agent: string, prompt?: string) => invoke<OrgReport>("worker_plan", { agent, prompt: prompt ?? null });
export const workerReport = (agent: string, prompt?: string) => invoke<OrgReport>("worker_report", { agent, prompt: prompt ?? null });

/** On a macOS app, the language of what the system draws (file dialogs); nothing means follow the system. */
export const appLanguageSet = (code: string | null) => invoke<void>("app_language_set", { code });
