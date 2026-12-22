<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { theme } from "../../stores/theme.svelte.ts";
  import type { Mode } from "../../theme.ts";
  import { Icon } from "../../ui/index.ts";
  import BarMenu from "./BarMenu.svelte";

  const OPTIONS: { mode: Mode; icon: string; name: string; hint: string }[] = [
    { mode: "light", icon: "sun", name: t("theme.light"), hint: t("shell.theme.lightHint") },
    { mode: "dark", icon: "moon", name: t("theme.dark"), hint: t("shell.theme.darkHint") },
    { mode: "system", icon: "monitor", name: t("shell.theme.system"), hint: t("shell.theme.systemHint") },
  ];

  let open = $state(false);
  const current = $derived(OPTIONS.find((o) => o.mode === theme.mode) ?? OPTIONS[0]);
  const label = $derived(t("shell.theme.label", { theme: current.name }));
</script>

<BarMenu bind:open {label} class="w-64 p-1.5">
  {#snippet trigger(menu)}
    <button
      type="button"
      onclick={menu.toggle}
      aria-expanded={menu.open}
      aria-label={label}
      class="grid size-8 place-items-center rounded-lg text-muted transition duration-150 hover:bg-hover hover:text-fg"
    >
      <Icon name={current.icon} size={16} />
    </button>
  {/snippet}
  <div role="radiogroup" aria-label={label}>
    {#each OPTIONS as option (option.mode)}
      <button
        type="button"
        role="radio"
        aria-checked={theme.mode === option.mode}
        onclick={() => { theme.set(option.mode); open = false; }}
        class="flex w-full items-center gap-3 rounded-lg px-3 py-2 text-left {theme.mode === option.mode ? 'bg-accent-soft' : 'hover:bg-hover'}"
      >
        <Icon name={option.icon} size={15} class={theme.mode === option.mode ? "text-accent-ink" : "text-faint"} />
        <span class="min-w-0 flex-1">
          <span class="block text-md font-semibold">{option.name}</span>
          <span class="block text-sm text-muted">{option.hint}</span>
        </span>
        {#if theme.mode === option.mode}<Icon name="check" size={15} class="text-accent-ink" />{/if}
      </button>
    {/each}
  </div>
</BarMenu>
