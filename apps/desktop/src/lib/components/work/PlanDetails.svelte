<script lang="ts">
  import type { PlanCost, PlanDiff, PlanTask, WorkArchitecture } from "../../api.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import { Badge } from "../../ui/index.ts";
  import { oneLine, tasksByOwner } from "../../work.ts";

  /** The plan of a build in plain words (ADR-0111): who does what and after what, how to know it is done, what each may reach, the
   * contracts, what was assumed and what was decided. Everything here was written by agents: each value is one line of text. */
  let {
    tasks,
    access = {},
    architecture = null,
    cost = null,
    changed = null,
  }: {
    tasks: PlanTask[];
    access?: Record<string, string[]>;
    architecture?: WorkArchitecture | null;
    cost?: PlanCost | null;
    changed?: PlanDiff | null;
  } = $props();

  const groups = $derived(tasksByOwner(tasks));
  const mark = (id: string) => (changed?.added.includes(id) ? t("work.plan.added") : changed?.affected.includes(id) ? t("work.plan.changed") : null);
  const size = $derived(
    cost
      ? cost.cost_micros === null
        ? t("work.plan.sizeUnpriced", { steps: fmt.number(cost.steps), calls: fmt.number(cost.tool_calls) })
        : t("work.plan.sizePriced", { steps: fmt.number(cost.steps), calls: fmt.number(cost.tool_calls), cost: fmt.usd(cost.cost_micros) })
      : null,
  );
</script>

<div class="flex min-w-0 flex-col gap-4">
  <section aria-label={t("work.plan.who")}>
    <h4 class="mb-2 text-sm font-semibold">{t("work.plan.who")}</h4>
    {#if size}<p class="mb-2 text-xs text-muted tabular-nums">{size}</p>{/if}
    {#if changed && changed.removed.length > 0}
      <p class="mb-2 text-xs break-words text-muted">{t("work.plan.removed", { tasks: fmt.series(changed.removed.map(oneLine)) })}</p>
    {/if}
    <ul class="flex flex-col gap-3">
      {#each groups as group (group.owner)}
        <li class="rounded-xl border border-line-soft p-3">
          <p class="text-sm font-semibold break-words">{oneLine(group.owner)}</p>
          {#if access[group.owner]}
            <p class="mt-1 text-xs text-muted">{t("work.plan.mayReach")}</p>
            <div class="mt-1 flex flex-wrap gap-1.5">
              {#each access[group.owner] as entry, i (i)}<span class="mono rounded-full border border-line bg-panel px-2.5 py-0.5 text-xs break-all">{oneLine(entry)}</span>{:else}<span class="text-xs text-muted">{t("work.none")}</span>{/each}
            </div>
          {/if}
          <ul class="mt-2 flex flex-col gap-2">
            <!-- By position: what the architects wrote may repeat an id until it is checked. -->
            {#each group.tasks as task, i (i)}
              <li class="min-w-0 border-t border-line-soft pt-2">
                <p class="flex flex-wrap items-center gap-2 text-sm">
                  <span class="mono text-xs text-muted">{oneLine(task.id)}</span>
                  <span class="min-w-0 font-medium break-words">{oneLine(task.title)}</span>
                  {#if mark(task.id)}<Badge tone="info">{mark(task.id)}</Badge>{/if}
                </p>
                {#if task.depends_on.length > 0}
                  <p class="mt-0.5 text-xs break-words text-muted">{t("work.plan.after", { tasks: fmt.series(task.depends_on.map(oneLine)) })}</p>
                {/if}
                {#if task.acceptance.length > 0}
                  <p class="mt-1 text-xs text-muted">{t("work.plan.doneWhen")}</p>
                  <ul class="list-disc pl-5 text-xs text-muted">
                    {#each task.acceptance.slice(0, 6) as criterion, c (c)}<li class="break-words">{oneLine(criterion)}</li>{/each}
                  </ul>
                {/if}
              </li>
            {/each}
          </ul>
        </li>
      {/each}
    </ul>
  </section>

  {#if architecture}
    <section aria-label={t("work.plan.contracts")}>
      <h4 class="mb-2 text-sm font-semibold">{t("work.plan.contracts")}</h4>
      {#if architecture.endpoints.length > 0}
        <ul class="flex flex-col gap-1">
          {#each architecture.endpoints as endpoint, i (i)}
            <li class="mono text-xs break-all">{oneLine(endpoint.id)} {oneLine(endpoint.method)} {oneLine(endpoint.path)}</li>
          {/each}
        </ul>
      {:else if architecture.no_api}
        <p class="text-xs break-words text-muted">{oneLine(architecture.no_api)}</p>
      {/if}
      {#if architecture.entities.length > 0}
        <ul class="mt-2 flex flex-col gap-1">
          {#each architecture.entities as entity, i (i)}
            <li class="text-xs break-words">
              <span class="mono text-muted">{oneLine(entity.id)}</span>
              <span class="font-medium">{oneLine(entity.name)}</span>
              <span class="text-muted">{oneLine(entity.fields.map((field) => field[0]).join(", "))}</span>
            </li>
          {/each}
        </ul>
      {:else if architecture.no_data}
        <p class="mt-2 text-xs break-words text-muted">{oneLine(architecture.no_data)}</p>
      {/if}
    </section>

    {#if architecture.assumptions.length > 0}
      <section aria-label={t("work.plan.assumptions")}>
        <h4 class="mb-2 text-sm font-semibold">{t("work.plan.assumptions")}</h4>
        <ul class="list-disc pl-5 text-sm">
          {#each architecture.assumptions as assumption, i (i)}<li class="break-words">{oneLine(assumption)}</li>{/each}
        </ul>
      </section>
    {/if}

    {#if architecture.decisions.length > 0}
      <section aria-label={t("work.plan.decisions")}>
        <h4 class="mb-2 text-sm font-semibold">{t("work.plan.decisions")}</h4>
        <ul class="flex flex-col gap-1">
          {#each architecture.decisions as decision, i (i)}
            <li class="text-sm break-words">
              <span class="mono text-xs text-muted">{oneLine(decision.id)}</span>
              {oneLine(decision.title)}
              <span class="text-xs text-muted">{t("work.plan.decidedBy", { who: oneLine(decision.owner) })}</span>
            </li>
          {/each}
        </ul>
      </section>
    {/if}

    {#if architecture.conflicts.length > 0}
      <section aria-label={t("work.plan.conflicts")}>
        <h4 class="mb-2 text-sm font-semibold">{t("work.plan.conflicts")}</h4>
        <ul class="list-disc pl-5 text-sm">
          {#each architecture.conflicts as conflict, i (i)}<li class="break-words">{oneLine(conflict)}</li>{/each}
        </ul>
      </section>
    {/if}
  {/if}
</div>
