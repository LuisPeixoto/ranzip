<script lang="ts">
  import type { Snippet } from "svelte";

  import { t } from "../i18n/index.ts";
  import Button from "./Button.svelte";
  import Callout from "./Callout.svelte";
  import Icon from "./Icon.svelte";
  import Modal from "./Modal.svelte";

  /** The one dialog that confirms a deletion: the question, where the thing is used, what goes for good and what stays. */
  let {
    open = $bindable(false),
    title,
    confirmLabel,
    gone,
    kept = [],
    warning,
    busy = false,
    disabled = false,
    onconfirm,
    children,
  }: {
    open?: boolean;
    /** The question, counting what goes: "Delete 3 runs?". */
    title: string;
    /** The button repeats the verb: "Delete 3 runs". Never "OK". */
    confirmLabel: string;
    gone: string[];
    kept?: string[];
    /** Where the thing is used, or what happens first. */
    warning?: string | null;
    busy?: boolean;
    /** It cannot be deleted yet, or what would go is not known yet. */
    disabled?: boolean;
    onconfirm: () => void | Promise<void>;
    /** Choices that go with the deletion. */
    children?: Snippet;
  } = $props();
</script>

{#snippet lines(heading: string, items: string[], icon: string)}
  <div class="flex flex-col gap-1.5">
    <h3 class="text-2xs font-semibold tracking-wider text-faint uppercase">{heading}</h3>
    <ul class="flex flex-col gap-1">
      {#each items as item (item)}
        <li class="flex gap-2 text-base text-muted"><Icon name={icon} size={14} class="mt-1" /><span class="min-w-0">{item}</span></li>
      {/each}
    </ul>
  </div>
{/snippet}

<Modal bind:open {title} icon="trash">
  <div class="flex flex-col gap-3.5">
    <p class="text-sm text-muted">{t("ui.confirmDelete.cannotBeUndone")}</p>
    {#if warning}<Callout tone="warn">{warning}</Callout>{/if}
    {#if gone.length}{@render lines(t("ui.confirmDelete.deletedForGood"), gone, "x")}{/if}
    {#if kept.length}{@render lines(t("ui.confirmDelete.kept"), kept, "check")}{/if}
    {@render children?.()}
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="danger" icon="trash" loading={busy} {disabled} onclick={() => void onconfirm()}>{confirmLabel}</Button>
  {/snippet}
</Modal>
