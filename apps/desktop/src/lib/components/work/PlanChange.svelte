<script lang="ts">
  import { untrack } from "svelte";

  import { type Work, type WorkReviewView, errorText, workReview } from "../../api.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { shortHash } from "../../plan.ts";
  import { work as works } from "../../stores/work.svelte.ts";
  import { Button, Callout, Card, Field, Skeleton, Textarea } from "../../ui/index.ts";
  import { hasChanges, oneLine } from "../../work.ts";
  import PlanDetails from "./PlanDetails.svelte";

  /** The plan of a work being built, and a change to it (ADR-0112): the person asks, the architects plan it, only the tasks it
   * touches wait, and the person approves exactly the change shown, by its hash. */
  let { work }: { work: Work } = $props();

  let review = $state<WorkReviewView | null>(null);
  let failed = $state<string | null>(null);
  let request = $state("");
  let open = $state(false);
  // Each read has a number: an answer that comes back after a newer read started is not shown.
  let reads = 0;

  async function read(id: string) {
    const mine = ++reads;
    try {
      const found = await workReview(id);
      if (id !== work.id || mine !== reads) return;
      review = found;
      failed = null;
    } catch (error) {
      if (id === work.id && mine === reads) failed = errorText(error);
    }
  }

  // Read again when the work changes: by its id and the time it changed, never by the object, which is replaced on every read.
  $effect(() => {
    const id = work.id;
    void work.updated_at;
    untrack(() => void read(id));
  });

  const change = $derived(review?.change ?? null);
  const finished = $derived(work.status === "done" || work.status === "failed" || work.status === "stopped");

  async function ask() {
    const text = request.trim();
    if (!text) return;
    if (await works.replan(work.id, text, t("work.plan.asked"))) request = "";
  }
</script>

<Card title={t("work.plan.title")} icon="list">
  <div class="flex flex-col gap-4">
    {#if failed}
      <Callout tone="err" title={t("work.design.unreadable")}><p class="break-words">{oneLine(failed)}</p></Callout>
    {:else if review === null}
      <Skeleton class="h-24 w-full" />
    {:else}
      {#if change}
        <Callout tone="warn" title={t("work.plan.waiting")}>
          <p class="break-words">{oneLine(change.request)}</p>
          {#if !change.hash}<p class="mt-1 text-sm text-muted" role="status">{t("work.plan.planning")}</p>{/if}
        </Callout>
        {#if change.hash}
          {#if hasChanges(change.diff)}
            <PlanDetails tasks={change.tasks} changed={change.diff} cost={change.cost} />
          {/if}
          <p class="text-xs text-muted tabular-nums">{t("work.plan.left", { left: fmt.usd(change.left_micros) })}</p>
          <p class="mono text-xs text-muted">{t("work.design.fingerprint", { hash: shortHash(change.hash) })}</p>
        {/if}
        <div class="flex flex-wrap items-center gap-2">
          <Button disabled={works.busy} onclick={() => works.dropReplan(work.id, t("work.plan.dropped"))}>{t("work.plan.drop")}</Button>
          <span class="flex-1"></span>
          <Button
            variant="primary"
            icon="check"
            disabled={works.busy || !change.hash}
            onclick={() => change.hash && works.approveReplan(work.id, change.hash, t("work.plan.approved"))}>{t("work.plan.approve")}</Button
          >
        </div>
      {:else}
        <div class="flex flex-wrap items-center gap-2">
          <p class="min-w-0 flex-1 text-sm text-muted">{t("work.plan.intro", { count: review.tasks.length })}</p>
          <Button size="sm" variant="ghost" aria-expanded={open} onclick={() => (open = !open)}>{open ? t("work.plan.hide") : t("work.plan.show")}</Button>
        </div>
        {#if open}
          <PlanDetails tasks={review.tasks} access={review.access} architecture={review.architecture} cost={review.cost} />
        {/if}
        {#if !finished || work.status === "stopped"}
          <Field label={t("work.plan.askLabel")} hint={t("work.plan.askHint")}>
            {#snippet children({ id: fieldId, describedby })}
              <Textarea id={fieldId} aria-describedby={describedby} rows={2} bind:value={request} />
            {/snippet}
          </Field>
          <div class="flex justify-end">
            <Button icon="edit" disabled={works.busy || request.trim() === ""} onclick={ask}>{t("work.plan.ask")}</Button>
          </div>
        {/if}
      {/if}
    {/if}
  </div>
</Card>
