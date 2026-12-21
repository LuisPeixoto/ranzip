<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { inbox } from "../../stores/inbox.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { integrations } from "../../stores/integrations.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { BrandMark, Button, Kbd } from "../../ui/index.ts";
  import NavItem from "./NavItem.svelte";

  const shortcut = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent) ? "⌘N" : t("shell.sidebar.ctrlN");
  const panelShortcut = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent) ? "⌘J" : t("shell.sidebar.ctrlJ");
  const teamsOpen = $derived(store.view === "agents" && agents.section === "teams");
  const agentsOpen = $derived(store.view === "agents" && agents.section === "agents");
  // What waits for a person, in the inbox or in a piece of work.
  const needsYou = $derived(inbox.count + work.waiting);
  const activityOpen = $derived(store.view === "work" || store.view === "inbox" || store.view === "runs");
</script>

<aside class="flex w-60 shrink-0 flex-col border-r border-line bg-panel-2">
  <div class="p-3">
    <Button variant="primary" icon="plus" class="w-full justify-start" onclick={() => { store.continuing = null; store.showForm(); }}>
      <span class="flex-1 text-left">{t("common.newRun")}</span><span class="text-xs opacity-75">{shortcut}</span>
    </Button>
  </div>

  <nav class="min-h-0 flex-1 space-y-4 overflow-y-auto px-3 pb-3" aria-label={t("shell.sidebar.main")}>
    <div>
      <NavItem icon="gauge" active={store.view === "home"} onclick={() => store.showHome()}>{t("shell.sidebar.home")}</NavItem>
      <NavItem icon="activity" active={activityOpen} count={needsYou} attention={needsYou > 0} onclick={() => (needsYou > 0 && inbox.count > 0 ? store.showInbox() : store.showWork())}>{t("shell.sidebar.activity")}</NavItem>
      <NavItem icon="sparkles" active={store.view === "assistant"} hint={panelShortcut} onclick={() => store.showAssistant()}>{t("assistant.name")}</NavItem>
    </div>
    <div>
      <p class="px-2.5 pb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("shell.sidebar.automate")}</p>
      <NavItem icon="workflow" active={store.view === "workflows"} onclick={() => store.showWorkflows()}>{t("common.workflows")}</NavItem>
      <NavItem icon="kanban" active={store.view === "projects"} onclick={() => store.showProjects()}>{t("common.projects")}</NavItem>
    </div>
    <div>
      <p class="px-2.5 pb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("shell.sidebar.team")}</p>
      <NavItem icon="bot" active={agentsOpen} onclick={() => store.showAgents()}>{t("common.agents")}</NavItem>
      <NavItem icon="users" active={teamsOpen} onclick={() => store.showTeams()}>{t("common.teams")}</NavItem>
      <NavItem icon="building" active={store.view === "workforce"} onclick={() => store.showWorkforce()}>{t("common.workforce")}</NavItem>
    </div>
    <div>
      <p class="px-2.5 pb-1.5 text-2xs font-semibold tracking-wider text-faint uppercase">{t("shell.sidebar.connect")}</p>
      <NavItem icon="cpu" active={store.view === "providers"} onclick={() => store.showProviders()}>{t("shell.sidebar.providers")}</NavItem>
      <NavItem icon="plug" active={store.view === "integrations"} count={integrations.attention} attention={integrations.attention > 0} onclick={() => store.showIntegrations()}>{t("common.integrations")}</NavItem>
      <NavItem icon="book" active={store.view === "memory"} onclick={() => store.showMemory()}>{t("common.memory")}</NavItem>
      <NavItem icon="folder" active={store.view === "documents"} onclick={() => store.showDocuments()}>{t("common.documents")}</NavItem>
    </div>
    <div>
      {#if import.meta.env.DEV}
        <NavItem icon="layers" active={store.view === "design"} onclick={() => store.showDesign()}>{t("shell.sidebar.designSystem")}</NavItem>
      {/if}
      <NavItem icon="sliders" active={store.view === "settings"} onclick={() => store.showSettings()}>{t("common.settings")}</NavItem>
    </div>
  </nav>

  <footer class="flex items-center gap-2.5 px-4 py-3">
    <BrandMark wordmark />
    {#if store.info?.version}<span class="mono ml-auto rounded-full border border-line bg-panel px-2 text-xs text-muted">{store.info.version}</span>{/if}
  </footer>
</aside>
