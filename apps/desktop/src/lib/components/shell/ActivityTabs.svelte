<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import { inbox } from "../../stores/inbox.svelte.ts";
  import { store } from "../../stores/runs.svelte.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { Tabs } from "../../ui/index.ts";

  /** The three lists of Activity: what waits for a person, the work done in rounds and every run. */
  const tabs = $derived([
    { value: "inbox", label: t("common.inbox"), count: inbox.count },
    { value: "work", label: t("work.name"), count: work.waiting || undefined },
    { value: "runs", label: t("common.runs") },
  ]);
  const show = (next: string) => (next === "inbox" ? store.showInbox() : next === "work" ? store.showWork() : store.showRuns());
</script>

<Tabs {tabs} label={t("shell.sidebar.activity")} class="shrink-0 px-7 pt-2" bind:value={() => store.view, show} />
