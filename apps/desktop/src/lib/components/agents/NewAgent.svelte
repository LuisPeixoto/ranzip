<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { Avatar, Button, Icon, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** How to start a new agent: from nothing, or from one that is ready. Nothing is saved until the person creates or adds it. */
  let { open = $bindable(false) }: { open?: boolean } = $props();

  let adding = $state<string | null>(null);
  onOpen(
    () => open,
    () => (adding = null),
  );
  const free = $derived(agents.templates.filter((item) => !item.installed));

  function fromScratch() {
    open = false;
    void agents.startNew();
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
    <div class="grid gap-2.5 sm:grid-cols-2">
      <button type="button" class="flex flex-col gap-2 rounded-xl border border-line bg-panel p-3.5 text-left transition hover:border-line-strong hover:bg-hover" onclick={fromScratch}>
        <Icon name="plus" size={17} class="text-accent" />
        <span class="text-base font-semibold">{t("agents.newAgent.fromScratch")}</span>
        <span class="text-sm text-muted">{t("agents.newAgent.fromScratchText")}</span>
      </button>
      <div class="flex flex-col gap-2 rounded-xl border border-accent bg-accent-soft p-3.5">
        <Icon name="store" size={17} class="text-accent" />
        <span class="text-base font-semibold">{t("agents.newAgent.fromTemplate")}</span>
        <span class="text-sm text-muted">{t("agents.newAgent.fromTemplateText")}</span>
      </div>
    </div>
    {#if free.length}
      <ul class="space-y-2" aria-label={t("agents.newAgent.templates")}>
        {#each free as item (item.id)}
          <li class="flex items-center gap-3 rounded-xl border border-line px-3 py-2.5">
            <Avatar emoji={item.emoji} color={item.color} />
            <div class="min-w-0 flex-1">
              <p class="text-base font-semibold">{item.name}</p>
              <p class="text-sm text-muted">{item.description}</p>
              <p class="mt-0.5 text-xs text-faint">{item.skills.join(", ")} <span aria-hidden="true">·</span> {t("agents.agents.checkCount", { count: item.cases })}</p>
            </div>
            <Button size="sm" variant="subtle" icon="plus" loading={adding === item.id} disabled={adding !== null} onclick={() => add(item.id)} aria-label={t("common.addNamed", { name: item.name })}>{t("common.add")}</Button>
          </li>
        {/each}
      </ul>
    {:else}
      <p class="rounded-xl border border-dashed border-line px-3 py-4 text-sm text-muted">{t("agents.newAgent.allAdded")}</p>
    {/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
  {/snippet}
</Modal>
