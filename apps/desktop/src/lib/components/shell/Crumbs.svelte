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

  // Only inside something: the screens themselves already carry their title.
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

{#if crumb}
  <nav aria-label={t("shell.bar.whereYouAre")} class="ml-2 flex min-w-0 items-center gap-1.5 text-md">
    <button type="button" onclick={crumb.up} class="shrink-0 rounded-md text-muted hover:text-fg">{crumb.parent}</button>
    <span class="text-faint" aria-hidden="true">/</span>
    <span class="truncate font-semibold" aria-current="page">{crumb.name}</span>
  </nav>
{/if}
