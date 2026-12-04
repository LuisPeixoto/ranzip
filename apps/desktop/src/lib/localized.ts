// The words of the catalogues the program ships, in the person's language (ADR-0088). Identifiers are never touched: only what is read.
import type { CatalogEntry, TeamTemplate, Template, WfTemplate } from "./api.ts";
import { said } from "./i18n/index.ts";

const maybe = (text: string | null | undefined) => (text ? said(text) : text);

export const localTemplate = (t: Template): Template => ({ ...t, name: said(t.name), description: said(t.description) });

export const localTeamTemplate = (t: TeamTemplate): TeamTemplate => ({ ...t, name: said(t.name), description: said(t.description) });

export const localWorkflowTemplate = (t: WfTemplate): WfTemplate => ({ ...t, name: said(t.name), description: said(t.description), group: maybe(t.group) as WfTemplate["group"] });

export function localCatalogEntry(entry: CatalogEntry): CatalogEntry {
  const field = <T extends { label: string }>(f: T): T => ({ ...f, label: said(f.label) });
  return {
    ...entry,
    name: said(entry.name),
    summary: said(entry.summary),
    category: said(entry.category),
    requires: maybe(entry.requires),
    token_help: maybe(entry.token_help),
    notes: maybe(entry.notes),
    transport: entry.transport.kind === "stdio" ? { ...entry.transport, env: entry.transport.env.map(field), inputs: entry.transport.inputs.map(field) } : entry.transport,
  };
}
