<script lang="ts">
  import { tick } from "svelte";

  import { t } from "../i18n/index.ts";
  import { settingsStore } from "../stores/appSettings.svelte.ts";
  import { store } from "../stores/runs.svelte.ts";
  import Appearance from "./settings/Appearance.svelte";
  import AssistantSettings from "./settings/AssistantSettings.svelte";
  import KeepRuns from "./settings/KeepRuns.svelte";
  import OtherTools from "./settings/OtherTools.svelte";
  import Permissions from "./settings/Permissions.svelte";
  import Telemetry from "./settings/Telemetry.svelte";
  import Webhooks from "./settings/Webhooks.svelte";
  import WebSearch from "./settings/WebSearch.svelte";
  import YourData from "./settings/YourData.svelte";
  import { BrandMark, Card, Icon, Input, Page, PageHeader } from "../ui/index.ts";
  import { fuzzyFilter } from "../ui/fuzzy.ts";

  type Section = "general" | "permissions" | "history" | "apps" | "advanced" | "about";
  const sections: { id: Section; label: string; icon: string }[] = [
    { id: "general", label: t("settings.tab.general"), icon: "sliders" },
    { id: "permissions", label: t("settings.tab.permissions"), icon: "shield" },
    { id: "history", label: t("settings.tab.history"), icon: "history" },
    { id: "apps", label: t("settings.tab.apps"), icon: "plug" },
    { id: "advanced", label: t("settings.tab.advanced"), icon: "wrench" },
    { id: "about", label: t("settings.tab.about"), icon: "info" },
  ];
  let section = $state<Section>("general");

  // What "find a setting" looks through: the name of each setting, the section it is in and the element to show.
  const index: { label: string; section: Section; anchor: string }[] = [
    { label: t("settings.theme"), section: "general", anchor: "settings-theme" },
    { label: t("settings.language"), section: "general", anchor: "settings-language" },
    { label: t("settings.whereItIs"), section: "general", anchor: "settings-data" },
    { label: t("settings.keepDone"), section: "general", anchor: "settings-keep-for" },
    { label: t("settings.assistant.model"), section: "general", anchor: "settings-assistant" },
    { label: t("settings.assistant.effort"), section: "general", anchor: "settings-steps" },
    { label: t("settings.assistant.cost"), section: "general", anchor: "settings-cost" },
    { label: t("settings.summariseShort"), section: "general", anchor: "settings-long" },
    { label: t("settings.tab.permissions"), section: "permissions", anchor: "settings-section" },
    { label: t("settings.keepRuns"), section: "history", anchor: "settings-section" },
    { label: t("settings.otherTools.title"), section: "apps", anchor: "settings-tools" },
    { label: t("settings.webhooks"), section: "apps", anchor: "settings-webhooks" },
    { label: t("settings.telemetry"), section: "advanced", anchor: "settings-telemetry" },
    { label: t("settings.webSearch.title"), section: "advanced", anchor: "settings-search" },
  ];
  let query = $state("");
  const found = $derived(query.trim() ? fuzzyFilter(index, query, (entry) => entry.label).slice(0, 6) : []);

  /** Shows the section, then scrolls the screen's own scroller: `scrollIntoView` would also move the window's hidden overflow. */
  async function show(entry: (typeof index)[number]) {
    query = "";
    section = entry.section;
    await tick();
    const part = document.getElementById(entry.anchor);
    const scroller = part?.closest(".overflow-y-auto");
    if (!part || !scroller) return;
    scroller.scrollTop += part.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 16;
    part.focus({ preventScroll: true });
  }

  $effect(() => {
    void settingsStore.load();
  });
</script>

<Page class="flex flex-col gap-5">
  <PageHeader title={t("common.settings")} subtitle={t("settings.savedAsYouChoose")} tight>
    {#snippet actions()}
      <div class="relative w-72">
        <Input type="search" aria-label={t("settings.find")} placeholder={t("settings.find")} bind:value={query} onkeydown={(e: KeyboardEvent) => { if (e.key === "Enter" && found[0]) void show(found[0]); if (e.key === "Escape") query = ""; }} />
        {#if query.trim()}
          <ul class="absolute top-10 right-0 left-0 z-20 overflow-hidden rounded-xl border border-line bg-elevated p-1 shadow-pop">
            {#each found as entry (entry.anchor + entry.label)}
              <li><button type="button" class="block w-full rounded-lg px-3 py-2 text-left text-base hover:bg-hover" onclick={() => void show(entry)}>{entry.label}</button></li>
            {:else}
              <li class="px-3 py-2 text-base text-muted">{t("settings.noneFound")}</li>
            {/each}
          </ul>
        {/if}
      </div>
    {/snippet}
  </PageHeader>

  <div class="flex flex-col gap-6 @page-wide:flex-row @page-wide:items-start">
    <nav class="flex shrink-0 flex-wrap gap-1 @page-wide:sticky @page-wide:top-0 @page-wide:w-56 @page-wide:flex-col" aria-label={t("common.settings")}>
      {#each sections as s (s.id)}
        <button
          type="button"
          aria-current={section === s.id ? "page" : undefined}
          onclick={() => (section = s.id)}
          class="flex min-h-9 items-center gap-2.5 rounded-lg px-3 text-left text-md font-medium text-muted transition duration-150 hover:bg-hover hover:text-fg aria-[current=page]:bg-active aria-[current=page]:text-active-fg"
        ><Icon name={s.icon} size={15} />{s.label}</button>
      {/each}
    </nav>

    <div id="settings-section" tabindex="-1" class="min-w-0 flex-1">
      {#if section === "general"}
        <div class="grid items-start gap-6 xl:grid-cols-2">
          <div class="flex min-w-0 flex-col gap-6">
            <Appearance />
            <YourData />
          </div>
          <div class="min-w-0"><AssistantSettings /></div>
        </div>
      {:else if section === "permissions"}
        <Permissions />
      {:else if section === "history"}
        <div class="max-w-3xl"><KeepRuns /></div>
      {:else if section === "apps"}
        <div class="flex max-w-3xl flex-col gap-4">
          <div id="settings-tools" tabindex="-1"><OtherTools /></div>
          <div id="settings-webhooks" tabindex="-1"><Webhooks /></div>
        </div>
      {:else if section === "advanced"}
        <div class="flex max-w-3xl flex-col gap-4">
          <div id="settings-telemetry" tabindex="-1"><Telemetry /></div>
          <div id="settings-search" tabindex="-1"><WebSearch /></div>
        </div>
      {:else}
    <Card>
      <div class="flex flex-col items-center gap-3 px-4 py-8 text-center">
        <BrandMark size="lg" />
        <p class="text-2xl font-semibold tracking-tight">Ranzip</p>
        <p class="max-w-[46ch] text-base text-muted">{t("settings.aHarnessForAi")}</p>
        <p class="mono text-sm text-muted">{t("settings.version", { version: store.info?.version ?? "" })}</p>
        <p class="text-xs text-muted">{t("settings.mitLicenceFontsAnd")}</p>
      </div>
    </Card>
      {/if}
    </div>
  </div>
</Page>
