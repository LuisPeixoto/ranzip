// What the access editor does to a definition (ADR-0083). Every change is a pure function of the lists, so opening a definition and
// saving it without a change makes no new version. The backend reads the entries and decides what they allow; nothing here does.

export type PermissionLevel = "suggest" | "careful" | "read_freely" | "trusted";
export const PERMISSION_LEVELS: PermissionLevel[] = ["suggest", "careful", "read_freely", "trusted"];

export interface AgentPermissions {
  level: PermissionLevel;
  always_ask?: string[];
  always_allow?: string[];
  never?: string[];
}

/** The parts of a definition the editor changes. */
export interface Lists {
  tools: string[];
  access: string[];
  permissions?: AgentPermissions;
}

export type Exception = "level" | "allow" | "ask" | "never";
export type ListName = "tools" | "access" | "always_ask" | "always_allow" | "never";
export type ServerState = "all" | "some" | "none";

const LIST_OF = { allow: "always_allow", ask: "always_ask", never: "never" } as const;
const WORKSPACE_READS = ["workspace.list", "workspace.read", "workspace.search"];
const WORKSPACE_WRITES = ["workspace.write", "workspace.edit"];

/** A tool pattern: a tool id, or a prefix ending in `*`. */
export const covers = (pattern: string, id: string): boolean => (pattern.endsWith("*") ? id.startsWith(pattern.slice(0, -1)) : pattern === id);

const unique = (list: string[]): string[] => [...new Set(list)];
const prefixOf = (server: string): string => `mcp.${server}.`;
/** A pattern that gives every tool a server has or will have. */
const wholly = (pattern: string, server: string): boolean => pattern.endsWith("*") && prefixOf(server).startsWith(pattern.slice(0, -1));

export const levelOf = (spec: Lists): PermissionLevel => spec.permissions?.level ?? "careful";

export function withLevel<T extends Lists>(spec: T, level: PermissionLevel): T {
  return { ...spec, permissions: { ...(spec.permissions ?? {}), level } };
}

export function serverState(spec: Lists, server: string, ids: string[]): ServerState {
  if (spec.access.includes(`mcp:${server}`) || spec.tools.some((p) => wholly(p, server))) return "all";
  const some = spec.tools.some((p) => p.startsWith(prefixOf(server)) || ids.some((id) => covers(p, id)));
  return some ? "some" : "none";
}

/** Give a server's tools, those added later too, or take everything of it away. `servers` are the names there are. */
export function withServer<T extends Lists>(spec: T, server: string, on: boolean, servers: string[]): T {
  const tools: string[] = [];
  for (const pattern of spec.tools) {
    if (pattern.startsWith(prefixOf(server))) continue;
    // A pattern wider than this server, such as `mcp.*`, becomes one for each of the others.
    if (!on && wholly(pattern, server)) tools.push(...servers.filter((s) => s !== server).map((s) => `${prefixOf(s)}*`));
    else tools.push(pattern);
  }
  const access = spec.access.filter((entry) => entry !== `mcp:${server}`);
  return { ...spec, tools: unique(tools), access: on ? [...access, `mcp:${server}`] : access };
}

/** True when the definition's own entries give the tool (a resource such as `db:` may give it too: the review says so). */
export function listed(spec: Lists, id: string): boolean {
  const server = id.startsWith("mcp.") ? id.split(".")[1] : null;
  return (server !== null && spec.access.includes(`mcp:${server}`)) || spec.tools.some((p) => covers(p, id));
}

/** Give or take one tool. `known` are the ids there are, which is what a pattern wider than the tool is replaced by. */
export function withTool<T extends Lists>(spec: T, id: string, on: boolean, known: string[]): T {
  if (on) return listed(spec, id) ? spec : { ...spec, tools: [...spec.tools, id] };
  const tools: string[] = [];
  for (const pattern of spec.tools) {
    if (!covers(pattern, id)) tools.push(pattern);
    else if (pattern !== id) tools.push(...known.filter((other) => other !== id && covers(pattern, other)));
  }
  let access = spec.access;
  if (id.startsWith("mcp.")) {
    const server = id.split(".")[1];
    if (access.includes(`mcp:${server}`)) {
      access = access.filter((entry) => entry !== `mcp:${server}`);
      tools.push(...known.filter((other) => other !== id && other.startsWith(prefixOf(server))));
    }
  }
  return { ...spec, tools: unique(tools), access };
}

/** The exception set on a tool, and the wider pattern it comes from when it was not set on this tool alone. */
export function exceptionOf(spec: Lists, id: string): { value: Exception; by: string | null } {
  // The same order the runtime reads them in: never wins over always ask, which wins over always allow.
  for (const value of ["never", "ask", "allow"] as const) {
    const found = (spec.permissions?.[LIST_OF[value]] ?? []).filter((p) => covers(p, id));
    if (found.length) return { value, by: found.includes(id) ? null : found[0] };
  }
  return { value: "level", by: null };
}

export function withException<T extends Lists>(spec: T, id: string, value: Exception): T {
  if (value === "level" && !spec.permissions) return spec;
  const permissions: AgentPermissions = { ...(spec.permissions ?? { level: "careful" }) };
  for (const list of ["always_ask", "always_allow", "never"] as const) permissions[list] = (permissions[list] ?? []).filter((p) => p !== id);
  if (value !== "level") permissions[LIST_OF[value]] = [...(permissions[LIST_OF[value]] ?? []), id];
  return { ...spec, permissions };
}

export function withAccess<T extends Lists>(spec: T, entry: string): T {
  return spec.access.includes(entry) ? spec : { ...spec, access: [...spec.access, entry] };
}

/** Take one entry out of one list, as the list of problems and the chips do. */
export function without<T extends Lists>(spec: T, list: ListName, entry: string): T {
  if (list === "tools" || list === "access") return { ...spec, [list]: spec[list].filter((e) => e !== entry) };
  if (!spec.permissions) return spec;
  return { ...spec, permissions: { ...spec.permissions, [list]: (spec.permissions[list] ?? []).filter((e) => e !== entry) } };
}

export interface Folder {
  pattern: string;
  write: boolean;
}

export function folders(spec: Lists): Folder[] {
  const found = new Map<string, boolean>();
  for (const entry of spec.access) {
    const [family, ...rest] = entry.split(":");
    if (family !== "read" && family !== "write") continue;
    const pattern = rest.join(":");
    found.set(pattern, found.get(pattern) === true || family === "write");
  }
  return [...found].map(([pattern, write]) => ({ pattern, write }));
}

/** Give a folder of the workspace, with the tools that reach it among those there are. */
export function withFolder<T extends Lists>(spec: T, pattern: string, write: boolean, known: string[]): T {
  let next = withAccess(spec, `read:${pattern}`);
  if (write) next = withAccess(next, `write:${pattern}`);
  else next = without(next, "access", `write:${pattern}`);
  for (const id of [...WORKSPACE_READS, ...(write ? WORKSPACE_WRITES : [])]) if (known.includes(id)) next = withTool(next, id, true, known);
  return next;
}

export function withoutFolder<T extends Lists>(spec: T, pattern: string, known: string[]): T {
  let next = without(without(spec, "access", `read:${pattern}`), "access", `write:${pattern}`);
  const left = folders(next);
  const drop = [...(left.length ? [] : WORKSPACE_READS), ...(left.some((f) => f.write) ? [] : WORKSPACE_WRITES)];
  for (const id of drop) next = { ...next, tools: next.tools.filter((t) => t !== id) };
  return next;
}

/** The families of access that have a field of their own. */
export type Family = "http" | "repo" | "db" | "agent" | "code" | "jira" | "chat" | "project" | "git" | "git-push" | "org" | "task";

export interface Resource {
  entry: string;
  name: string;
  write: boolean;
}

export function resources(spec: Lists, family: Family): Resource[] {
  return spec.access
    .filter((entry) => entry.startsWith(`${family}:`))
    .map((entry) => {
      const rest = entry.slice(family.length + 1);
      const write = rest.endsWith(":write");
      return { entry, name: write ? rest.slice(0, -":write".length) : rest, write };
    });
}

/** The text of the *Advanced* boxes, one entry per line. */
export const toLines = (list: string[]): string => list.join("\n");
export const fromLines = (text: string): string[] =>
  text
    .split("\n")
    .map((line) => line.trim())
    .filter(Boolean);

const sameSet = (a: string[], b: string[]): boolean => a.length === b.length && unique(a).length === unique(b).length && a.every((x) => b.includes(x));

/**
 * Bring a draft back to the shape of the definition it came from where nothing that matters differs: the same entries in the same
 * order, no empty lists, and no permissions block when there was none and the draft says only what saying nothing says.
 */
export function settle<T extends Lists>(draft: T, original: Lists): T {
  const keep = (now: string[], before: string[]) => (sameSet(now, before) ? before : now);
  const next: T = { ...draft, tools: keep(draft.tools, original.tools), access: keep(draft.access, original.access) };
  if (!draft.permissions) return next;
  const permissions: AgentPermissions = { level: draft.permissions.level };
  for (const list of ["always_ask", "always_allow", "never"] as const) {
    const now = draft.permissions[list] ?? [];
    if (now.length) permissions[list] = keep(now, original.permissions?.[list] ?? []);
  }
  const saysNothing = permissions.level === "careful" && Object.keys(permissions).length === 1;
  if (!original.permissions && saysNothing) delete next.permissions;
  else next.permissions = permissions;
  return next;
}
