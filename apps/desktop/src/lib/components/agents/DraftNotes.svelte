<script lang="ts">
  import type { DraftedAgent } from "../../api.ts";
  import { droppedLine } from "../../draft.ts";
  import { t } from "../../i18n/index.ts";
  import { usd } from "../../shell.ts";
  import { Callout } from "../../ui/index.ts";

  /** Who drafted the agent on the creation page, and what the draft was not given. */
  let { draft }: { draft: DraftedAgent } = $props();
</script>

<Callout tone="info" title={t("agents.draft.title", { model: draft.model, cost: usd(draft.cost_micros) })}>
  <p>{t("agents.draft.read")}</p>
  {#if draft.dropped.length}
    <p class="mt-2 font-semibold">{t("agents.draft.leftOut")}</p>
    <ul class="list-disc pl-5">
      {#each draft.dropped as item, i (i)}<li class="break-words">{droppedLine(item)}</li>{/each}
    </ul>
  {/if}
  {#if draft.needs.length}
    <p class="mt-2 font-semibold">{t("agents.draft.needs")}</p>
    <ul class="list-disc pl-5">
      {#each draft.needs as need, i (i)}<li class="break-words">{need}</li>{/each}
    </ul>
  {/if}
</Callout>
