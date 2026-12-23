<script lang="ts">
  import { untrack } from "svelte";

  import { ago } from "../../format.ts";
  import { fmt, t } from "../../i18n/index.ts";
  import type { Work, WorkProblem } from "../../api.ts";
  import { work } from "../../stores/work.svelte.ts";
  import { chosenItems, defaultSelection, finishPlan, hasWork, isDelivered, keepSelection, outboxGroups, problemStatusText, severityLook, isStanding, sortedProblems, standingCount, superiorRows } from "../../review.ts";
  import { commandText, oneLine } from "../../work.ts";
  import { Badge, Button, Callout, Card, Icon, Spinner } from "../../ui/index.ts";
  import DeliverDialog from "./DeliverDialog.svelte";
  import OutboxList from "./OutboxList.svelte";
  import Proofs from "./Proofs.svelte";
  import SetAsideDialog from "./SetAsideDialog.svelte";
  import UndoDeliveryDialog from "./UndoDeliveryDialog.svelte";

  /**
   * The Review of a piece of work (ADR-0103): one place for what changed, the problems found, what the agents above decided and what waits
   * in the outbox, with the one confirmation, Deliver, at the end. Everything an agent or a tool wrote is shown as plain text.
   */
  let { item, now, onseechanges }: { item: Work; now: number; onseechanges: () => void } = $props();

  const groups = $derived(outboxGroups(work.outbox));
  const problems = $derived(sortedProblems(item.problems));
  const superiors = $derived(superiorRows(item.judgements));
  const delivered = $derived(isDelivered(item));

  // Ticks are kept by item id. A work starts with what waits ticked; a list read again keeps what is still tickable and adds nothing.
  let ticked = $state<{ work: string; ids: Set<string> } | null>(null);
  $effect(() => {
    const id = item.id;
    const items = work.outbox;
    untrack(() => {
      if (ticked?.work !== id && work.view?.work.id === id) ticked = { work: id, ids: defaultSelection(items) };
    });
  });
  const selected = $derived(ticked?.work === item.id ? keepSelection(ticked.ids, work.outbox) : new Set<string>());
  function toggle(id: string, on: boolean) {
    const next = new Set(selected);
    if (on) next.add(id);
    else next.delete(id);
    ticked = { work: item.id, ids: next };
  }

  // What the work changed is read from the copy, again when its last commit changes.
  const workId = $derived(item.id);
  const tipNow = $derived(item.deliverable?.tip);
  $effect(() => {
    const id = workId;
    void tipNow;
    untrack(() => void work.loadChanges(id));
  });
  const FILES = 6;
  const changes = $derived(work.changes);

  const plan = $derived(finishPlan({ branch: item.deliverable ? (item.workspace?.branch ?? null) : null, delivered, before: item.delivered != null, items: work.outbox, selected }));
  const running = $derived(item.status === "running");
  const canDeliver = $derived(!running && !work.busy && work.provingId === null && hasWork(plan));
  const sending = $derived(chosenItems(work.outbox, selected).length);
  const why = $derived(running ? t("review.deliver.stillRunning") : !hasWork(plan) ? t(item.deliverable ? "review.deliver.nothingToDo" : "review.deliver.nothingYet") : null);

  let delivering = $state(false);
  let undoing = $state(false);
  let settingAside = $state(false);
  let leaving = $state<WorkProblem | null>(null);

  async function discard(entry: { id: string; preview: string }) {
    await work.discardItem(item.id, entry.id, t("review.outbox.discarded"));
  }
  async function settle(entry: { id: string }, sent: boolean) {
    await work.settleItem(item.id, entry.id, sent, sent ? t("review.outbox.markedSent") : t("review.outbox.markedNotSent"));
  }
</script>

<section id="work-review" tabindex="-1" aria-label={t("review.title")} class="flex flex-col gap-4 outline-none">
  <Card title={t("review.title")} icon="eye" padding="none">
    {#snippet actions()}
      {#if delivered}<Badge tone="ok"><Icon name="check" size={12} />{t("work.made.taken")}</Badge>
      {:else if item.deliverable}<Badge tone="info">{t("work.made.handedOver")}</Badge>
      {:else}<Badge tone="muted">{t("work.made.notYet")}</Badge>{/if}
    {/snippet}

    <div class="divide-y divide-line-soft">
      <!-- What changed -->
      <section class="px-4 py-3" aria-labelledby="review-changes">
        <div class="mb-2 flex flex-wrap items-center gap-2">
          <h4 id="review-changes" class="min-w-0 flex-1 text-sm font-semibold">{t("review.changes.title")}</h4>
          {#if item.workspace}<Button size="sm" icon="file-text" onclick={onseechanges}>{t("work.seeChanges")}</Button>{/if}
        </div>
        {#if !item.workspace}
          <p class="text-sm text-muted">{t("work.made.noCopy")}</p>
        {:else if !item.deliverable}
          <p class="text-sm text-muted">{t("review.changes.notYet")}</p>
        {:else}
          <p class="text-sm break-words text-muted">{oneLine(item.deliverable.summary)}</p>
          {#if changes && changes.files.length > 0}
            <p class="mt-2 text-sm text-muted tabular-nums">{t("work.changes.summary", { count: changes.total_files, added: changes.added, removed: changes.removed })}</p>
            <ul class="mt-1.5 divide-y divide-line-soft rounded-xl border border-line">
              {#each changes.files.slice(0, FILES) as f (f.path)}
                <li class="flex items-center gap-3 px-3 py-1.5 text-sm">
                  <span class="mono min-w-0 flex-1 truncate" title={oneLine(f.path)}>{oneLine(f.path)}</span>
                  <span class="text-ok tabular-nums">+{f.added === null ? "–" : fmt.number(f.added)}</span>
                  <span class="text-err tabular-nums">−{f.removed === null ? "–" : fmt.number(f.removed)}</span>
                </li>
              {/each}
            </ul>
            {#if changes.total_files > FILES}<p class="mt-1 text-xs text-muted">{t("review.changes.more", { count: changes.total_files - FILES })}</p>{/if}
          {:else if !changes}
            <p class="mt-2 flex items-center gap-2 text-sm text-muted"><Spinner size={14} />{t("common.loading")}</p>
          {:else}
            <p class="mt-2 text-sm text-muted">{t("work.changes.none")}</p>
          {/if}
          {#if item.deliverable.evidence.length > 0}
            <p class="mt-3 mb-1 text-xs font-medium tracking-wide text-faint uppercase">{t("work.take.proof")}</p>
            <ul class="flex flex-col gap-1 text-sm">
              {#each item.deliverable.evidence as e (e.call_id)}
                <li class="flex items-center gap-2"><span class="mono min-w-0 flex-1 truncate" title={commandText(e.command)}>{commandText(e.command)}</span><span class={e.exit_code === 0 ? "text-ok" : "text-err"}>{t("work.take.exited", { code: e.exit_code })}</span></li>
              {/each}
            </ul>
            <p class="mt-1 text-xs text-faint">{t("work.take.proofNote")}</p>
          {:else}
            <p class="mt-3 text-sm text-warn">{t("work.take.noProof")}</p>
          {/if}
        {/if}
      </section>

      <!-- What proves it, and who reviewed it -->
      <Proofs {item} {now} />

      <!-- Problems -->
      <section class="px-4 py-3" aria-labelledby="review-problems">
        <div class="mb-2 flex flex-wrap items-center gap-2">
          <h4 id="review-problems" class="flex-1 text-sm font-semibold">{t("review.problems.title")}</h4>
          {#if problems.length > 0}<Badge tone={standingCount(item.problems) > 0 ? "warn" : "ok"}>{t("review.problems.standing", { count: standingCount(item.problems) })}</Badge>{/if}
        </div>
        {#if problems.length === 0}
          <p class="text-sm text-muted">{t("review.problems.none")}</p>
        {:else}
          <ul class="divide-y divide-line-soft rounded-xl border border-line">
            {#each problems as p, i (`${p.id}:${p.round}:${i}`)}
              {@const sev = severityLook(p.severity)}
              <li class="px-3 py-2.5">
                <div class="flex flex-wrap items-start gap-2">
                  <Badge tone={sev.tone} class="mt-0.5 shrink-0">{sev.text}</Badge>
                  <p class="min-w-0 flex-1 basis-40 break-words">{oneLine(p.text)}</p>
                  <Badge tone={p.status === "verified" ? "ok" : p.status === "wont_fix" ? "muted" : "warn"} class="mt-0.5 shrink-0">{problemStatusText(p.status)}</Badge>
                </div>
                <p class="mt-1 text-xs break-words text-muted">
                  {t("review.problems.foundIn", { round: p.round })}{#if p.owner} · {t("review.problems.owner", { agent: oneLine(p.owner) })}{/if}
                </p>
                {#if p.set_aside}<p class="mt-0.5 text-xs break-words text-muted">{t("review.problems.setAsideBy", { who: p.set_aside.by === "desktop" ? t("review.problems.you") : oneLine(p.set_aside.by), reason: oneLine(p.set_aside.reason) })}</p>
                {:else if p.cause}<p class="mt-0.5 text-xs break-words text-muted">{t("review.problems.cause", { text: oneLine(p.cause) })}</p>{/if}
                {#if p.fix}<p class="mt-0.5 text-xs break-words text-muted">{t("review.problems.fix", { text: oneLine(p.fix) })}</p>{/if}
                {#if p.retest}<p class="mono mt-0.5 text-xs break-all text-muted">{t("review.problems.retest", { command: commandText(p.retest.command), code: p.retest.exit_code })}</p>{/if}
                {#if isStanding(p) && p.id > 0}
                  <div class="mt-1.5 flex justify-end">
                    <Button size="sm" variant="ghost" disabled={work.busy} onclick={() => ((leaving = p), (settingAside = true))}>{t("review.problems.leave")}</Button>
                  </div>
                {/if}
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <!-- What the agents above decided -->
      <section class="px-4 py-3" aria-labelledby="review-superior">
        <h4 id="review-superior" class="mb-2 text-sm font-semibold">{t("review.superior.title")}</h4>
        {#if superiors.length === 0}
          <p class="text-sm text-muted">{t("review.superior.none")}</p>
        {:else}
          <p class="mb-2 text-xs text-muted">{t("review.superior.intro")}</p>
          <ul class="divide-y divide-line-soft rounded-xl border border-line">
            {#each superiors as s (s.key)}
              <li class="px-3 py-2.5">
                <p class="break-words">
                  {#if s.granter && s.access}
                    {t("review.superior.line", { asker: s.asker ?? t("review.superior.anAgent"), granter: s.granter, access: s.access })}
                  {:else}
                    {t("review.superior.lineUnknown", { asker: s.asker ?? t("review.superior.anAgent") })}
                  {/if}
                </p>
                {#if s.why}<p class="mt-0.5 text-xs break-words text-muted">{t("review.superior.why", { text: s.why })}</p>{/if}
                <p class="mt-0.5 text-xs text-muted tabular-nums">{ago(s.at, now)}</p>
              </li>
            {/each}
          </ul>
        {/if}
      </section>

      <!-- The outbox -->
      <section class="px-4 py-3" aria-labelledby="review-outbox">
        <div class="mb-2 flex flex-wrap items-center gap-2">
          <h4 id="review-outbox" class="min-w-0 flex-1 text-sm font-semibold">{t("review.outbox.title")}</h4>
          {#if groups.open.length > 0}<Badge tone="warn">{t("review.outbox.waiting", { count: groups.open.length })}</Badge>{/if}
        </div>
        {#if work.outboxError}
          <Callout tone="warn">{t("review.outbox.unreadable")}</Callout>
        {:else if work.outbox.length === 0}
          <p class="text-sm text-muted">{t("review.outbox.none")}</p>
        {:else}
          <p class="mb-2 text-xs text-muted">{t("review.outbox.intro")}</p>
          <OutboxList {groups} {selected} busy={work.busy} {now} ontoggle={toggle} ondiscard={discard} onsettle={settle} />
        {/if}
      </section>
    </div>

    {#snippet footer()}
      <div class="flex flex-wrap items-center gap-x-3 gap-y-2">
        <p class="min-w-0 flex-1 basis-56 text-xs break-words text-muted" aria-live="polite">
          {#if why}{why}{:else}{plan.branch !== null ? t(plan.moves ? "review.footer.moves" : "review.footer.branch", { branch: oneLine(plan.branch) }) : t("review.footer.noBranch")} {t("review.footer.sends", { count: sending })}{/if}
        </p>
        {#if delivered || item.delivered != null}<Button size="sm" icon="undo" disabled={work.busy || running} onclick={() => (undoing = true)}>{t("review.undo.button")}</Button>{/if}
        <Button variant="primary" icon="git-branch" disabled={!canDeliver} onclick={() => (delivering = true)}>{t("review.deliver.button")}</Button>
      </div>
    {/snippet}
  </Card>
</section>

<DeliverDialog bind:open={delivering} {item} items={work.outbox} {selected} />
<UndoDeliveryDialog bind:open={undoing} {item} />
{#if leaving}{#key leaving.id}<SetAsideDialog bind:open={settingAside} {item} problem={leaving} />{/key}{/if}
