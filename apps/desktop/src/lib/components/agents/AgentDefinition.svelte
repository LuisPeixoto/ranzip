<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { untrack } from "svelte";

  import { type AgentDetail, type AgentSpec, agentSave, errorText } from "../../api.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Input } from "../../ui/index.ts";
  import AgentForm from "./AgentForm.svelte";

  let { detail }: { detail: AgentDetail } = $props();

  const clone = (s: AgentSpec): AgentSpec => JSON.parse(JSON.stringify(s));
  let spec = $state<AgentSpec>(untrack(() => clone(detail.version.spec)));
  let note = $state("");
  let saving = $state(false);
  let error = $state<string | null>(null);

  const current = $derived(clone(detail.version.spec));
  const dirty = $derived(JSON.stringify(spec) !== JSON.stringify(current));

  async function save() {
    saving = true;
    error = null;
    try {
      const saved = await agentSave(spec, note);
      toast.ok(saved.changed ? t("agents.agentDefinition.savedAsV", { version: saved.version }) : t("agents.agentDefinition.nothingChanged"));
      note = "";
      await agents.reload();
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }

  function reset() {
    spec = clone(detail.version.spec);
    error = null;
  }
</script>

<div class="h-full overflow-y-auto">
  <div class="mx-auto flex max-w-3xl flex-col gap-5 p-8 pb-28">
    {#if error}<Callout tone="err" title={t("agents.agentDefinition.thisCouldNotBe")}>{error}</Callout>{/if}
    <AgentForm bind:spec original={current} />
  </div>

  <div class="pointer-events-none sticky bottom-0 z-10 flex justify-center px-8 pb-5">
    <div class="pointer-events-auto flex w-full max-w-3xl items-center gap-3 rounded-2xl border border-line bg-panel/95 p-3 shadow-3 backdrop-blur">
      <div class="min-w-0 flex-1">
        <Input bind:value={note} placeholder={dirty ? t("agents.agentDefinition.whyThisChangeOptional") : t("agents.agentDefinition.noChangesYet")} aria-label={t("agents.agentDefinition.noteForTheVersion")} disabled={!dirty} />
      </div>
      <Button onclick={reset} disabled={!dirty || saving}>{t("agents.agentDefinition.discard")}</Button>
      <Button variant="primary" icon="check" loading={saving} disabled={!dirty} onclick={save}>{t("agents.agentDefinition.saveAsV", { version: detail.agent.current_version + 1 })}</Button>
    </div>
  </div>
</div>
