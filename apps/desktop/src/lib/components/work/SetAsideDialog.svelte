<script lang="ts">
  import { t } from "../../i18n/index.ts";
  import type { Work, WorkProblem } from "../../api.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { oneLine } from "../../work.ts";
  import { Button, Callout, Field, Modal, Textarea } from "../../ui/index.ts";

  /** Leave a problem as it is. The reason is required and kept with the person's name: the team cannot reopen it or rewrite it. */
  let { open = $bindable(false), item, problem }: { open?: boolean; item: Work; problem: WorkProblem } = $props();

  let reason = $state("");

  async function setAside() {
    if (await work.setProblemAside(item.id, problem.id, reason.trim(), t("review.setAside.done"))) open = false;
  }
</script>

<Modal bind:open title={t("review.setAside.title")} icon="alert" size="sm">
  <div class="flex flex-col gap-3">
    <p class="text-base break-words">{oneLine(problem.text)}</p>
    <Callout tone="warn">{t("review.setAside.text")}</Callout>
    <Field label={t("review.setAside.reason")}>
      {#snippet children({ id: fieldId, describedby })}
        <Textarea id={fieldId} aria-describedby={describedby} rows={3} maxlength={2000} bind:value={reason} />
      {/snippet}
    </Field>
  </div>
  {#snippet footer()}
    <Button onclick={() => (open = false)}>{t("common.cancel")}</Button>
    <Button variant="danger" loading={work.busy} disabled={work.busy || reason.trim() === ""} onclick={setAside}>{t("review.setAside.button")}</Button>
  {/snippet}
</Modal>
