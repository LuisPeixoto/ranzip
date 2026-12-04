<script lang="ts">
  import { t } from "../i18n/index.ts";
  import { errorText, forgetMemory, memoryUsage } from "../api.ts";
  import { toast } from "../stores/toast.svelte.ts";
  import { onOpen } from "../ui/onOpen.svelte.ts";
  import { Callout, ConfirmDelete } from "../ui/index.ts";

  /** Confirms forgetting one memory or several, saying how many runs had already used them. */
  let {
    open = $bindable(false),
    items,
    ondone,
  }: { open?: boolean; items: { id: string; content: string }[]; ondone?: () => void | Promise<void> } = $props();

  const SHOWN = 5;
  let used = $state(0);
  let error = $state<string | null>(null);
  let busy = $state(false);

  onOpen(
    () => open,
    () => {
      used = 0;
      error = null;
      void count(items.map((m) => m.id));
    },
  );

  async function count(ids: string[]) {
    try {
      const runs = await Promise.all(ids.map((id) => memoryUsage(id)));
      used = new Set(runs.flat()).size;
    } catch (e) {
      error = errorText(e);
    }
  }

  async function go() {
    busy = true;
    let done = 0;
    try {
      for (const m of items) {
        await forgetMemory(m.id);
        done += 1;
      }
      toast.ok(t("deletion.memory.forgotten", { count: done }));
      open = false;
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
      if (done) await ondone?.();
    }
  }
</script>

<ConfirmDelete
  bind:open
  title={t("deletion.memory.title", { count: items.length })}
  confirmLabel={t("deletion.memory.confirm", { count: items.length })}
  warning={used ? t("deletion.memory.used", { count: used }) : null}
  gone={[t("deletion.memory.gone", { count: items.length })]}
  kept={[t("deletion.memory.kept")]}
  {busy}
  onconfirm={go}
>
  <ul class="space-y-1">
    {#each items.slice(0, SHOWN) as m (m.id)}
      <li class="selectable line-clamp-2 text-sm break-words">{m.content}</li>
    {/each}
  </ul>
  {#if items.length > SHOWN}<p class="text-xs text-faint">{t("deletion.memory.more", { count: items.length - SHOWN })}</p>{/if}
  {#if error}<Callout tone="err">{error}</Callout>{/if}
</ConfirmDelete>
