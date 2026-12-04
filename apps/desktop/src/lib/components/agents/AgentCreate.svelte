<script lang="ts">
  import { untrack } from "svelte";

  import { agentCreate, type AgentSpec, type DraftedAgent, errorText } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { SLUG_MAX, suggestSlug, validSlug } from "../../slug.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Field, Icon, Input, PageHeader } from "../../ui/index.ts";
  import AgentForm from "./AgentForm.svelte";
  import DraftNotes from "./DraftNotes.svelte";

  /** The creation page: the definition form with an empty or drafted agent, and the short name it will keep. */
  let { start, draft = null }: { start: AgentSpec; draft?: DraftedAgent | null } = $props();

  const original: AgentSpec = untrack(() => JSON.parse(JSON.stringify(start)));
  let spec = $state<AgentSpec>(untrack(() => JSON.parse(JSON.stringify(start))));
  // The short name a person typed; until then it follows the name.
  let typed = $state<string | null>(null);
  const slug = $derived(typed ?? suggestSlug(spec.name, agents.taken()));
  const slugError = $derived(!slug ? null : !validSlug(slug) ? t("agents.agentCreate.slugRules") : agents.taken().includes(slug) ? t("reason.agent.name_taken", { slug }) : null);
  const ready = $derived(spec.name.trim() !== "" && slug !== "" && slugError === null);
  let saving = $state(false);
  let error = $state<string | null>(null);

  async function create() {
    saving = true;
    error = null;
    try {
      const saved = await agentCreate({ ...spec, slug });
      toast.ok(t("agents.agentCreate.created", { slug: saved.slug }));
      await agents.open(saved.slug);
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<div class="h-full overflow-y-auto">
  <div class="mx-auto flex max-w-3xl flex-col gap-5 p-8 pb-28">
    <div>
      <button type="button" class="mb-3 inline-flex items-center gap-1 text-sm text-muted transition hover:text-fg" onclick={() => agents.open(null)}>
        <Icon name="chevron-right" size={14} class="rotate-180" /> {t("agents.agentPage.allAgents")}
      </button>
      <PageHeader title={t("agents.newAgent.title")} subtitle={t("agents.agentCreate.subtitle")} />
    </div>
    {#if error}<Callout tone="err" title={t("agents.agentCreate.couldNot")}>{error}</Callout>{/if}
    {#if draft}<DraftNotes {draft} />{/if}
    <AgentForm bind:spec {original}>
      {#snippet identity()}
        <Field label={t("agents.agentCreate.shortName")} hint={t("agents.agentCreate.shortNameHint")} error={slugError} required>
          {#snippet children(f)}<Input id={f.id} mono value={slug} maxlength={SLUG_MAX} aria-describedby={f.describedby} invalid={f.invalid} oninput={(e) => (typed = (e.target as HTMLInputElement).value)} />{/snippet}
        </Field>
      {/snippet}
    </AgentForm>
  </div>

  <div class="pointer-events-none sticky bottom-0 z-10 flex justify-center px-8 pb-5">
    <div class="pointer-events-auto flex w-full max-w-3xl items-center gap-3 rounded-2xl border border-line bg-panel/95 p-3 shadow-3 backdrop-blur">
      <p class="min-w-0 flex-1 px-1 text-sm text-muted">{ready ? t("agents.agentCreate.ready") : t("agents.agentCreate.needsName")}</p>
      <Button onclick={() => agents.open(null)} disabled={saving}>{t("common.cancel")}</Button>
      <Button variant="primary" icon="check" loading={saving} disabled={!ready} onclick={create}>{t("agents.agentCreate.create")}</Button>
    </div>
  </div>
</div>
