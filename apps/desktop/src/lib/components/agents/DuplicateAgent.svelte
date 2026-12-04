<script lang="ts">
  import { agentDuplicate, errorText } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { SLUG_MAX, suggestSlug, validSlug } from "../../slug.ts";
  import { agents } from "../../stores/agents.svelte.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Callout, Field, Input, Modal } from "../../ui/index.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";

  /** Copy an agent under another name: its definition and evaluation cases, not its conversations or memory. */
  let { open = $bindable(false), slug, name }: { open?: boolean; slug: string; name: string } = $props();

  let copyName = $state("");
  let typed = $state<string | null>(null);
  let saving = $state(false);
  let error = $state<string | null>(null);
  onOpen(
    () => open,
    () => {
      copyName = t("agents.duplicateAgent.copyOf", { name }).slice(0, 80);
      typed = null;
      error = null;
    },
  );
  const copySlug = $derived(typed ?? suggestSlug(`${slug} copy`, agents.taken()));
  const slugError = $derived(!copySlug ? null : !validSlug(copySlug) ? t("agents.agentCreate.slugRules") : agents.taken().includes(copySlug) && !saving ? t("reason.agent.name_taken", { slug: copySlug }) : null);

  async function duplicate() {
    saving = true;
    error = null;
    try {
      const saved = await agentDuplicate(slug, copySlug, copyName);
      toast.ok(t("agents.agentCreate.created", { slug: saved.slug }));
      open = false;
      await agents.open(saved.slug, "definition");
    } catch (e) {
      error = errorText(e);
    } finally {
      saving = false;
    }
  }
</script>

<Modal bind:open title={t("agents.duplicateAgent.title", { name })} icon="copy" size="md">
  <div class="space-y-4">
    <p class="text-sm text-muted">{t("agents.duplicateAgent.whatComes", { slug })}</p>
    <Field label={t("common.name")} required>{#snippet children(f)}<Input id={f.id} bind:value={copyName} maxlength={80} />{/snippet}</Field>
    <Field label={t("agents.agentCreate.shortName")} hint={t("agents.agentCreate.shortNameHint")} error={slugError} required>
      {#snippet children(f)}<Input id={f.id} mono value={copySlug} maxlength={SLUG_MAX} aria-describedby={f.describedby} invalid={f.invalid} oninput={(e) => (typed = (e.target as HTMLInputElement).value)} />{/snippet}
    </Field>
    {#if error}<Callout tone="err" title={t("agents.agentCreate.couldNot")}>{error}</Callout>{/if}
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="primary" icon="copy" loading={saving} disabled={!copyName.trim() || !copySlug || slugError !== null} onclick={duplicate}>{t("agents.duplicateAgent.duplicate")}</Button>
  {/snippet}
</Modal>
