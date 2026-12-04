<script lang="ts">
  import { type MemoryRow, errorText, forgetLearned, listMemory } from "../../api.ts";
  import { t } from "../../i18n/index.ts";
  import { learnedSince, startOf } from "../../learning.ts";
  import { toast } from "../../stores/toast.svelte.ts";
  import { onOpen } from "../../ui/onOpen.svelte.ts";
  import { Callout, ConfirmDelete, Field, Input } from "../../ui/index.ts";

  /** Confirms taking back everything an agent learned since a day. */
  let { open = $bindable(false), agent, ondone }: { open?: boolean; agent: string; ondone: () => void | Promise<void> } = $props();

  const today = () => {
    const now = new Date();
    return `${now.getFullYear()}-${String(now.getMonth() + 1).padStart(2, "0")}-${String(now.getDate()).padStart(2, "0")}`;
  };

  let day = $state("");
  let busy = $state(false);
  let error = $state<string | null>(null);
  /** Everything remembered, what waits and what was replaced included: all of it that was learned in the time goes. */
  let rows = $state<MemoryRow[]>([]);
  const since = $derived(startOf(day));
  const doomed = $derived(since === null ? [] : learnedSince(rows, `agent:${agent}`, since));

  onOpen(
    () => open,
    () => {
      day = today();
      error = null;
      rows = [];
      listMemory(true).then(
        (found) => (rows = found),
        (e) => (error = errorText(e)),
      );
    },
  );

  async function go() {
    if (since === null) return;
    busy = true;
    try {
      const count = await forgetLearned(agent, since);
      toast.ok(t("learning.since.done", { count }));
      open = false;
      await ondone();
    } catch (e) {
      error = errorText(e);
    } finally {
      busy = false;
    }
  }
</script>

<ConfirmDelete
  bind:open
  title={t("learning.since.title", { count: doomed.length })}
  confirmLabel={t("learning.since.confirm", { count: doomed.length })}
  gone={[t("learning.since.gone")]}
  kept={[t("learning.since.kept")]}
  disabled={doomed.length === 0}
  {busy}
  onconfirm={go}
>
  <Field label={t("learning.since.day")}>{#snippet children(f)}<Input id={f.id} type="date" bind:value={day} />{/snippet}</Field>
  {#if error}<Callout tone="err">{error}</Callout>{/if}
</ConfirmDelete>
