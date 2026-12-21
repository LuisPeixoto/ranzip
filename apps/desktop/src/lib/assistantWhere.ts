// Where the person is when they ask the assistant something (ADR-0090): the screen and what is open on it. It goes with the question as
// data, so the assistant can answer about "this run" and never has to be told. Pure: the node tests read it.
import { type Key, t } from "./i18n/index.ts";
import type { Where } from "./stores/assistant.svelte.ts";

/** The longest a screen's name and what is open on it, as the backend takes them. */
const NAME = 40;
const SUBJECT = 200;

/** The screen and what is open on it, in the form the backend takes, or `null` when there is no screen to name. */
export function whereIs(view: string, subject: string | null): Where | null {
  // What the backend accepts of a name: lower case letters and hyphens. A name is never refused over a stray character.
  const name = view.toLowerCase().replace(/[^a-z-]/g, "").slice(0, NAME);
  if (name === "") return null;
  const open = (subject ?? "").trim().slice(0, SUBJECT);
  return open === "" ? { name } : { name, subject: open };
}

/** Whether ⌘J may open or close the panel now. Not on the Assistant screen, which shows the conversation itself, and not over a dialog,
 * which has the person's attention; an open panel can always be closed. */
export function panelMayToggle(view: string, dialogOpen: boolean, panelOpen: boolean, paletteOpen = false): boolean {
  if (view === "assistant" || paletteOpen) return false;
  return panelOpen || !dialogOpen;
}

// Keys are written out in full, so that the catalogue can tell which messages are used.
const SCREENS: Record<string, Key> = {
  home: "shell.sidebar.home",
  assistant: "assistant.name",
  inbox: "common.inbox",
  runs: "common.runs",
  workflows: "common.workflows",
  projects: "common.projects",
  workforce: "common.workforce",
  new: "common.newRun",
  providers: "shell.sidebar.providers",
  memory: "common.memory",
  documents: "common.documents",
  settings: "common.settings",
  integrations: "common.integrations",
  agents: "common.agents",
  design: "shell.sidebar.designSystem",
};

/** A screen by the name the person knows it by, in their language. A screen this interface does not know yet is named as it is. */
export function screenLabel(view: string): string {
  const key = SCREENS[view];
  return key ? t(key) : view;
}
