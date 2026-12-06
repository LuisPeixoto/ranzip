<script lang="ts">
  import { screenLabel, whereIs } from "../../assistantWhere.ts";
  import { t } from "../../i18n/index.ts";
  import { assistant } from "../../stores/assistant.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { Button, Drawer } from "../../ui/index.ts";
  import AssistantChat from "./AssistantChat.svelte";

  /** The same conversation as the Assistant screen, from any other screen, opened with ⌘J (ADR-0090). Its head names the screen the person
   * is on, and what is open there goes with the next question. It does not exist on the Assistant screen itself. */
  const subject = $derived(store.view === "runs" ? store.selectedId : null);
  const where = $derived(whereIs(store.view, subject));

  // The conversation is read, and kept fresh, only while the panel is open.
  $effect(() => {
    if (!store.assistantPanel) return;
    return assistant.acquire();
  });

  // Going to the Assistant screen closes the panel: that screen shows the same conversation.
  $effect(() => {
    if (store.view === "assistant") store.assistantPanel = false;
  });

  function openInScreen() {
    store.assistantPanel = false;
    store.showAssistant(assistant.active);
  }
</script>

<Drawer bind:open={store.assistantPanel} width="panel" below icon="sparkles" title={t("assistant.name")} subtitle={t("assistantPanel.looking", { screen: screenLabel(store.view) })}>
  {#snippet actions()}
    <Button size="sm" variant="ghost" icon="external" onclick={openInScreen}>{t("assistantPanel.openInScreen")}</Button>
  {/snippet}
  <div class="h-full min-h-0"><AssistantChat {where} compact /></div>
</Drawer>
