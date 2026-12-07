<script lang="ts">
  import { agentDraft, errorText } from "../../api.ts";
  import { draftModels } from "../../draft.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { Avatar, Button, Callout, Icon, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";
  import DescribePanel from "./DescribePanel.svelte";
  import TemplatePicker from "./TemplatePicker.svelte";

  /** How to start a new agent: from nothing, from a description, or from one that is ready. Nothing is saved until the person creates or adds it. */
  let { open = $bindable(false) }: { open?: boolean } = $props();

  let way = $state<"describe" | "template">("template");
  let adding = $state<string | null>(null);
  let asked = $state("");
  let model = $state("");
  let drafting = $state(false);
  let error = $state<string | null>(null);
  // Each opening and each draft has a number, so an answer that arrives after the dialog was left is set aside.
  let turn = 0;
  const models = $derived(draftModels(store.models));
  const free = $derived(agents.templates.filter((item) => !item.installed));
  onOpen(
    () => open,
    () => {
      turn += 1;
      [way, adding, asked, drafting, error] = ["template", null, "", false, null];
      model = models[0]?.value ?? "";
      void store.refreshProviders().then(() => {
        if (!models.some((m) => m.value === model)) model = models[0]?.value ?? "";
      });
    },
  );

  function fromScratch() {
    open = false;
    void agents.startNew();
  }

  function providers() {
    open = false;
    store.showProviders();
  }

  async function draft() {
    const mine = ++turn;
    drafting = true;
    error = null;
    try {
      const drafted = await agentDraft(asked, model);
      if (mine !== turn || !open) return;
      open = false;
      await agents.startDraft(drafted);
    } catch (e) {
      if (mine === turn) error = errorText(e);
    } finally {
      if (mine === turn) drafting = false;
    }
  }

  async function add(id: string) {
    adding = id;
    const slug = await agents.addTemplate(id);
    adding = null;
    if (!slug) return;
    open = false;
    void agents.open(slug);
  }
</script>

<Modal bind:open title={t("agents.newAgent.title")} icon="bot" size="lg">
  <div class="space-y-4">
    <p class="text-sm text-muted">{t("agents.newAgent.nothingIsSaved")}</p>
    <div class="grid gap-2.5 sm:grid-cols-3" role="group" aria-label={t("agents.newAgent.howToStart")}>
      <button type="button" class="flex flex-col gap-2 rounded-xl border border-line bg-panel p-3.5 text-left transition hover:border-line-strong hover:bg-hover" onclick={fromScratch}>
        <Icon name="plus" size={17} class="text-accent-ink" />
        <span class="text-base font-semibold">{t("agents.newAgent.fromScratch")}</span>
        <span class="text-sm text-muted">{t("agents.newAgent.fromScratchText")}</span>
      </button>
      <button type="button" class="flex flex-col gap-2 rounded-xl border border-line bg-panel p-3.5 text-left transition hover:border-line-strong hover:bg-hover aria-pressed:border-accent-ink aria-pressed:bg-accent-soft aria-pressed:hover:border-accent-ink aria-pressed:hover:bg-accent-soft" aria-pressed={way === "describe"} onclick={() => (way = "describe")}>
        <Icon name="sparkles" size={17} class="text-accent-ink" />
        <span class="text-base font-semibold">{t("agents.newAgent.describe")}</span>
        <span class="text-sm text-muted">{t("agents.newAgent.describeText")}</span>
      </button>
      <button type="button" class="flex flex-col gap-2 rounded-xl border border-line bg-panel p-3.5 text-left transition hover:border-line-strong hover:bg-hover aria-pressed:border-accent-ink aria-pressed:bg-accent-soft aria-pressed:hover:border-accent-ink aria-pressed:hover:bg-accent-soft" aria-pressed={way === "template"} onclick={() => (way = "template")}>
        <Icon name="store" size={17} class="text-accent-ink" />
        <span class="text-base font-semibold">{t("agents.newAgent.fromTemplate")}</span>
        <span class="text-sm text-muted">{t("agents.newAgent.fromTemplateText")}</span>
      </button>
    </div>
    {#if way === "describe"}
      <DescribePanel bind:asked bind:model {models} onproviders={providers} />
      {#if error}<Callout tone="err" title={t("agents.describe.couldNot")}>{error}</Callout>{/if}
    {:else if free.length}
      <div role="region" aria-label={t("agents.newAgent.templates")}>
        <TemplatePicker templates={free} list="space-y-2" results="max-h-[32vh] overflow-y-auto p-0.5">
          {#snippet item(template)}
            <div class="flex items-center gap-3 rounded-xl border border-line px-3 py-2.5">
              <Avatar emoji={template.emoji} color={template.color} />
              <div class="min-w-0 flex-1">
                <p class="text-base font-semibold">{template.name}</p>
                <p class="text-sm text-muted">{template.description}</p>
                <p class="mt-0.5 text-xs text-faint">{#if template.skills.length}{fmt.series(template.skills)} <span aria-hidden="true">·</span>{/if} {t("agents.agents.checkCount", { count: template.cases })}</p>
              </div>
              <Button size="sm" variant="subtle" icon="plus" loading={adding === template.id} disabled={adding !== null} onclick={() => add(template.id)} aria-label={t("common.addNamed", { name: template.name })}>{t("common.add")}</Button>
            </div>
          {/snippet}
        </TemplatePicker>
      </div>
    {:else}
      <p class="rounded-xl border border-dashed border-line px-3 py-4 text-sm text-muted">{t("agents.newAgent.allAdded")}</p>
    {/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    {#if way === "describe"}
      <Button variant="primary" icon="sparkles" loading={drafting} disabled={!asked.trim() || !model} onclick={draft}>{t("agents.describe.draft")}</Button>
    {/if}
  {/snippet}
</Modal>
