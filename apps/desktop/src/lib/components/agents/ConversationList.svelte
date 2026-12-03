<script lang="ts">
  import { type AgentConversation, conversationRename, conversationsDelete, errorText } from "../../api.ts";
  import { eraseSummary } from "../../deletion.ts";
  import { ago, shorten } from "../../format.ts";
  import { t as tr } from "../../i18n/index.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { Button, Checkbox, ConfirmDelete, Field, IconButton, Input, Modal } from "../../ui/index.ts";

  /** The conversations beside an agent's chat: open one, start one, name it, delete it or delete them all. */
  let {
    slug,
    threads,
    active,
    onselect,
    onchanged,
  }: {
    slug: string;
    threads: AgentConversation[];
    active: string | null;
    onselect: (conversation: string | null) => void;
    /** Names or runs changed; `gone` holds the conversations that were asked to go. */
    onchanged: (gone: string[]) => void | Promise<void>;
  } = $props();

  let renaming = $state(false);
  let renamed = $state<AgentConversation | null>(null);
  let name = $state("");
  function rename(thread: AgentConversation) {
    renamed = thread;
    name = thread.title;
    renaming = true;
  }
  async function saveName() {
    if (!renamed) return;
    try {
      await conversationRename(renamed.conversation, name);
      renaming = false;
      await onchanged([]);
    } catch (e) {
      toast.err(errorText(e));
    }
  }

  // `null` while every conversation is meant.
  let doomed = $state<AgentConversation | null>(null);
  let deleting = $state(false);
  let forget = $state(false);
  let busy = $state(false);
  const going = $derived(doomed ? !!doomed.going : threads.some((c) => c.going));
  function ask(thread: AgentConversation | null) {
    doomed = thread;
    forget = false;
    deleting = true;
  }
  async function remove() {
    busy = true;
    const gone = doomed ? [doomed.conversation] : threads.map((c) => c.conversation);
    try {
      const report = await conversationsDelete(slug, doomed ? gone : [], !doomed, going, forget);
      const { done, left } = eraseSummary(report);
      if (done) toast.ok(done);
      if (left) toast.err(left);
      deleting = false;
      await onchanged(gone);
    } catch (e) {
      toast.err(errorText(e));
    } finally {
      busy = false;
    }
  }
</script>

<aside class="flex w-64 shrink-0 flex-col border-r border-line bg-panel-2" aria-label={tr("agents.agentChat.conversations")}>
  <div class="p-3">
    <Button class="w-full" icon="plus" variant="secondary" onclick={() => onselect(null)}>{tr("agents.agentChat.newChat")}</Button>
  </div>
  <nav class="min-h-0 flex-1 overflow-y-auto px-2 pb-2">
    {#each threads as thread (thread.conversation)}
      {@const open = active === thread.conversation}
      <div class={["group mb-0.5 flex items-center gap-1 rounded-lg pr-1 transition duration-150 hover:bg-hover", open && "bg-accent-soft"]}>
        <button type="button" class="min-w-0 flex-1 rounded-lg px-2.5 py-2 text-left" aria-current={open ? "true" : undefined} onclick={() => onselect(thread.conversation)}>
          <span class="block truncate text-md font-medium">{shorten(thread.title, 48)}</span>
          <span class="mt-0.5 flex justify-between text-xs text-muted"><span>{tr("agents.agentChat.messageCount", { count: thread.runs })}</span><span class="tnum">{ago(thread.last_at)}</span></span>
        </button>
        <!-- Always reachable by keyboard; shown for the conversation in view, under the pointer or with focus inside. -->
        <span class={["flex shrink-0 gap-0.5", !open && "sr-only group-focus-within:not-sr-only group-hover:not-sr-only"]}>
          <IconButton label={tr("agents.conversations.rename", { title: shorten(thread.title, 48) })} icon="edit" size="sm" onclick={() => rename(thread)} />
          <IconButton label={tr("agents.conversations.delete", { title: shorten(thread.title, 48) })} icon="trash" size="sm" onclick={() => ask(thread)} />
        </span>
      </div>
    {:else}
      <p class="px-2.5 py-2 text-sm text-muted">{tr("agents.agentChat.noConversationsYet")}</p>
    {/each}
  </nav>
  {#if threads.length}
    <div class="border-t border-line-soft p-3">
      <Button class="w-full" size="sm" variant="ghost" icon="trash" onclick={() => ask(null)}>{tr("agents.conversations.deleteAll")}</Button>
    </div>
  {/if}
</aside>

<Modal bind:open={renaming} title={tr("agents.conversations.renameTitle")} icon="edit" size="sm">
  <form
    onsubmit={(e) => {
      e.preventDefault();
      void saveName();
    }}
  >
    <Field label={tr("agents.conversations.name")} hint={tr("agents.conversations.nameHint")}>
      {#snippet children({ id, describedby })}
        <Input {id} aria-describedby={describedby} bind:value={name} maxlength={80} />
      {/snippet}
    </Field>
  </form>
  {#snippet footer()}
    <Button onclick={() => (renaming = false)}>{tr("common.cancel")}</Button>
    <Button variant="primary" onclick={() => void saveName()}>{tr("agents.conversations.saveName")}</Button>
  {/snippet}
</Modal>

<ConfirmDelete
  bind:open={deleting}
  title={doomed ? tr("deletion.conversationTitle") : tr("deletion.allConversationsTitle")}
  confirmLabel={going ? tr("deletion.stopAndDelete") : doomed ? tr("deletion.conversationConfirm") : tr("deletion.allConversationsConfirm")}
  warning={going ? tr("deletion.conversationGoing") : null}
  gone={[tr("deletion.conversation.goneRuns"), tr("deletion.conversation.goneMemory")]}
  kept={[tr("deletion.runs.keptNumbers"), tr("deletion.conversation.keptWork")]}
  {busy}
  onconfirm={remove}
>
  <Checkbox bind:checked={forget} description={tr("deletion.conversation.forgetHint")}>{tr("deletion.conversation.forget")}</Checkbox>
</ConfirmDelete>
