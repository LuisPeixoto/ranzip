<script lang="ts">
  import { LANGUAGE_NAMES, type Preference, available, locale, preference, rememberPreference, systemLanguage, t } from "../i18n/index.ts";
  import Rich from "../i18n/Rich.svelte";
  import { type Mode, MODE_LABEL } from "../theme.ts";
  import { store } from "../stores/runs.svelte.ts";
  import { theme } from "../stores/theme.svelte.ts";
  import { type HostInfo, appLanguageSet, errorText, workflowHost, workflowSettingsSet } from "../api.ts";
  import { settingsStore } from "../stores/appSettings.svelte.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import KeepRuns from "./settings/KeepRuns.svelte";
  import Telemetry from "./settings/Telemetry.svelte";
  import OtherTools from "./settings/OtherTools.svelte";
  import WebSearch from "./settings/WebSearch.svelte";
  import AssistantSettings from "./settings/AssistantSettings.svelte";
  import LongConversations from "./settings/LongConversations.svelte";
  import Permissions from "./settings/Permissions.svelte";
  import { BrandMark, Button, Callout, Card, ChoiceCards, Field, Icon, Input, KeyValue, Page, PageHeader, Select, Tabs, ToggleRow } from "../ui/index.ts";

  let tab = $state("general");
  const tabs = [
    { value: "general", label: t("settings.tab.general") },
    { value: "permissions", label: t("settings.tab.permissions") },
    { value: "appearance", label: t("settings.tab.appearance") },
    { value: "about", label: t("settings.tab.about") },
  ];
  // The cards of the first tab, which the section menu of a wide window leads to.
  const parts = [
    { id: "settings-data", label: t("settings.data") },
    { id: "settings-assistant", label: t("settings.assistant.title") },
    { id: "settings-long", label: t("settings.longConversations") },
    { id: "settings-keep", label: t("settings.keepRuns") },
    { id: "settings-telemetry", label: t("settings.telemetry") },
    { id: "settings-search", label: t("settings.webSearch.title") },
    { id: "settings-tools", label: t("settings.otherTools.title") },
    { id: "settings-webhooks", label: t("settings.webhooks") },
  ];
  /** Scrolls the screen's own scroller: `scrollIntoView` would also move the window's hidden overflow and push the app off it. */
  function jump(id: string) {
    const part = document.getElementById(id);
    const scroller = part?.closest(".overflow-y-auto");
    if (!part || !scroller) return;
    scroller.scrollTop += part.getBoundingClientRect().top - scroller.getBoundingClientRect().top - 16;
    part.focus({ preventScroll: true });
  }
  let mode = $state<Mode>(theme.mode);
  let host = $state<HostInfo | null>(null);
  let webhooks = $state(false);
  let address = $state("");
  let saving = $state(false);
  $effect(() => {
    if (tab !== "general") return;
    void settingsStore.load();
    void workflowHost().then((h) => {
      host = h;
      webhooks = h.webhooks;
      address = h.address;
    });
  });
  // This computer only is a choice with a port; anything else is an address a person writes.
  const local = $derived(/^127\.0\.0\.1:\d+$/.test(address));
  const port = $derived(local ? address.slice("127.0.0.1:".length) : "7788");
  const ports = $derived([...new Set(["7788", "8080", "8788", "9000", port])]);
  async function copyDataFolder() {
    try {
      await navigator.clipboard.writeText(store.info?.data_dir ?? "");
      toast.ok(t("settings.pathCopied"));
    } catch {
      toast.err(t("settings.otherTools.notCopied"));
    }
  }
  const changed = $derived(host !== null && (webhooks !== host.webhooks || address.trim() !== host.address));

  async function saveWebhooks() {
    saving = true;
    try {
      host = await workflowSettingsSet(webhooks, address);
      webhooks = host.webhooks;
      address = host.address;
      toast.ok(host.webhooks ? t("settings.webhooksArriveOn", { address: host.listening ?? host.address }) : t("settings.webhooksAreOff"));
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      saving = false;
    }
  }
  $effect(() => {
    if (mode !== theme.mode) theme.set(mode);
  });

  // A new language reloads the window: the engine runs in the program, so runs carry on.
  let language = $state<Preference>(preference());
  async function useLanguage(next: Preference) {
    language = next;
    const shown = rememberPreference(next);
    try {
      await appLanguageSet(next === "system" ? null : next);
    } catch (e) {
      toast.err(errorText(e));
    }
    if (shown !== locale()) location.reload();
  }
  const onMac = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent);
</script>

<Page class="flex flex-col gap-5">
  <PageHeader title={t("common.settings")} subtitle={t("settings.howRanzipLooksAnd")} glow tight>
    {#snippet actions()}
      {#if tab !== "permissions"}<span class="inline-flex items-center gap-1.5 text-sm text-muted"><Icon name="check" size={14} />{t("settings.savedAsYouChoose")}</span>{/if}
    {/snippet}
  </PageHeader>

  <div class="flex items-start gap-6">
  <nav class="sticky top-0 hidden w-53 shrink-0 flex-col gap-0.5 @page-wide:flex" aria-label={t("common.settings")}>
    {#each tabs as section (section.value)}
      <button
        type="button"
        aria-current={tab === section.value ? "page" : undefined}
        onclick={() => (tab = section.value)}
        class="flex min-h-7.5 items-center rounded-lg px-2.5 py-1 text-left text-base font-medium text-muted transition duration-150 hover:bg-hover hover:text-fg aria-[current=page]:bg-active aria-[current=page]:text-active-fg"
      >{section.label}</button>
      {#if section.value === "general" && tab === "general"}
        {#each parts as part (part.id)}
          <button type="button" onclick={() => jump(part.id)} class="flex min-h-7 items-center rounded-lg py-1 pr-2.5 pl-6 text-left text-sm text-muted transition duration-150 hover:bg-hover hover:text-fg">{part.label}</button>
        {/each}
      {/if}
    {/each}
  </nav>

  <div class="min-w-0 flex-1">
  <Tabs {tabs} bind:value={tab} label={t("common.settings")} class="mb-5 @page-wide:hidden" />

  {#if tab === "general"}
    <div class="flex max-w-3xl flex-col gap-4">
    <div id="settings-data" tabindex="-1">
    <Card title={t("settings.data")} icon="database">
      <KeyValue
        items={[
          { key: t("settings.dataFolder"), value: store.info?.data_dir, mono: true },
          { key: t("settings.versionLabel"), value: store.info?.version, mono: true },
        ]}
      />
      <p class="mt-3 text-sm text-muted">{t("settings.runsMemoryAgentsAnd")}</p>
      <div class="mt-3"><Button size="sm" icon="copy" onclick={() => void copyDataFolder()}>{t("settings.copyPath")}</Button></div>
    </Card>
    </div>
    <div id="settings-assistant" tabindex="-1"><AssistantSettings /></div>
    <div id="settings-long" tabindex="-1"><LongConversations /></div>
    <div id="settings-keep" tabindex="-1"><KeepRuns /></div>
    <div id="settings-telemetry" tabindex="-1"><Telemetry /></div>
    <div id="settings-search" tabindex="-1"><WebSearch /></div>
    <div id="settings-tools" tabindex="-1"><OtherTools /></div>
    <div id="settings-webhooks" tabindex="-1">
    <Card title={t("settings.webhooks")} icon="webhook">
      <p class="mb-3 text-base text-muted"><Rich id="settings.aWorkflowCanStart">{#snippet command()}<code class="mono">ranzip serve</code>{/snippet}</Rich></p>
      <ToggleRow label={t("settings.receiveWebhooks")} description={webhooks ? t("settings.ranzipListensForRequests") : t("settings.nothingListens")} bind:checked={webhooks} />
      {#if webhooks}
        <div class="mt-3 flex flex-wrap items-end gap-3">
          <div class="min-w-56">
            <Field label={t("settings.whoMayCall")} hint={t("settings.whoMayCallHint")}>
              {#snippet children(f)}
                <Select id={f.id} value={local ? "local" : "other"} onchange={(e) => (address = e.currentTarget.value === "local" ? `127.0.0.1:${port}` : "")}>
                  <option value="local">{t("settings.onlyThisComputer")}</option>
                  <option value="other">{t("settings.anotherAddress")}</option>
                </Select>
              {/snippet}
            </Field>
          </div>
          {#if local}
            <div class="w-32">
              <Field label={t("settings.port")}>
                {#snippet children(f)}
                  <Select id={f.id} value={port} onchange={(e) => (address = `127.0.0.1:${e.currentTarget.value}`)}>
                    {#each ports as p (p)}<option value={p}>{p}</option>{/each}
                  </Select>
                {/snippet}
              </Field>
            </div>
          {:else}
            <div class="min-w-56 flex-1">
              <Field label={t("common.address")} hint={t("settings.127001")}>
                {#snippet children(f)}<Input id={f.id} mono bind:value={address} placeholder="127.0.0.1:7788" />{/snippet}
              </Field>
            </div>
          {/if}
        </div>
      {/if}
      {#if host && !host.running}<div class="mt-3"><Callout tone="warn" title={t("settings.theWorkflowHostIs")}>{t("settings.schedulesAndWebhooksAre")}</Callout></div>{/if}
      <div class="mt-4 flex items-center gap-3">
        <Button variant="primary" disabled={!changed || saving} onclick={() => void saveWebhooks()}>{t("common.save")}</Button>
        {#if host?.listening}<span class="mono text-xs text-muted">{t("settings.listeningOn", { listening: host.listening })}</span>{/if}
      </div>
    </Card>
    </div>
    </div>
  {:else if tab === "permissions"}
    <Permissions />
  {:else if tab === "appearance"}
    <div class="flex max-w-3xl flex-col gap-4">
    <Card title={t("settings.theme")} icon="sun">
      <p class="mb-3 text-base text-muted">{t("settings.lightIsTheDefault")}</p>
      <ChoiceCards
        label={t("settings.theme")}
        bind:value={mode}
        options={[
          { value: "light", label: MODE_LABEL.light, icon: "sun" },
          { value: "dark", label: MODE_LABEL.dark, icon: "moon" },
          { value: "system", label: MODE_LABEL.system, icon: "monitor" },
        ]}
      />
    </Card>
    <Card title={t("settings.language")} icon="globe">
      <p class="mb-3 text-base text-muted">{t("settings.languageHint")}</p>
      <ChoiceCards
        label={t("settings.language")}
        value={language}
        onchange={(v) => void useLanguage(v as Preference)}
        options={[
          { value: "system", label: t("settings.languageSystem", { name: LANGUAGE_NAMES[systemLanguage()] }) },
          ...available().map((code) => ({ value: code, label: LANGUAGE_NAMES[code], lang: code })),
        ]}
      />
      {#if onMac}<p class="mt-2 text-xs text-muted">{t("settings.languageMacNote")}</p>{/if}
    </Card>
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
