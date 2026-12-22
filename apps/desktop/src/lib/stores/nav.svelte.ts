// The arrows of the top bar: what place is on screen, and how to go to one again.
import { type History, type Place, EMPTY_HISTORY, canStep, step, visit } from "../history.ts";
import { agents, type AgentTab } from "./agents.svelte.ts";
import { projects, type ProjectTab } from "./projects.svelte.ts";
import { store } from "./runs.svelte.ts";
import { work } from "./work.svelte.ts";
import { workflows } from "./workflows.svelte.ts";
import { workforce, type WorkforceTab } from "./workforce.svelte.ts";

/** The place on screen now, read from the stores. */
export function currentPlace(): Place {
  const place: Place = { view: store.view, section: null, id: null, sub: null, tab: null };
  switch (store.view) {
    case "runs":
      return { ...place, id: store.selectedId };
    case "work":
      return { ...place, id: work.selected };
    case "agents":
      return { ...place, section: agents.section, id: agents.section === "teams" ? agents.teamSlug : agents.slug, tab: agents.tab };
    case "workflows":
      return {
        ...place,
        section: workflows.section,
        id: workflows.section === "list" ? null : workflows.id,
        sub: workflows.section === "run" ? workflows.runId : null,
      };
    case "projects":
      return { ...place, section: projects.section, id: projects.section === "project" ? projects.key : null, tab: projects.tab };
    case "workforce":
      return { ...place, section: workforce.section, id: workforce.section === "worker" ? workforce.selected : null, tab: workforce.tab };
    case "integrations":
      return { ...place, tab: store.integrationsTab };
    default:
      return place;
  }
}

function open({ view, section, id, sub, tab }: Place): void {
  switch (view) {
    case "home": return store.showHome();
    case "assistant": return store.showAssistant();
    case "work": return store.showWork(id);
    case "inbox": return store.showInbox();
    case "runs": return id ? void store.select(id) : store.showRuns();
    case "agents":
      return section === "teams" ? store.showTeams(id) : store.showAgents(id, (tab ?? "chat") as AgentTab);
    case "workflows":
      if (sub) return store.showWorkflows("run", id, sub);
      return id ? store.showWorkflows("editor", id) : store.showWorkflows();
    case "projects": return store.showProjects(id, (tab ?? "board") as ProjectTab);
    case "workforce":
      return section === "worker" && id ? store.showWorkforce("chart", id, true) : store.showWorkforce((tab ?? "chart") as WorkforceTab);
    case "integrations": return store.showIntegrations(tab ?? "connected");
    case "providers": return store.showProviders();
    case "memory": return store.showMemory();
    case "documents": return store.showDocuments();
    case "settings": return store.showSettings();
    case "design": return store.showDesign();
    case "new": return store.showForm();
  }
}

class NavStore {
  history = $state.raw<History>(EMPTY_HISTORY);

  get canBack(): boolean {
    return canStep(this.history, -1);
  }

  get canForward(): boolean {
    return canStep(this.history, 1);
  }

  arrive(place: Place): void {
    this.history = visit(this.history, place);
  }

  go(delta: -1 | 1): void {
    if (!canStep(this.history, delta)) return;
    this.history = step(this.history, delta);
    open(this.history.entries[this.history.at]);
  }
}

export const nav = new NavStore();
