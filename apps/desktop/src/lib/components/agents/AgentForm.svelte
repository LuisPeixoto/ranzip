<script lang="ts">
  import type { Snippet } from "svelte";

  import { settle } from "../../access.ts";
  import type { AgentSpec } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { type LearningMode, modeOf, withMode, withModel } from "../../learning.ts";
  import { Card, Field, Input, Segmented, Select, Switch, Textarea } from "../../ui/index.ts";
  import AvatarPicker from "../faces/AvatarPicker.svelte";
  import AccessEditor from "./access/AccessEditor.svelte";
  import ModelAllowList from "./access/ModelAllowList.svelte";

  /** The definition of an agent as a form, for editing one and for making a new one. `original` is what it started from. */
  let { spec = $bindable(), original, identity }: { spec: AgentSpec; original: AgentSpec; identity?: Snippet } = $props();

  const apply = (next: AgentSpec) => (spec = settle(next, original));
  const num = (e: Event) => Number((e.target as HTMLInputElement).value);
  const modes: LearningMode[] = ["off", "suggest", "automatic"];
  const modeName = (mode: LearningMode) => (mode === "off" ? t("learning.form.off") : mode === "suggest" ? t("learning.form.suggest") : t("learning.form.automatic"));
  const how = $derived(modeOf(spec) === "off" ? t("learning.card.off") : modeOf(spec) === "suggest" ? t("learning.card.suggest") : t("learning.card.automatic"));
</script>

<!-- Two columns where there is room: who the agent is and how it thinks, then what it may reach and its limits. -->
<div class="grid items-start gap-5 @page-wide:grid-cols-2">
<div class="flex min-w-0 flex-col gap-5">
<Card title={t("agents.agentDefinition.whoItIs")} icon="user">
  <div class="space-y-4">
    <AvatarPicker face={spec.avatar} onchange={(avatar) => (spec.avatar = avatar)} />
    <Field label={t("common.name")} required>{#snippet children(f)}<Input id={f.id} bind:value={spec.name} maxlength={80} />{/snippet}</Field>
    {@render identity?.()}
    <Field label={t("common.whatItIsFor")} hint={t("agents.agentDefinition.oneSentenceUpTo")}>
      {#snippet children(f)}<Input id={f.id} bind:value={spec.description} maxlength={280} />{/snippet}
    </Field>
  </div>
</Card>

<Card title={t("agents.agentDefinition.instructions")} icon="book">
  <Field label={t("agents.agentDefinition.whatItIsTold")} hint={t("agents.agentDefinition.markdownSayHowIt")}>
    {#snippet children(f)}<Textarea id={f.id} rows={14} mono bind:value={spec.instructions} maxlength={50000} />{/snippet}
  </Field>
</Card>

<Card title={t("common.model")} icon="cpu">
  <div class="space-y-4">
    <Field label={t("agents.agentDefinition.defaultModel")} hint={t("agents.agentDefinition.aProviderModelA")}>
      {#snippet children(f)}
        <Select id={f.id} bind:value={spec.models.default}>
          {#if !(store.models?.models ?? []).some((m) => m.reference === spec.models.default) && !(store.models?.aliases ?? []).includes(spec.models.default) && !(store.models?.routes ?? []).some((r) => "route:" + r === spec.models.default) && spec.models.default !== "demo"}
            <option value={spec.models.default}>{spec.models.default}</option>
          {/if}
          <option value="demo">{t("agents.agentDefinition.demoBuiltInNo")}</option>
          {#each store.models?.aliases ?? [] as a (a)}<option value={a}>{t("agents.agentDefinition.alias", { name: a })}</option>{/each}
          {#each store.models?.routes ?? [] as r (r)}<option value={"route:" + r}>{t("agents.agentDefinition.route", { name: r })}</option>{/each}
          {#each store.models?.models ?? [] as m (m.reference)}<option value={m.reference}>{m.reference}</option>{/each}
        </Select>
      {/snippet}
    </Field>
    <ModelAllowList allowed={spec.models.allowed} onchange={(allowed) => apply({ ...spec, models: { ...spec.models, allowed } })} />
  </div>
</Card>

</div>
<div class="flex min-w-0 flex-col gap-5">
<AccessEditor {spec} onchange={apply} />

<Card title={t("agents.agentDefinition.limitsAndMemory")} icon="sliders">
  <div class="grid gap-4 sm:grid-cols-2">
    <Field label={t("agents.agentDefinition.mostModelSteps")}>{#snippet children(f)}<Input id={f.id} type="number" min="1" max="1000" value={String(spec.limits.max_iterations)} oninput={(e) => (spec.limits.max_iterations = num(e))} />{/snippet}</Field>
    <Field label={t("agents.agentDefinition.mostToolCalls")}>{#snippet children(f)}<Input id={f.id} type="number" min="0" max="10000" value={String(spec.limits.max_tool_calls)} oninput={(e) => (spec.limits.max_tool_calls = num(e))} />{/snippet}</Field>
  </div>
  <div class="mt-4 flex flex-col items-start gap-2.5">
    <Switch bind:checked={spec.agent_memory}>{t("agents.agentDefinition.itsOwnMemoryFacts")}</Switch>
    <Switch bind:checked={spec.memory.long_term}>{t("agents.agentDefinition.thingsYouAskedRanzip")}</Switch>
    <Switch bind:checked={spec.memory.conversation}>{t("agents.agentDefinition.earlierMessagesOfThe")}</Switch>
    <Switch checked={spec.memory.knowledge === "auto"} onchange={(e) => (spec.memory.knowledge = (e.target as HTMLInputElement).checked ? "auto" : "off")}>{t("agents.agentDefinition.indexedDocuments")}</Switch>
    <Switch checked={spec.memory.operations === "auto"} onchange={(e) => (spec.memory.operations = (e.target as HTMLInputElement).checked ? "auto" : "off")}>{t("agents.agentDefinition.recordsOfPastWork")}</Switch>
  </div>
  <div class="mt-4 space-y-3 border-t border-line-soft pt-4">
    <div class="flex flex-col gap-1.5">
      <span class="text-sm font-medium">{t("learning.form.label")}</span>
      {#if spec.agent_memory}
        <Segmented class="max-w-md" label={t("learning.form.label")} options={modes.map((m) => ({ value: m, label: modeName(m) }))} bind:value={() => modeOf(spec), (v) => (spec = withMode(spec, v as LearningMode))} />
        <p class="text-xs text-muted">{how}</p>
      {:else}
        <p class="text-xs text-muted">{t("learning.form.needsMemory")}</p>
      {/if}
    </div>
    {#if spec.agent_memory && spec.learning}
      <Field label={t("learning.form.model")} hint={t("learning.form.modelHint")}>
        {#snippet children(f)}
          <Select id={f.id} bind:value={() => spec.learning?.model ?? "", (v) => (spec = withModel(spec, v))}>
            <option value="">{t("learning.form.eachRun")}</option>
            {#if spec.learning?.model && !(store.models?.models ?? []).some((m) => m.reference === spec.learning?.model) && !(store.models?.aliases ?? []).includes(spec.learning.model) && !(store.models?.routes ?? []).some((r) => "route:" + r === spec.learning?.model)}
              <option value={spec.learning.model}>{spec.learning.model}</option>
            {/if}
            {#each store.models?.aliases ?? [] as a (a)}<option value={a}>{t("agents.agentDefinition.alias", { name: a })}</option>{/each}
            {#each store.models?.routes ?? [] as r (r)}<option value={"route:" + r}>{t("agents.agentDefinition.route", { name: r })}</option>{/each}
            {#each store.models?.models ?? [] as m (m.reference)}<option value={m.reference}>{m.reference}</option>{/each}
          </Select>
        {/snippet}
      </Field>
    {/if}
  </div>
</Card>
</div>
</div>
