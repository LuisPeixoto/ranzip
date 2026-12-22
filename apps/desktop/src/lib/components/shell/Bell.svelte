<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { ago, runTitle, shorten } from "../../format.ts";
  import { inbox } from "../../stores/inbox.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { Button, Icon } from "../../ui/index.ts";
  import BarMenu from "./BarMenu.svelte";
  import { inboxRow, openInboxItem } from "./inboxRow.ts";

  let open = $state(false);
  const waiting = $derived(inbox.all);
  const done = $derived(store.runs.filter((run) => run.state === "completed").slice(0, 2));
  const label = $derived(inbox.count > 0 ? t("shell.toolbar.inboxWaitingForYou", { total: inbox.count }) : t("shell.toolbar.inboxNothingIsWaiting"));

  function go(action: () => void) {
    open = false;
    action();
  }
</script>

<BarMenu bind:open {label} class="w-96">
  {#snippet trigger(menu)}
    <button
      type="button"
      onclick={menu.toggle}
      aria-expanded={menu.open}
      aria-label={label}
      class="relative grid size-8 place-items-center rounded-lg text-muted transition duration-150 hover:bg-hover hover:text-fg"
    >
      <Icon name="bell" size={16} />
      {#if inbox.count > 0}<span class="tnum absolute top-0.5 right-0.5 grid h-3.5 min-w-3.5 place-items-center rounded-full bg-warn px-1 text-2xs font-bold text-bg">{inbox.count}</span>{/if}
    </button>
  {/snippet}
  <ul class="max-h-96 divide-y divide-line-soft overflow-y-auto">
    {#each waiting.slice(0, 5) as item (item.id)}
      {@const row = inboxRow(item)}
      <li class="flex gap-3 px-4 py-3">
        <span class="grid size-8 shrink-0 place-items-center rounded-lg bg-warn/12 text-warn"><Icon name="shield" size={15} /></span>
        <span class="min-w-0 flex-1">
          <span class="block truncate text-md font-semibold">{row.title}</span>
          {#if row.detail}<span class="block truncate text-sm text-muted" class:mono={row.mono}>{row.detail}</span>{/if}
          <Button size="sm" class="mt-2" onclick={() => go(() => openInboxItem(item))}>{t("shell.bell.review")}</Button>
        </span>
      </li>
    {:else}
      <li class="px-4 py-3 text-sm text-muted">{t("inbox.nothingIsWaitingFor")}</li>
    {/each}
    {#each done as run (run.id)}
      <li>
        <button type="button" onclick={() => go(() => void store.select(run.id))} class="flex w-full items-center gap-3 px-4 py-3 text-left hover:bg-hover focus-visible:-outline-offset-2">
          <span class="grid size-8 shrink-0 place-items-center rounded-lg bg-ok/12 text-ok"><Icon name="check" size={15} /></span>
          <span class="min-w-0 flex-1">
            <span class="block truncate text-md font-semibold">{shorten(runTitle(run.request.prompt), 60)}</span>
            <span class="block truncate text-sm text-muted">{[run.agent?.slug, ago(run.updated_at, store.now)].filter(Boolean).join(" · ")}</span>
          </span>
        </button>
      </li>
    {/each}
  </ul>
  <button type="button" onclick={() => go(() => store.showInbox())} class="block w-full border-t border-line-soft px-4 py-3 text-left text-sm font-semibold text-accent-ink hover:bg-hover focus-visible:-outline-offset-2">
    {t("shell.bell.all")}
  </button>
</BarMenu>
