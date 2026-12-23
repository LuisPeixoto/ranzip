<script module lang="ts">
  import { fmt, t } from "../../i18n/index.ts";
  import type { ModelRow } from "../../api.ts";
  import { providerName } from "../../newRun.ts";
  import { store } from "../../stores/runs.svelte.ts";

  // A snippet and not a component: Svelte draws no options that come from a component placed inside a `<select>`, and says nothing.
  export { modelOptions };

  const price = (m: ModelRow) =>
    m.local ? t("pickers.model.noCost") : m.price_known ? t("pickers.model.price", { read: fmt.usd((m.input_price ?? 0) * 1e6), write: fmt.usd((m.output_price ?? 0) * 1e6) }) : t("pickers.model.priceUnknown");
  const usable = () => (store.models?.models ?? []).filter((m) => m.usable);
  const extra = () => [...(store.models?.routes ?? []).map((r) => `route:${r}`), ...(store.models?.aliases ?? []).filter((a) => a !== "default")];
  const providers = () => [...new Set(usable().map((m) => m.reference.slice(0, m.reference.indexOf("/"))))];
</script>

<!-- The `<option>`s of the model that answers in the assistant: what can be used now, and whatever is saved even if it cannot. `unset`
     is what the empty choice says. -->
{#snippet modelOptions(current: string, unset: string)}
  <option value="">{unset}</option>
  {#each providers() as provider (provider)}
    <optgroup label={providerName(provider)}>
      {#each usable().filter((m) => m.reference.startsWith(`${provider}/`)) as m (m.reference)}<option value={m.reference}>{m.name} · {price(m)}</option>{/each}
    </optgroup>
  {/each}
  {#each extra() as reference (reference)}<option value={reference}>{reference}</option>{/each}
  {#if current !== "" && !usable().some((m) => m.reference === current) && !extra().includes(current)}<option value={current}>{current}</option>{/if}
{/snippet}
