<script lang="ts">
  import { agentAccessCheck, errorText } from "../../../api.ts";
  import { t } from "../../../i18n/index.ts";
  import { Button, Chip, Field, Input, Switch } from "../../../ui/index.ts";

  /** A field that adds entries of one family: what is typed is read by the backend, and a wrong one says how to write it. */
  let {
    label,
    hint,
    placeholder,
    chips,
    writable = false,
    entry,
    onadd,
    onremove,
  }: {
    label: string;
    hint?: string;
    placeholder: string;
    chips: { key: string; label: string }[];
    writable?: boolean;
    /** The access entry for what was typed. */
    entry: (text: string, write: boolean) => string;
    onadd: (entry: string, text: string, write: boolean) => void;
    onremove: (key: string) => void;
  } = $props();

  let text = $state("");
  let write = $state(false);
  let error = $state<string | null>(null);
  let checking = $state(false);

  async function add(event: SubmitEvent) {
    event.preventDefault();
    const typed = text.trim();
    if (!typed || checking) return;
    checking = true;
    try {
      const wanted = entry(typed, write);
      error = await agentAccessCheck(wanted);
      if (!error) {
        onadd(wanted, typed, write);
        text = "";
      }
    } catch (e) {
      error = errorText(e);
    } finally {
      checking = false;
    }
  }
</script>

<form class="space-y-1.5" onsubmit={add}>
  <Field {label} {hint} {error}>
    {#snippet children(f)}
      {#if chips.length}
        <div class="flex flex-wrap gap-1.5">
          {#each chips as chip (chip.key)}<Chip selected onremove={() => onremove(chip.key)}>{chip.label}</Chip>{/each}
        </div>
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        <Input id={f.id} class="min-w-0 flex-1 basis-48" mono invalid={f.invalid} aria-describedby={f.describedby} bind:value={text} {placeholder} oninput={() => (error = null)} />
        {#if writable}<Switch bind:checked={write}>{t("access.resources.mayWrite")}</Switch>{/if}
        <Button type="submit" icon="plus" loading={checking} disabled={!text.trim()}>{t("access.resources.add")}</Button>
      </div>
    {/snippet}
  </Field>
</form>
