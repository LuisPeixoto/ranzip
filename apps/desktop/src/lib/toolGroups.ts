// The built-in tools in the plain-word groups New task offers. Pure: the node tests read it.
import type { Key } from "./i18n/index.ts";

export type GroupId = "files" | "git" | "code" | "browser" | "services" | "data" | "work" | "knowledge" | "general";

export const GROUPS: { id: GroupId; label: Key; icon: string; prefixes: string[] }[] = [
  { id: "files", label: "newRun.group.files", icon: "folder", prefixes: ["workspace."] },
  { id: "git", label: "newRun.group.git", icon: "git-branch", prefixes: ["git."] },
  { id: "code", label: "newRun.group.code", icon: "code", prefixes: ["code.", "exec.", "app."] },
  { id: "browser", label: "newRun.group.browser", icon: "globe", prefixes: ["browser.", "http.", "web."] },
  { id: "services", label: "newRun.group.services", icon: "link", prefixes: ["github.", "gitlab.", "jira.", "slack.", "discord."] },
  { id: "data", label: "newRun.group.data", icon: "database", prefixes: ["db."] },
  { id: "work", label: "newRun.group.work", icon: "kanban", prefixes: ["projects.", "project.", "tasks.", "org.", "agents.", "access."] },
  { id: "knowledge", label: "newRun.group.knowledge", icon: "book", prefixes: ["memory.", "knowledge."] },
  { id: "general", label: "newRun.group.general", icon: "wrench", prefixes: [] },
];

export function groupOf(id: string): GroupId {
  return GROUPS.find((g) => g.prefixes.some((p) => id.startsWith(p)))?.id ?? "general";
}

/** The groups that have at least one of these tools, with the tools of each in the order given. */
export function toolGroups<T extends { id: string }>(tools: readonly T[]): { group: (typeof GROUPS)[number]; tools: T[] }[] {
  return GROUPS.map((group) => ({ group, tools: tools.filter((t) => groupOf(t.id) === group.id) })).filter((g) => g.tools.length > 0);
}
