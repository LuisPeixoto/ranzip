<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { runTitle } from "../../format.ts";
  import { currentPlace } from "../../stores/nav.svelte.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { projects } from "../../stores/projects.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { workflows } from "../../stores/workflows.svelte.ts";
  import { workforce } from "../../stores/workforce.svelte.ts";

  type Crumb = { parent: string; up: () => void; name: string };

  // The screen on show, by the name the sidebar gives it.
  const screen = $derived.by((): { parent: string | null; name: string } | null => {
    const { view, section } = currentPlace();
    const activity = t("shell.sidebar.activity");
    switch (view) {
      case "home": return { parent: null, name: t("shell.sidebar.home") };
      case "assistant": return { parent: null, name: t("assistant.name") };
      case "work": return { parent: activity, name: t("work.name") };
      case "inbox": return { parent: activity, name: t("common.inbox") };
      case "runs": return { parent: activity, name: t("common.runs") };
      case "new": return { parent: null, name: t("common.newRun") };
      case "workflows": return { parent: null, name: t("common.workflows") };
      case "projects": return { parent: null, name: t("common.projects") };
      case "agents": return { parent: null, name: section === "teams" ? t("common.teams") : t("common.agents") };
      case "workforce": return { parent: null, name: t("common.workforce") };
      case "providers": return { parent: null, name: t("shell.sidebar.providers") };
      case "integrations": return { parent: null, name: t("common.integrations") };
      case "memory": return { parent: null, name: t("common.memory") };
      case "documents": return { parent: null, name: t("common.documents") };
      case "design": return { parent: null, name: t("shell.sidebar.designSystem") };
      case "settings": return { parent: null, name: t("common.settings") };
      default: return null;
    }
  });

  // Inside something: what it is part of, as a way back, and its name.
  const crumb = $derived.by((): Crumb | null => {
    const { view, section, id } = currentPlace();
    if (!id) return null;
    const make = (parent: string, up: () => void, name: string | undefined | null) => (name ? { parent, up, name } : null);
    switch (view) {
      case "runs": {
        const run = store.detail?.execution;
        return make(t("shell.sidebar.activity"), () => store.showRuns(), run?.id === id ? runTitle(run.request.prompt) : null);
      }
      case "work":
        return make(t("shell.sidebar.activity"), () => store.showWork(), work.view?.work.title);
      case "agents":
        return section === "teams"
          ? make(t("common.teams"), () => store.showTeams(), agents.team(id)?.team.name)
          : make(t("common.agents"), () => store.showAgents(), agents.cards.find((c) => c.slug === id)?.name ?? id);
      case "workflows":
        return make(t("common.workflows"), () => store.showWorkflows(), workflows.overview?.cards.find((c) => c.workflow.id === id)?.workflow.draft.name);
      case "projects":
        return make(t("common.projects"), () => store.showProjects(), projects.cards.find((c) => c.project.key === id)?.project.name);
      case "workforce":
        return make(t("common.workforce"), () => store.showWorkforce(), workforce.overview?.workers.find((w) => w.worker.agent === id)?.name ?? id);
      default:
        return null;
    }
  });
</script>

<nav aria-label={t("shell.bar.whereYouAre")} class="ml-2 flex min-w-0 items-center gap-1.5 text-md">
  {#if crumb}
    <button type="button" onclick={crumb.up} class="shrink-0 rounded-md text-muted hover:text-fg">{crumb.parent}</button>
    <span class="text-faint" aria-hidden="true">/</span>
  {:else if screen?.parent}
    <span class="shrink-0 text-muted">{screen.parent}</span>
    <span class="text-faint" aria-hidden="true">/</span>
  {/if}
  <span class="truncate font-semibold" aria-current="page">{crumb?.name ?? screen?.name}</span>
</nav>
