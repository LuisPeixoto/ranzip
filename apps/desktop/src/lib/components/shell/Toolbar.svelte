<script lang="ts">
  import { untrack } from "svelte";

  import { t } from "../../i18n/index.ts";
  import { inFilter } from "../../shell.ts";
  import { currentPlace, nav } from "../../stores/nav.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { destination } from "../../newRun.ts";
  import { Icon, IconButton, Kbd, Spinner } from "../../ui/index.ts";
  import Bell from "./Bell.svelte";
  import Crumbs from "./Crumbs.svelte";
  import ThemeMenu from "./ThemeMenu.svelte";

  // On macOS the window controls sit on top of this bar (titleBarStyle Overlay), so leave room for them.
  const isMac =
    typeof navigator !== "undefined" && "__TAURI_INTERNALS__" in window && /Mac/i.test(navigator.platform || navigator.userAgent);
  const shortcut = typeof navigator !== "undefined" && /Mac/i.test(navigator.platform || navigator.userAgent) ? "⌘K" : t("shell.toolbar.ctrlK");

  $effect(() => {
    const place = currentPlace();
    untrack(() => nav.arrive(place));
  });

  // No AI is connected: a task would be answered by the demonstration.
  const noAi = $derived.by(() => {
    const models = store.models;
    if (!models) return false;
    const chosen = "Ok" in models.default ? models.default.Ok : null;
    return destination("", chosen, models.models).kind === "demo" && !models.models.some((m) => m.usable);
  });
  const running = $derived(store.runs.filter((run) => inFilter(run, "running")).length);
</script>

<header
  data-tauri-drag-region
  class="glass relative z-30 flex h-13 shrink-0 items-center gap-3 border-b pr-3 {isMac ? 'pl-[84px]' : 'pl-3'}"
>
  <div data-tauri-drag-region class="flex h-full min-w-0 flex-1 items-center">
    <IconButton icon="chevron-left" label={t("shell.bar.back")} disabled={!nav.canBack} class="disabled:opacity-35" onclick={() => nav.go(-1)} />
    <IconButton icon="chevron-right" label={t("shell.bar.forward")} disabled={!nav.canForward} class="disabled:opacity-35" onclick={() => nav.go(1)} />
    <Crumbs />
  </div>
  <button
    type="button"
    onclick={() => (store.palette = true)}
    aria-label={t("shell.toolbar.openTheCommandPalette")}
    class="flex h-8 w-full max-w-md min-w-0 shrink items-center gap-2 rounded-lg border border-line bg-panel-2/70 px-3 text-base text-faint transition duration-150 hover:border-line-strong hover:bg-panel hover:text-muted"
  >
    <Icon name="search" size={14} />
    <span class="flex-1 truncate text-left">{t("shell.bar.search")}</span>
    <Kbd>{shortcut}</Kbd>
  </button>
  <div data-tauri-drag-region class="flex h-full flex-1 items-center justify-end gap-2">
    {#if noAi}
      <button type="button" onclick={() => store.showProviders()} class="flex h-8 shrink-0 items-center gap-1.5 rounded-full border border-warn/40 bg-warn/8 px-3 text-sm font-semibold text-warn hover:bg-warn/12">
        <Icon name="plug" size={14} />{t("shell.bar.connectAi")}
      </button>
    {:else if running > 0}
      <button type="button" onclick={() => store.showRuns()} class="flex h-8 shrink-0 items-center gap-1.5 rounded-full border border-line px-3 text-sm font-semibold hover:bg-hover">
        <Spinner size={13} />{t("shell.bar.running", { count: running })}
      </button>
    {/if}
    <Bell />
    <ThemeMenu />
  </div>
</header>
