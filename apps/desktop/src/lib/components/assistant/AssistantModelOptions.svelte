<script lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import { providerName } from "../../newRun.ts";
  import { store } from "../../stores/runs.svelte.ts";

  /** The `<option>`s of the model that answers in the assistant: what can be used now, and whatever is saved even if it cannot. The
   * chat and Settings both offer them. */
  let { current, unset = t("pickers.model.default") }: { current: string; /** What the empty choice says. */ unset?: string } = $props();

  const usable = $derived((store.models?.models ?? []).filter((m) => m.usable));
  const groups = $derived([...new Set(usable.map((m) => m.reference.slice(0, m.reference.indexOf("/"))))]);
  const extra = $derived([...(store.models?.routes ?? []).map((r) => `route:${r}`), ...(store.models?.aliases ?? [])]);
  const missing = $derived(current !== "" && !usable.some((m) => m.reference === current) && !extra.includes(current));

  const price = (m: (typeof usable)[number]) =>
    m.local ? t("pickers.model.noCost") : m.price_known ? t("pickers.model.price", { read: fmt.usd((m.input_price ?? 0) * 1e6), write: fmt.usd((m.output_price ?? 0) * 1e6) }) : t("pickers.model.priceUnknown");
</script>

<option value="">{unset}</option>
{#each groups as provider (provider)}
  <optgroup label={providerName(provider)}>
    {#each usable.filter((m) => m.reference.startsWith(`${provider}/`)) as m (m.reference)}<option value={m.reference}>{m.name} · {price(m)}</option>{/each}
  </optgroup>
{/each}
{#each extra as reference (reference)}<option value={reference}>{reference}</option>{/each}
{#if missing}<option value={current}>{current}</option>{/if}
