<script lang="ts">
  import { untrack } from "svelte";

  import { type Work, type WorkReviewView, errorText, previewUrl, workReview } from "../../api.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { shortHash } from "../../plan.ts";
  import { work as works } from "../../stores/work.svelte.ts";
  import { designBlocked, designReviewing, designStep, hasChanges, oneLine } from "../../work.ts";
  import { Button, Callout, Card, EnvelopeCard, Field, KeyValue, Markdown, Skeleton, Stepper, Tabs, Textarea, ToggleRow } from "../../ui/index.ts";
  import PlanDetails from "./PlanDetails.svelte";

  /** A new system before its build (ADR-0105): the stages, and once the team is done, what the person reviews before Start. Everything
   * the team wrote is data: Markdown that no markup reaches, names on one line, and screens in a frame that runs nothing (ADR-0106). */
  let { work }: { work: Work } = $props();

  let review = $state<WorkReviewView | null>(null);
  let failed = $state<string | null>(null);
  let tab = $state("requirements");
  let chosen = $state<string | null>(null);
  let request = $state("");
  // The change is only to how it is built: only the architects plan it again.
  let planOnly = $state(false);
  // Each read has a number: an answer that comes back after a newer read started is not shown.
  let reads = 0;

  async function read(id: string) {
    const mine = ++reads;
    try {
      const found = await workReview(id);
      if (id !== work.id || mine !== reads) return;
      review = found;
      failed = null;
      // The entry page, or the first screen, is shown until the person picks one.
      if (!chosen || !found.screens.includes(chosen)) chosen = found.screens.includes("index.html") ? "index.html" : (found.screens[0] ?? null);
    } catch (error) {
      if (id === work.id && mine === reads) failed = errorText(error);
    }
  }

  // Read again when the work changes: by its id and the time it changed. They are derived so that a poll that brings the same
  // values does not read again: the object itself is replaced on every one.
  const workId = $derived(work.id);
  const changedAt = $derived(work.updated_at);
  $effect(() => {
    const id = workId;
    void changedAt;
    untrack(() => void read(id));
  });

  const stage = $derived(work.stage ?? "building");
  const screensSkipped = $derived(work.brief?.interface === false);
  const current = $derived(designStep(stage));
  const steps = $derived([
    { label: t("work.design.stage.requirements") },
    { label: t("work.design.stage.screens"), hint: screensSkipped ? t("work.design.stage.skipped") : undefined },
    { label: t("work.design.stage.architecture") },
    { label: t("work.design.stage.review") },
    { label: t("work.design.stage.build") },
  ]);
  const writing = $derived(
    stage === "requirements" ? t("work.design.writingRequirements") : stage === "screens" ? t("work.design.writingScreens") : t("work.design.writingArchitecture"),
  );
  const reviewing = $derived(designReviewing(stage, review));
  const blockedKey = $derived(designBlocked(review, work.status));
  const blocked = $derived(blockedKey ? t(blockedKey) : null);
  const blockedId = $derived(`start-blocked-${work.id}`);
  const spent = $derived(
    review
      ? review.design_limit_micros > 0
        ? t("work.design.spentOf", { spent: fmt.usd(review.design_cost_micros), limit: fmt.usd(review.design_limit_micros) })
        : t("work.design.spent", { spent: fmt.usd(review.design_cost_micros) })
      : "",
  );

  async function start() {
    if (!review?.hash || blocked) return;
    await works.startBuild(work.id, review.hash, t("work.design.started"));
  }

  async function ask() {
    const text = request.trim();
    if (!text) return;
    if (await works.revise(work.id, text, t("work.design.asked"), planOnly)) {
      request = "";
      planOnly = false;
    }
  }
</script>

<Card title={t("work.design.title")} icon="file-text">
  <div class="flex flex-col gap-4">
    <Stepper {steps} {current} />

    {#if failed}
      <Callout tone="err" title={t("work.design.unreadable")}><p class="break-words">{oneLine(failed)}</p></Callout>
    {:else if review === null}
      <Skeleton class="h-24 w-full" />
    {:else if !reviewing}
      <p class="text-sm text-muted" role="status">{writing}</p>
      {#if work.status === "waiting_you" && work.note}
        <Callout tone="warn" title={t("work.design.waiting")}><p class="break-words">{oneLine(work.note)}</p></Callout>
      {/if}
      <p class="text-xs text-muted tabular-nums">{spent}</p>
    {:else}
      <p class="text-sm text-muted">{t("work.design.reviewIntro")}</p>
      {#if review.problems.length > 0}
        <Callout tone="err" title={t("work.design.problems", { count: review.problems.length })}>
          <ul class="list-disc pl-5">
            {#each review.problems.slice(0, 20) as problem, i (i)}<li class="break-words">{oneLine(problem)}</li>{/each}
          </ul>
        </Callout>
      {/if}

      <Tabs
        tabs={[
          { value: "requirements", label: t("work.design.tab.requirements") },
          { value: "screens", label: t("work.design.tab.screens"), count: review.screens.length },
          { value: "plan", label: t("work.design.tab.plan") },
          { value: "cost", label: t("work.design.tab.cost") },
        ]}
        bind:value={tab}
        label={t("work.design.tabs")}
      />

      <div role="tabpanel" aria-label={tab === "requirements" ? t("work.design.tab.requirements") : tab === "screens" ? t("work.design.tab.screens") : tab === "plan" ? t("work.design.tab.plan") : t("work.design.tab.cost")}>
      {#if tab === "requirements"}
        {#if review.requirements}
          <!-- Held to a height of its own, so Start and the request box stay close whatever the length of the requirements. -->
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrollable region must be reachable by keyboard) -->
          <div class="max-h-[36rem] overflow-y-auto rounded-xl border border-line-soft p-4" role="region" tabindex="0" aria-label={t("work.design.tab.requirements")}>
            <Markdown text={review.requirements} class="break-words" />
          </div>
        {:else}
          <p class="text-sm text-muted">{t("work.design.noRequirements")}</p>
        {/if}
      {:else if tab === "screens"}
        {#if review.screens.length === 0}
          <p class="text-sm text-muted">{t("work.design.noScreens")}</p>
        {:else}
          <!-- Measured on this block, not on the screen: the card can be narrow beside the envelope. -->
          <div class="@container">
          <div class="grid grid-cols-1 gap-4 @min-[40rem]:grid-cols-[14rem_minmax(0,1fr)]">
            <ul class="flex max-h-[24rem] flex-col gap-2 overflow-y-auto @min-[40rem]:max-h-[32rem]" aria-label={t("work.design.index")}>
              <!-- By position: what the team wrote may name a requirement twice. -->
              {#each review.index as row, r (r)}
                <li class="rounded-xl border border-line-soft p-2.5">
                  <p class="text-sm font-semibold break-words">{oneLine(row.requirement)}</p>
                  {#if row.screens.length > 0}
                    <div class="mt-1.5 flex flex-wrap gap-1.5">
                      {#each row.screens as screen, s (s)}
                        <Button
                          size="sm"
                          variant={chosen === screen ? "subtle" : "ghost"}
                          aria-pressed={chosen === screen}
                          title={oneLine(screen)}
                          class="max-w-full"
                          onclick={() => (chosen = screen)}><span class="truncate">{oneLine(screen)}</span></Button
                        >
                      {/each}
                    </div>
                  {:else}
                    <p class="mt-1 text-xs break-words text-muted">{t("work.design.noScreenFor", { reason: oneLine(row.reason ?? "") })}</p>
                  {/if}
                </li>
              {/each}
            </ul>
            <!-- In one column the preview comes first: the index can be long. -->
            <div class="order-first flex min-w-0 flex-col gap-2 @min-[40rem]:order-none">
              {#if chosen}
                <!-- No script, no same origin, no forms, no top navigation: the page cannot reach the app (ADR-0106). -->
                <iframe
                  sandbox=""
                  referrerpolicy="no-referrer"
                  src={previewUrl(work.id, chosen)}
                  title={t("work.design.previewOf", { screen: oneLine(chosen) })}
                  class="aspect-[16/10] w-full rounded-xl border border-line bg-panel"
                ></iframe>
              {/if}
              <p class="text-xs text-muted">{t("work.design.previewNote")}</p>
            </div>
          </div>
          </div>
        {/if}
      {:else if tab === "plan"}
        {#if review.tasks.length > 0}
          <PlanDetails
            tasks={review.tasks}
            access={review.access}
            architecture={review.architecture}
            cost={review.cost}
            changed={hasChanges(review.changed) ? review.changed : null}
          />
        {/if}
        {#if review.plan}
          <!-- svelte-ignore a11y_no_noninteractive_tabindex (a scrollable region must be reachable by keyboard) -->
          <div class="max-h-[36rem] overflow-y-auto rounded-xl border border-line-soft p-4" role="region" tabindex="0" aria-label={t("work.design.tab.plan")}>
            <Markdown text={review.plan} class="break-words" />
          </div>
        {:else}
          <p class="text-sm text-muted">{t("work.design.noPlan")}</p>
        {/if}
        {#if review.build}<EnvelopeCard envelope={review.build} state="proposed" />{/if}
        {#if review.others.length > 0}
          <div>
            <p class="mb-1 text-xs text-muted">{t("work.design.others")}</p>
            <ul class="flex flex-col gap-0.5">
              {#each review.others.slice(0, 50) as other, i (i)}<li class="mono truncate text-xs text-muted" title={oneLine(other)}>{oneLine(other)}</li>{/each}
            </ul>
          </div>
        {/if}
      {:else}
        <KeyValue
          items={[
            { key: t("work.design.cost.design"), value: spent },
            { key: t("work.design.cost.expected"), value: review.cost?.cost_micros == null ? null : fmt.usd(review.cost.cost_micros) },
            { key: t("work.design.cost.buildMoney"), value: review.build ? fmt.usd(review.build.max_cost_micros) : null },
            { key: t("work.design.cost.buildTime"), value: review.build ? t("work.design.minutes", { count: review.build.max_active_minutes }) : null },
            { key: t("work.design.cost.buildRounds"), value: review.build ? fmt.number(review.build.max_rounds) : null },
          ]}
        />
      {/if}
      </div>

      {#if review.revisions.length > 0}
        <div>
          <p class="mb-1 text-xs text-muted">{t("work.design.askedBefore")}</p>
          <ul class="flex flex-col gap-1">
            {#each review.revisions.slice(-5) as revision, i (i)}
              <li class="text-sm break-words text-muted">{oneLine(revision.request)}</li>
            {/each}
          </ul>
        </div>
      {/if}

      <Field label={t("work.design.askLabel")} hint={t("work.design.askHint")}>
        {#snippet children({ id: fieldId, describedby })}
          <Textarea id={fieldId} aria-describedby={describedby} rows={2} bind:value={request} />
        {/snippet}
      </Field>
      {#if review.tasks.length > 0}
        <ToggleRow class="px-0 py-0" label={t("work.design.planOnly")} description={t("work.design.planOnlyHint")} bind:checked={planOnly} />
      {/if}
      <div class="flex flex-wrap items-center gap-2">
        <Button icon="edit" disabled={works.busy || request.trim() === ""} onclick={ask}>{t("work.design.ask")}</Button>
        <span class="flex-1"></span>
        {#if blocked}<span id={blockedId} class="text-xs text-muted">{blocked}</span>{/if}
        <Button
          variant="primary"
          icon="play"
          disabled={works.busy || blocked !== null}
          aria-describedby={blocked ? blockedId : undefined}
          onclick={start}>{t("work.design.start")}</Button
        >
      </div>
      {#if review.hash}<p class="mono text-xs text-muted">{t("work.design.fingerprint", { hash: shortHash(review.hash) })}</p>{/if}
    {/if}
  </div>
</Card>
