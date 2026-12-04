<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { type AgentUses, agentRemove, agentUses, errorText } from "../../api.ts";
  import { agentSummary, eraseSummary } from "../../deletion.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";
  import { Callout, Checkbox, ConfirmDelete, Skeleton } from "../../ui/index.ts";

  /** Confirms deleting an agent: where it is used, and whether its conversations and memory go with it. */
  let {
    open = $bindable(false),
    slug,
    name,
    ondone,
  }: { open?: boolean; slug: string; name: string; ondone?: () => void | Promise<void> } = $props();

  let uses = $state<AgentUses | null>(null);
  let error = $state<string | null>(null);
  let conversations = $state(false);
  let memory = $state(false);
  let busy = $state(false);

  onOpen(
    () => open,
    () => {
      uses = null;
      error = null;
      conversations = false;
      memory = false;
      void load(slug);
    },
  );

  async function load(of: string) {
    try {
      const found = await agentUses(of);
      if (of === slug) uses = found;
    } catch (e) {
      error = errorText(e);
    }
  }

  const summary = $derived(uses ? agentSummary(uses, { conversations, memory }) : null);

  async function go() {
    busy = true;
    try {
      const done = await agentRemove(slug, conversations, memory);
      toast.ok(t("agents.agentPage.wasDeleted", { slug }));
      const { left } = eraseSummary(done.runs);
      if (left) toast.info(left);
      open = false;
      await ondone?.();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<ConfirmDelete
  bind:open
  title={t("deletion.agent.title", { name })}
  confirmLabel={t("deletion.agent.confirm")}
  warning={summary?.warning}
  gone={summary?.gone ?? []}
  kept={summary?.kept ?? []}
  disabled={!summary || summary.blocked}
  {busy}
  onconfirm={go}
>
  {#if error}<Callout tone="err">{error}</Callout>{/if}
  {#if !uses && !error}<Skeleton class="h-16 rounded-lg" />{/if}
  {#if uses && !summary?.blocked && (uses.conversations || uses.memories)}
    <div class="flex flex-col gap-2">
      {#if uses.conversations}<Checkbox bind:checked={conversations}>{t("deletion.agent.conversationChoice")}</Checkbox>{/if}
      {#if uses.memories}<Checkbox bind:checked={memory}>{t("deletion.agent.memoryChoice")}</Checkbox>{/if}
    </div>
  {/if}
</ConfirmDelete>
