<script lang="ts">
  import { fmt, t as tr } from "../../i18n/index.ts";
  import Rich from "../../i18n/Rich.svelte";
  import { agentArchive, errorText } from "../../api.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { ago } from "../../format.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { Avatar, Badge, Button, Callout, Card, Chip, EmptyState, Field, Icon, Input, Modal, Page, PageHeader, Skeleton, Textarea } from "../../ui/index.ts";
  import AgentCreate from "./AgentCreate.svelte";
  import AgentPage from "./AgentPage.svelte";
  import DeleteAgent from "./DeleteAgent.svelte";
  import NewAgent from "./NewAgent.svelte";
  import TeamPage from "./TeamPage.svelte";
  import TemplatePicker from "./TemplatePicker.svelte";
  import TeamsGallery from "./TeamsGallery.svelte";

  let adding = $state<string | null>(null);
  // Agents that belong to at least one team, for the filter.
  let show = $state("all");
  const inTeams = $derived(new Set(agents.teams.flatMap((t) => [t.team.lead, ...t.team.members])));
  const listed = $derived(show === "teams" ? agents.cards.filter((c) => inTeams.has(c.slug)) : agents.cards);
  // Deleting an archived agent from the gallery.
  let doomed = $state({ slug: "", name: "" });
  let deleting = $state(false);
  // The filter that no longer has anything to show gives way to the whole list.
  $effect(() => {
    if ((show === "archived" && agents.loaded && !agents.archived.length) || (show === "teams" && !agents.teams.length)) show = "all";
  });
  const filters = $derived([
    { value: "all", label: tr("agents.agents.all", { count: agents.cards.length }) },
    ...(agents.teams.length ? [{ value: "teams", label: tr("agents.agents.inTeams", { count: agents.cards.filter((c) => inTeams.has(c.slug)).length }) }] : []),
    ...(agents.archived.length ? [{ value: "archived", label: tr("agents.agents.archived", { count: agents.archived.length }) }] : []),
  ]);

  async function restore(slug: string) {
    try {
      await agentArchive(slug, false);
      toast.ok(tr("agents.agentPage.restored", { slug }));
      await agents.refresh();
    } catch (e) {
      toast.err(errorText(e));
    }
  }
  let starting = $state(false);
  let teamImportOpen = $state(false);
  let teamEditorOpen = $state(false);
  let importOpen = $state(false);
  let file = $state("");
  let rename = $state("");
  let importing = $state(false);
  // What the file would add to an agent that is already here, until the person accepts it or changes the file.
  let wider = $state<string | null>(null);
  $effect(() => {
    void file;
    void rename;
    wider = null;
  });

  async function add(id: string) {
    adding = id;
    const slug = await agents.addTemplate(id);
    adding = null;
    if (slug) void agents.open(slug);
  }

  async function doImport() {
    importing = true;
    const result = await agents.importFile(file, rename, wider !== null);
    importing = false;
    wider = result.wider ?? null;
    if (result.slug) {
      importOpen = false;
      file = "";
      rename = "";
      void agents.open(result.slug);
    }
  }

  const free = $derived(agents.templates.filter((t) => !t.installed));
</script>

{#if agents.slug}
  <AgentPage />
{:else if agents.creating}
  <AgentCreate start={agents.creating} draft={agents.draft} />
{:else if agents.section === "teams" && agents.teamSlug}
  <TeamPage slug={agents.teamSlug} />
{:else}
  <Page fill>
    <PageHeader
      title={agents.section === "teams" ? tr("common.teams") : tr("common.agents")}
      subtitle={agents.section === "teams"
        ? tr("agents.agents.agentsThatWorkTogether")
        : tr("agents.agents.reusableAiWorkersEach")}
      glow
    >
      {#snippet actions()}
        {#if agents.section === "agents"}
          <Button icon="download" onclick={() => (importOpen = true)}>{tr("agents.agents.importAFile")}</Button>
          <Button variant="primary" icon="plus" onclick={() => (starting = true)}>{tr("agents.newAgent.title")}</Button>
        {:else}
          <Button icon="download" onclick={() => (teamImportOpen = true)}>{tr("agents.teamsGallery.importFile")}</Button>
          <Button variant="primary" icon="plus" onclick={() => (teamEditorOpen = true)} disabled={agents.cards.length < 2}>{tr("agents.teamsGallery.newTeam")}</Button>
        {/if}
      {/snippet}
    </PageHeader>

    {#if agents.error}<Callout tone="err" title={tr("agents.agents.agentsCouldNotBe")}>{agents.error}</Callout>{/if}

    {#if agents.section === "teams"}
      <TeamsGallery bind:importOpen={teamImportOpen} bind:editorOpen={teamEditorOpen} />
    {:else if !agents.loaded}
      <div class="card-grid">{#each [0, 1, 2] as i (i)}<Skeleton class="h-40 rounded-2xl" />{/each}</div>
    {:else}
      {#if filters.length > 1}
        <div class="mb-4 flex flex-wrap gap-2" role="group" aria-label={tr("common.show")}>
          {#each filters as f (f.value)}
            <Chip selected={show === f.value} onclick={() => (show = f.value)}>{f.label}</Chip>
          {/each}
        </div>
      {/if}
      {#if show === "archived"}
        <ul class="card-grid" aria-label={tr("agents.agents.yourAgents")}>
          {#each agents.archived as card (card.slug)}
            <li class="shadow-card flex flex-col rounded-2xl border border-line bg-panel">
              <button type="button" onclick={() => agents.open(card.slug)} class="flex flex-1 flex-col rounded-t-2xl p-4 text-left transition hover:bg-hover">
                <span class="flex items-start gap-3">
                  <Avatar emoji={card.emoji} color={card.color} image={card.image} size="lg" />
                  <span class="min-w-0 flex-1">
                    <span class="block truncate text-lg font-semibold">{card.name}</span>
                    <span class="mono block truncate text-xs text-faint">{card.slug}</span>
                  </span>
                </span>
                <span class="mt-3 line-clamp-2 min-h-[2.6em] text-base text-muted">{card.description || tr("common.noDescriptionYet")}</span>
              </button>
              <div class="flex justify-end gap-1.5 border-t border-line px-4 py-3">
                <Button size="sm" icon="archive" onclick={() => restore(card.slug)}>{tr("agents.agentPage.restore")}</Button>
                <Button size="sm" variant="danger" icon="trash" onclick={() => { doomed = { slug: card.slug, name: card.name }; deleting = true; }}>{tr("common.delete")}</Button>
              </div>
            </li>
          {/each}
        </ul>
      {:else if agents.cards.length === 0}
        <EmptyState class="flex-1" icon="bot" title={tr("agents.agents.noAgentsYet")} text={tr("agents.agents.startFromAReady")} />
      {:else}
        <ul class="card-grid" aria-label={tr("agents.agents.yourAgents")}>
          {#each listed as card (card.slug)}
            <li>
            <button
              type="button"
              onclick={() => agents.open(card.slug)}
              class="group shadow-card flex h-full w-full flex-col rounded-2xl border border-line bg-panel p-4 text-left transition duration-150 ease-out hover:-translate-y-px hover:border-line-strong hover:shadow-3"
            >
              <span class="flex items-start gap-3">
                <Avatar emoji={card.emoji} color={card.color} image={card.image} size="lg" />
                <span class="min-w-0 flex-1">
                  <span class="block truncate text-lg font-semibold">{card.name}</span>
                  <span class="mono block truncate text-xs text-faint">{card.slug}</span>
                </span>
                <Icon name="chevron-right" size={16} class="mt-1 text-faint transition group-hover:translate-x-0.5 group-hover:text-accent-ink" />
              </span>
              <span class="mt-3 line-clamp-2 min-h-[2.6em] text-base text-muted">{card.description || tr("common.noDescriptionYet")}</span>
              <span class="mt-4 flex flex-wrap items-center gap-1.5">
                <Badge tone="accent">v{card.version}</Badge>
                <Badge tone="muted">{card.default_model}</Badge>
                {#if card.skills.length}<Badge tone="muted">{tr("agents.agents.skillCount", { count: card.skills.length })}</Badge>{/if}
              </span>
            </button>
            </li>
          {/each}
        </ul>
      {/if}

      {#if free.length}
        <section class="mt-10" aria-labelledby="templates-title">
          <div class="mb-3 flex items-baseline gap-3">
            <h2 id="templates-title" class="text-xl font-semibold">{tr("agents.agents.addFromTemplates")}</h2>
            <p class="text-sm text-muted">{tr("agents.agents.readyMadeAgentsThey")}</p>
          </div>
          <TemplatePicker templates={free} list="card-grid">
            {#snippet item(t)}
              <Card interactive class="h-full">
                <div class="flex items-start gap-3">
                  <Avatar emoji={t.emoji} color={t.color} size="lg" />
                  <div class="min-w-0 flex-1">
                    <h4 class="text-md font-semibold">{t.name}</h4>
                    <p class="mt-0.5 text-sm text-muted">{t.description}</p>
                    <p class="mt-2 flex flex-wrap items-center gap-1.5 text-xs text-faint">
                      {#if t.skills.length}<Icon name="file-text" size={12} /> {fmt.series(t.skills)} <span aria-hidden="true">·</span>{/if} <Icon name="flask" size={12} /> {tr("agents.agents.checkCount", { count: t.cases })}
                    </p>
                  </div>
                  <Button size="sm" variant="subtle" icon="plus" loading={adding === t.id} onclick={() => add(t.id)} aria-label={tr("common.addNamed", { name: t.name })}>{tr("common.add")}</Button>
                </div>
              </Card>
            {/snippet}
          </TemplatePicker>
        </section>
      {/if}

      {#if store.runs.some((r) => r.agent)}
        <p class="mt-8 text-xs text-faint">{tr("agents.agents.runsMadeByAgents")}</p>
      {/if}
    {/if}
  </Page>

  <NewAgent bind:open={starting} />

  <DeleteAgent bind:open={deleting} slug={doomed.slug} name={doomed.name} ondone={() => agents.refresh()} />

  <Modal bind:open={importOpen} title={tr("agents.agents.importAnAgentFile")} icon="download" size="md">
    <div class="space-y-4">
      <p class="text-sm text-muted"><Rich id="agents.agents.pasteTheContentsOf">{#snippet marker()}<code class="mono">---</code>{/snippet}</Rich></p>
      <Field label={tr("agents.agents.agentFile")} required>
        {#snippet children(f)}<Textarea id={f.id} rows={12} mono bind:value={file} placeholder={"---\nranzip: agent/1\nslug: my-agent\nname: \"My agent\"\n..."} />{/snippet}
      </Field>
      <Field label={tr("agents.agents.importUnderAnotherName")} hint={tr("agents.agents.optionalLowercaseLettersDigits")}>
        {#snippet children(f)}<Input id={f.id} bind:value={rename} placeholder="my-agent-copy" />{/snippet}
      </Field>
      {#if wider}
        <Callout tone="warn" title={tr("agents.agents.importWidensTitle")}>{wider}</Callout>
      {/if}
    </div>
    {#snippet footer()}
      <Button onclick={() => (importOpen = false)}>{tr("common.cancel")}</Button>
      <Button variant="primary" icon="check" loading={importing} disabled={!file.trim()} onclick={doImport}>{wider ? tr("agents.agents.importAnyway") : tr("agents.agents.import")}</Button>
    {/snippet}
  </Modal>
{/if}
